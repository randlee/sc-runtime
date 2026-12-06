#![cfg(all(feature = "async", feature = "blocking"))]

//! Canonical event contracts exercised through scheduler and worker behavior.
mod common;
#[cfg(feature = "monty")]
use sc_cron::process as supervisor;
#[cfg(feature = "monty")]
#[path = "hook_environment/owned_child.rs"]
mod owned_child;

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use sc_command::observability::{
    CanonicalLog, RecordingCanonicalLog, RejectingCanonicalLog, SharedCanonicalLog,
};
use sc_cron::{
    Clock, CronError, HookTarget, Job, ManualClock, MissedTickPolicy, RunOutcome, Schedule,
    ScheduleSpec, Scheduler, SeqJitter, StopDecision,
};
use sc_observability_types::{Level, LogEvent, ServiceName, v2};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Operation {
    List,
    Record,
    Next,
    Stop,
    Disable,
}
#[derive(Clone, Copy)]
enum Answer {
    Pass,
    Fence,
    Fail,
}

struct FaultStore {
    inner: common::RecordingStore,
    // Test cases configure individual synchronous store calls. No guard crosses await.
    answers: Arc<Mutex<BTreeMap<Operation, VecDeque<Answer>>>>,
}
impl FaultStore {
    fn new() -> Self {
        use sc_storage::blocking::BlockingStorage;
        let inner = common::RecordingStore::new();
        let answers = Arc::new(Mutex::new(BTreeMap::<Operation, VecDeque<Answer>>::new()));
        let transaction_answers = Arc::clone(&answers);
        let write_answers = Arc::clone(&answers);
        let recorded = std::sync::atomic::AtomicBool::new(false);
        let memory = inner.memory();
        inner.install_hooks(
            Arc::new(move |name| {
                if name == "cron list active"
                    && matches!(
                        transaction_answers
                            .lock()
                            .unwrap()
                            .get_mut(&Operation::List)
                            .and_then(VecDeque::pop_front),
                        Some(Answer::Fail)
                    )
                {
                    return Err(controlled_error());
                }
                Ok(())
            }),
            Arc::new(move |row, previous| {
                let Some(old) = previous else {
                    return Ok(());
                };
                if old.generation != row.generation {
                    return Ok(());
                }
                let operation = if old.ended_at != row.ended_at {
                    Operation::Stop
                } else if old.enabled != row.enabled
                    && row.enabled == 0
                    && (old.last_outcome != row.last_outcome || old.last_run_at != row.last_run_at)
                {
                    Operation::Disable
                } else if old.last_run_at != row.last_run_at || old.last_outcome != row.last_outcome
                {
                    Operation::Record
                } else if old.next_run_at != row.next_run_at {
                    Operation::Next
                } else if old == row && recorded.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    // The due test drives the follow-up next-run write after
                    // the recorded outcome; it can write the same cursor.
                    Operation::Next
                } else {
                    return Ok(());
                };
                if operation == Operation::Record {
                    recorded.store(true, std::sync::atomic::Ordering::SeqCst);
                } else if operation == Operation::Next {
                    recorded.store(false, std::sync::atomic::Ordering::SeqCst);
                }
                let answer = write_answers
                    .lock()
                    .unwrap()
                    .get_mut(&operation)
                    .and_then(VecDeque::pop_front);
                match answer {
                    Some(Answer::Fail) => Err(controlled_error()),
                    Some(Answer::Fence) => {
                        let mut newer = old.clone();
                        newer.generation += 1;
                        memory.write(&newer)?;
                        Ok(())
                    }
                    _ => Ok(()),
                }
            }),
        );
        Self { inner, answers }
    }
    fn plant(&self, operation: Operation, answers: impl IntoIterator<Item = Answer>) {
        self.answers
            .lock()
            .unwrap()
            .insert(operation, answers.into_iter().collect());
    }
}

fn controlled_error() -> sc_storage::StorageError {
    sc_storage::StorageError::new(
        sc_storage::StorageErrorKind::Other,
        "TEST.PLANTED",
        "planted store failure",
        false,
        "Retry after the controlled failure.",
    )
}

type TestScheduler = Scheduler<sc_cron::BlockingCronStorage, ManualClock, SeqJitter>;
struct Fixture {
    store: Arc<FaultStore>,
    clock: Arc<ManualClock>,
    scheduler: TestScheduler,
}
impl Fixture {
    fn new(logger: SharedCanonicalLog) -> Self {
        let store = Arc::new(FaultStore::new());
        let clock = Arc::new(ManualClock::new(common::at("2026-10-19T00:00:00Z")));
        let scheduler = Scheduler::new_with_logger(
            store.inner.scheduler_store(),
            clock.clone(),
            Arc::new(SeqJitter::default()),
            logger,
        );
        Self {
            store,
            clock,
            scheduler,
        }
    }
    fn start(&self, name: &str) -> Schedule {
        self.scheduler.start(spec(name)).unwrap()
    }
    async fn worker(&self, job: Arc<dyn Job>) -> sc_cron::WorkerHandle {
        let parks = self.clock.parks();
        let worker = self.scheduler.spawn_worker(job);
        self.clock.wait_parks_above(parks).await;
        worker
    }
    async fn advance(&self, seconds: i64) {
        let parks = self.clock.parks();
        self.clock.advance(chrono::Duration::seconds(seconds));
        self.clock.wait_parks_above(parks).await;
    }
    fn row(&self, row: &Schedule) -> Schedule {
        self.store.inner.get(row.id).unwrap().unwrap()
    }
}
fn spec(name: &str) -> ScheduleSpec {
    ScheduleSpec::new(
        name,
        "0 * * * * *",
        Duration::from_secs(20),
        json!({"body":"must-not-be-logged"}),
    )
    .unwrap()
}
struct SignalledLog {
    recording: RecordingCanonicalLog,
    changed: tokio::sync::watch::Sender<u64>,
}

impl SignalledLog {
    fn events(&self) -> Vec<LogEvent> {
        self.recording.events()
    }
}

impl CanonicalLog for SignalledLog {
    fn service_name(&self) -> &ServiceName {
        self.recording.service_name()
    }

    fn emit(&self, event: LogEvent) -> Result<(), v2::EventError> {
        self.recording.emit(event)?;
        self.changed.send_modify(|count| *count += 1);
        Ok(())
    }
}

fn recorder() -> Arc<SignalledLog> {
    Arc::new(SignalledLog {
        recording: RecordingCanonicalLog::new(ServiceName::new("cron-tests").unwrap()),
        changed: tokio::sync::watch::channel(0).0,
    })
}

struct TestJob {
    outcome: RunOutcome,
    stop: StopDecision,
    panic: bool,
}
impl TestJob {
    fn returning(outcome: RunOutcome) -> Arc<dyn Job> {
        Arc::new(Self {
            outcome,
            stop: StopDecision::Continue,
            panic: false,
        })
    }
    fn stopping(stop: StopDecision) -> Arc<dyn Job> {
        Arc::new(Self {
            outcome: RunOutcome::Ok,
            stop,
            panic: false,
        })
    }
}
#[async_trait]
impl Job for TestJob {
    async fn run(&self, _: &Value, _: Instant) -> RunOutcome {
        assert!(!self.panic, "job panic");
        self.outcome.clone()
    }
    async fn should_stop(&self, _: &Value) -> StopDecision {
        self.stop.clone()
    }
}

async fn wait_event(log: &SignalledLog, action: &str, count: usize) {
    let mut changed = log.changed.subscribe();
    tokio::time::timeout(
        common::WAIT,
        changed.wait_for(|_| {
            log.events()
                .iter()
                .filter(|event| event.action.as_str() == action)
                .count()
                >= count
        }),
    )
    .await
    .unwrap_or_else(|_| panic!("missing {action}: {:?}", log.events()))
    .expect("event signal sender remains alive");
}
fn events(log: &SignalledLog, action: &str) -> Vec<LogEvent> {
    log.events()
        .into_iter()
        .filter(|e| e.action.as_str() == action)
        .collect()
}
fn only(log: &SignalledLog, action: &str) -> LogEvent {
    let events = events(log, action);
    assert_eq!(events.len(), 1, "{action}: {events:?}");
    assert_fixed_row(&events[0]);
    events[0].clone()
}

fn assert_terminal(event: &LogEvent, outcome: &RunOutcome) {
    let (level, label, code) = match outcome {
        RunOutcome::Ok => (Level::Info, "success", None),
        RunOutcome::Refused(_) => (Level::Info, "refused", None),
        RunOutcome::Failed { .. } => (Level::Error, "failed", Some("JOB_FAILED")),
        RunOutcome::TimedOut => (Level::Warn, "timeout", Some("RUN_TIMEOUT")),
    };
    assert_eq!(event.level, level);
    assert_eq!(event.outcome.as_ref().unwrap().as_str(), label);
    assert_eq!(event.diagnostic.as_ref().map(|d| d.code.as_str()), code);
    match outcome {
        RunOutcome::Ok => {
            assert!(!event.fields.contains_key("error") && !event.fields.contains_key("detail"))
        }
        RunOutcome::Refused(reason) => assert_eq!(event.fields["reason"], *reason),
        detail @ RunOutcome::Failed { .. } => assert_eq!(
            event.fields["error"],
            detail
                .to_string()
                .strip_prefix("failed: ")
                .expect("failed detail")
        ),
        RunOutcome::TimedOut => assert_eq!(event.fields["deadline_remaining_ms"].as_u64(), Some(0)),
    }
}
fn assert_envelope(log: &SignalledLog) {
    for event in log.events() {
        assert_eq!(event.service.as_str(), "cron-tests");
        assert!(!event.fields.contains_key("code"));
        assert!(event.trace.is_none() && event.state_transition.is_none());
        assert!(
            !event.fields.contains_key("correlation_id") && !event.fields.contains_key("run_id")
        );
        match event.action.as_str() {
            "run.launched"
            | "due.launched"
            | "run.finished"
            | "due.finished"
            | "target.resolve_failed"
            | "job.join_failed"
            | "run.timed_out"
            | "run.record_failed"
            | "due.record_failed"
            | "due.partial_write"
            | "due.follow_up_failed" => assert!(
                event.correlation_id.is_some(),
                "{} has run context",
                event.action.as_str()
            ),
            "logger.attached"
            | "schedule.reload_failed"
            | "run.skipped_in_flight"
            | "run.missed_skipped"
            | "run.missed_replayed" => assert!(event.correlation_id.is_none()),
            _ => {}
        }
        if let Some(diagnostic) = &event.diagnostic {
            assert_eq!(diagnostic.timestamp, event.timestamp);
        }
        assert!(
            !serde_json::to_string(&event.fields)
                .unwrap()
                .contains("must-not-be-logged")
        );
    }
}

#[tokio::test]
async fn native_worker_and_due_terminal_table_copies_consumer_prose_without_parsing() {
    let outcomes = [
        RunOutcome::Ok,
        RunOutcome::Refused("DUE_JOIN_FAILED: arbitrary; trusted".into()),
        RunOutcome::Failed {
            code: Some("TARGET_RESOLVE_FAILED"),
            message: "arbitrary; trusted".into(),
            recovery: None,
        },
        RunOutcome::TimedOut,
    ];
    for outcome in outcomes {
        for worker_path in [false, true] {
            let log = recorder();
            let fixture = Fixture::new(log.clone());
            let row = fixture.start("terminal");
            if worker_path {
                let worker = fixture.worker(TestJob::returning(outcome.clone())).await;
                fixture.advance(60).await;
                wait_event(&log, "run.finished", 1).await;
                common::shutdown(worker).await;
                assert_terminal(&only(&log, "run.finished"), &outcome);
                assert_eq!(
                    only(&log, "run.launched").fields["schedule"],
                    row.id.to_string()
                );
            } else {
                fixture.clock.advance(chrono::Duration::seconds(60));
                let runs = fixture
                    .scheduler
                    .run_due(TestJob::returning(outcome.clone()))
                    .await
                    .unwrap();
                assert_eq!(runs[0].outcome, outcome);
                assert_terminal(&only(&log, "due.finished"), &outcome);
                assert_eq!(
                    only(&log, "due.launched").fields["schedule"],
                    row.id.to_string()
                );
            }
            assert_eq!(fixture.row(&row).last_outcome, Some(outcome.clone()));
            assert_envelope(&log);
            assert!(log.events().iter().all(|event| {
                event
                    .diagnostic
                    .as_ref()
                    .is_none_or(|d| matches!(d.code.as_str(), "JOB_FAILED" | "RUN_TIMEOUT"))
            }));
        }
    }
}

#[tokio::test]
async fn resolution_and_worker_panic_emit_fixed_origins_before_normalized_terminal() {
    for panic in [false, true] {
        let log = recorder();
        let fixture = Fixture::new(log.clone());
        let mut target = spec("origin");
        if !panic {
            target.hook = HookTarget::Python {
                module: "-invalid-path".into(),
            };
        }
        let row = fixture.scheduler.start(target).unwrap();
        let job: Arc<dyn Job> = Arc::new(TestJob {
            outcome: RunOutcome::Ok,
            stop: StopDecision::Continue,
            panic,
        });
        let worker = fixture.worker(job).await;
        fixture.advance(60).await;
        wait_event(&log, "run.finished", 1).await;
        common::shutdown(worker).await;
        let outcome = fixture.row(&row).last_outcome.unwrap();
        let parts = outcome.failure_parts().unwrap();
        let (action, code, recovery) = if panic {
            (
                "job.join_failed",
                "JOB_JOIN_FAILED",
                "fix the job panic and retry",
            )
        } else {
            (
                "target.resolve_failed",
                "TARGET_RESOLVE_FAILED",
                "fix hook target configuration and retry",
            )
        };
        assert_eq!(parts.code, Some(code));
        assert_eq!(parts.recovery, Some(recovery));
        let origin = only(&log, action);
        assert_eq!(origin.diagnostic.unwrap().code.as_str(), code);
        assert_terminal(&only(&log, "run.finished"), &outcome);
        let all = log.events();
        assert!(
            all.iter()
                .position(|e| e.action.as_str() == action)
                .unwrap()
                < all
                    .iter()
                    .position(|e| e.action.as_str() == "run.finished")
                    .unwrap()
        );
        assert_envelope(&log);
    }
}

#[tokio::test]
async fn due_store_failure_and_fencing_table_preserves_committed_outcome() {
    let cases = [
        (
            Operation::Record,
            vec![Answer::Fail],
            "due.record_failed",
            false,
        ),
        (Operation::Record, vec![Answer::Fence], "due.fenced", false),
        (Operation::Next, vec![Answer::Fail], "due.next_failed", true),
        (Operation::Next, vec![Answer::Fence], "due.fenced", false),
        (
            Operation::Next,
            vec![Answer::Pass, Answer::Fence],
            "due.partial_write",
            true,
        ),
        (
            Operation::Next,
            vec![Answer::Pass, Answer::Fail],
            "due.follow_up_failed",
            true,
        ),
    ];
    for (operation, answers, action, recorded) in cases {
        let log = recorder();
        let fixture = Fixture::new(log.clone());
        let row = fixture.start("due-fault");
        fixture.store.plant(operation, answers);
        fixture.clock.advance(chrono::Duration::seconds(60));
        let runs = fixture
            .scheduler
            .run_due(TestJob::returning(RunOutcome::Ok))
            .await
            .unwrap();
        only(&log, action);
        assert_eq!(fixture.row(&row).last_outcome.is_some(), recorded);
        assert_eq!(events(&log, "due.finished").len(), usize::from(recorded));
        if !runs.is_empty() {
            assert_eq!(runs[0].outcome, RunOutcome::Ok);
        }
        assert_envelope(&log);
    }
}

#[tokio::test]
async fn worker_write_failure_rows_keep_stop_disable_and_retry_behavior() {
    for (operation, action) in [
        (Operation::Record, "run.record_failed"),
        (Operation::Next, "schedule.next_failed"),
        (Operation::Stop, "schedule.stop_failed"),
        (Operation::Disable, "schedule.disable_failed"),
    ] {
        let log = recorder();
        let fixture = Fixture::new(log.clone());
        let row = fixture.start("worker-fault");
        fixture.store.plant(operation, [Answer::Fail]);
        let job = match operation {
            Operation::Stop => TestJob::stopping(StopDecision::Delete("done".into())),
            Operation::Disable => TestJob::stopping(StopDecision::Disable("quiet".into())),
            _ => TestJob::returning(RunOutcome::Ok),
        };
        let worker = fixture.worker(job).await;
        fixture.advance(60).await;
        wait_event(&log, action, 1).await;
        assert!(fixture.row(&row).is_active());
        common::shutdown(worker).await;
        only(&log, action);
        assert_envelope(&log);
    }
    let log = recorder();
    let fixture = Fixture::new(log.clone());
    fixture.start("reload");
    fixture.store.plant(Operation::List, [Answer::Fail]);
    let worker = fixture.worker(TestJob::returning(RunOutcome::Ok)).await;
    wait_event(&log, "schedule.reload_failed", 1).await;
    fixture.advance(1).await;
    common::shutdown(worker).await;
    only(&log, "schedule.reload_failed");
}

#[tokio::test]
async fn successful_worker_stop_disable_and_generation_fence_rows_are_exact() {
    for (decision, action) in [
        (StopDecision::Delete("done".into()), "schedule.stopped"),
        (StopDecision::Disable("quiet".into()), "schedule.disabled"),
    ] {
        let log = recorder();
        let fixture = Fixture::new(log.clone());
        let row = fixture.start("stop");
        let worker = fixture.worker(TestJob::stopping(decision)).await;
        fixture.advance(60).await;
        wait_event(&log, action, 1).await;
        common::shutdown(worker).await;
        assert_eq!(only(&log, action).outcome.unwrap().as_str(), "stopped");
        assert!(fixture.row(&row).last_outcome.is_some() || !fixture.row(&row).is_active());
        if action == "schedule.disabled" {
            assert_terminal(
                &only(&log, "run.finished"),
                &RunOutcome::Refused("quiet".into()),
            );
        }
    }
    for operation in [
        Operation::Record,
        Operation::Next,
        Operation::Stop,
        Operation::Disable,
    ] {
        let log = recorder();
        let fixture = Fixture::new(log.clone());
        fixture.start("fenced");
        fixture.store.plant(operation, [Answer::Fence]);
        let job = match operation {
            Operation::Stop => TestJob::stopping(StopDecision::Delete("done".into())),
            Operation::Disable => TestJob::stopping(StopDecision::Disable("quiet".into())),
            _ => TestJob::returning(RunOutcome::Ok),
        };
        let worker = fixture.worker(job).await;
        fixture.advance(60).await;
        wait_event(&log, "run.fenced", 1).await;
        common::shutdown(worker).await;
        assert_eq!(
            only(&log, "run.fenced").diagnostic.unwrap().code.as_str(),
            "SCHEDULE_FENCED"
        );
    }
}

struct HangingJob {
    entered: tokio::sync::watch::Sender<Option<Instant>>,
}
#[async_trait]
impl Job for HangingJob {
    async fn should_stop(&self, _: &Value) -> StopDecision {
        StopDecision::Continue
    }
    async fn run(&self, _: &Value, deadline: Instant) -> RunOutcome {
        self.entered.send_replace(Some(deadline));
        std::future::pending().await
    }
}
async fn entered(job: &HangingJob) -> Instant {
    let mut entered = job.entered.subscribe();
    tokio::time::timeout(common::WAIT, entered.wait_for(Option::is_some))
        .await
        .unwrap()
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn skipped_missed_cancelled_and_timeout_rows_follow_manual_clock_decisions() {
    for (policy, action) in [
        (MissedTickPolicy::Coalesce, "run.missed_replayed"),
        (MissedTickPolicy::Skip, "run.missed_skipped"),
    ] {
        let log = recorder();
        let mut fixture = Fixture::new(log.clone());
        fixture.scheduler = fixture.scheduler.with_missed_tick_policy(policy);
        fixture.start("missed");
        let worker = fixture.worker(TestJob::returning(RunOutcome::Ok)).await;
        fixture.advance(180).await;
        wait_event(&log, action, 1).await;
        common::shutdown(worker).await;
        only(&log, action);
    }
    let log = recorder();
    let fixture = Fixture::new(log.clone());
    let mut target = spec("hanging");
    target.timeout = sc_cron::RunTimeout::new(Duration::from_secs(180)).unwrap();
    let row = fixture.scheduler.start(target).unwrap();
    let job = Arc::new(HangingJob {
        entered: tokio::sync::watch::channel(None).0,
    });
    let worker = fixture.worker(job.clone()).await;
    fixture.advance(60).await;
    entered(&job).await;
    fixture.advance(60).await;
    wait_event(&log, "run.skipped_in_flight", 1).await;
    only(&log, "run.skipped_in_flight");
    fixture
        .scheduler
        .set_enabled(&row.spec.name, false)
        .unwrap();
    wait_event(&log, "schedule.cancelled", 1).await;
    common::shutdown(worker).await;
    only(&log, "schedule.cancelled");
    let log = recorder();
    let fixture = Fixture::new(log.clone());
    let row = fixture.start("timeout");
    let job = Arc::new(HangingJob {
        entered: tokio::sync::watch::channel(None).0,
    });
    let worker = fixture.worker(job.clone()).await;
    fixture.advance(60).await;
    let deadline = entered(&job).await;
    fixture.advance(20).await;
    wait_event(&log, "run.finished", 1).await;
    common::shutdown(worker).await;
    assert_eq!(deadline, fixture.clock.monotonic_now());
    assert_eq!(fixture.row(&row).last_outcome, Some(RunOutcome::TimedOut));
    assert_eq!(
        only(&log, "run.timed_out").fields["deadline_remaining_ms"].as_u64(),
        Some(0)
    );
    assert_terminal(&only(&log, "run.finished"), &RunOutcome::TimedOut);
}

#[tokio::test]
async fn due_final_stop_recovery_distinguishes_failure_fence_and_success() {
    for answer in [Answer::Fail, Answer::Fence, Answer::Pass] {
        let log = recorder();
        let fixture = Fixture::new(log.clone());
        let row = fixture
            .scheduler
            .start(
                ScheduleSpec::new(
                    "final",
                    "0 1 0 19 10 * 2026",
                    Duration::from_secs(20),
                    json!({}),
                )
                .unwrap(),
            )
            .unwrap();
        fixture.store.plant(Operation::Stop, [Answer::Fail, answer]);
        fixture.clock.advance(chrono::Duration::seconds(60));
        let runs = fixture
            .scheduler
            .run_due(TestJob::returning(RunOutcome::Ok))
            .await
            .unwrap();
        assert_eq!(runs.len(), 1);
        only(&log, "due.finished");
        only(&log, "due.follow_up_failed");
        assert!(fixture.row(&row).is_active());
        let runs = fixture
            .scheduler
            .run_due(TestJob::returning(RunOutcome::Failed {
                code: None,
                message: "must not rerun".into(),
                recovery: None,
            }))
            .await
            .unwrap();
        assert!(runs.is_empty());
        let action = match answer {
            Answer::Fail => "due.stop_failed",
            Answer::Fence => "due.fenced",
            Answer::Pass => "due.stopped",
        };
        only(&log, action);
        assert_eq!(fixture.row(&row).last_outcome, Some(RunOutcome::Ok));
    }
}

#[tokio::test]
async fn rejecting_every_event_preserves_due_results_and_worker_stop_retry_and_deadline() {
    let accepted = recorder();
    let rejected = Arc::new(RejectingCanonicalLog::new(
        ServiceName::new("reject").unwrap(),
    ));
    let mut snapshots = Vec::new();
    for logger in [
        accepted.clone() as SharedCanonicalLog,
        rejected.clone() as SharedCanonicalLog,
    ] {
        for decision in [
            StopDecision::Continue,
            StopDecision::Disable("quiet".into()),
            StopDecision::Delete("done".into()),
        ] {
            let fixture = Fixture::new(logger.clone());
            let row = fixture.start("decision");
            fixture.clock.advance(chrono::Duration::seconds(60));
            let runs = fixture
                .scheduler
                .run_due(TestJob::stopping(decision))
                .await
                .unwrap();
            let state = fixture.row(&row);
            snapshots.push((
                runs[0].outcome.clone(),
                state.is_active(),
                state.enabled,
                state.last_outcome.clone(),
            ));
        }
        let fixture = Fixture::new(logger.clone());
        let row = fixture.start("retry");
        fixture.store.inner.fail_next_stop();
        let worker = fixture
            .worker(TestJob::stopping(StopDecision::Delete("done".into())))
            .await;
        fixture.advance(60).await;
        fixture.store.inner.wait_failures(1).await;
        fixture.advance(1).await;
        fixture.advance(59).await;
        fixture.store.inner.wait_stopped(&row, "done").await;
        common::shutdown(worker).await;
        let state = fixture.row(&row);
        snapshots.push((
            RunOutcome::Ok,
            state.is_active(),
            state.enabled,
            state.last_outcome.clone(),
        ));
        let fixture = Fixture::new(logger);
        let row = fixture.start("deadline");
        let job = Arc::new(HangingJob {
            entered: tokio::sync::watch::channel(None).0,
        });
        let worker = fixture.worker(job.clone()).await;
        fixture.advance(60).await;
        let deadline = entered(&job).await;
        fixture.advance(20).await;
        fixture
            .store
            .inner
            .wait_recorded(&row, RunOutcome::TimedOut)
            .await;
        common::shutdown(worker).await;
        assert_eq!(deadline, fixture.clock.monotonic_now());
        let state = fixture.row(&row);
        snapshots.push((
            RunOutcome::TimedOut,
            state.is_active(),
            state.enabled,
            state.last_outcome,
        ));
    }
    assert_eq!(&snapshots[..5], &snapshots[5..]);
    assert!(rejected.attempts() > 10);
}

#[cfg(feature = "monty")]
async fn monty_outcome_table(only_timeout: bool) {
    let sources = [
        "def cron_stop(hook):\n return {'action': 'continue', 'reason': 'ok'}\ndef cron_tick(hook):\n return None\n",
        "def cron_stop(hook):\n return {'action': 'continue', 'reason': 'ok'}\ndef cron_tick(hook):\n raise ValueError('consumer failure')\n",
        "def cron_stop(hook):\n return {'action': 'disable', 'reason': 'quiet'}\ndef cron_tick(hook):\n return None\n",
        "def cron_stop(hook):\n return {'action': 'continue', 'reason': 'ok'}\ndef cron_tick(hook):\n while True:\n  advance_clock()\n",
    ];
    for (index, source) in sources.into_iter().enumerate() {
        if (index == 3) != only_timeout {
            continue;
        }
        for worker_path in [false, true] {
            let log = recorder();
            let reject = Arc::new(RejectingCanonicalLog::new(
                ServiceName::new("reject-monty").unwrap(),
            ));
            let mut states = Vec::new();
            for logger in [
                log.clone() as SharedCanonicalLog,
                reject.clone() as SharedCanonicalLog,
            ] {
                let mut fixture = Fixture::new(logger);
                let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                let mut target = spec("monty");
                target.hook = HookTarget::monty(source).unwrap();
                if index == 3 {
                    // The interpreter's real-time budget is only a hang backstop.
                    // This host call advances the scheduler clock to its deadline.
                    target.timeout = sc_cron::RunTimeout::new(Duration::from_secs(3600)).unwrap();
                    let clock = fixture.clock.clone();
                    let seen = calls.clone();
                    let registry = sc_cron::MontyHostRegistry::new()
                        .register("advance_clock", move |_: &sc_cron::MontyHostCall| {
                            if seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) != 0 {
                                return Err(CronError::InvalidSpec(
                                    "deadline was not honored".into(),
                                ));
                            }
                            clock.advance(chrono::Duration::hours(1));
                            Ok(Value::Null)
                        })
                        .unwrap();
                    fixture.scheduler = fixture.scheduler.with_monty_hosts(registry);
                }
                let row = fixture.scheduler.start(target).unwrap();
                if worker_path {
                    let worker = fixture
                        .worker(TestJob::returning(RunOutcome::Failed {
                            code: None,
                            message: "wrong target".into(),
                            recovery: None,
                        }))
                        .await;
                    fixture.advance(60).await;
                    if index == 2 {
                        fixture.store.inner.wait_disabled(&row, "quiet").await;
                    } else {
                        fixture.store.inner.wait_write("Monty outcome recorded", |write| {
                            matches!(write, common::Write::Run { id, changed: true, .. } if *id == row.id)
                        }).await;
                    }
                    common::shutdown(worker).await;
                } else {
                    fixture.clock.advance(chrono::Duration::seconds(60));
                    let runs = fixture
                        .scheduler
                        .run_due(TestJob::returning(RunOutcome::Failed {
                            code: None,
                            message: "wrong target".into(),
                            recovery: None,
                        }))
                        .await
                        .unwrap();
                    assert_eq!(runs.len(), 1);
                }
                if index == 3 {
                    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
                }
                let state = fixture.row(&row);
                states.push((
                    state.last_outcome.clone().unwrap(),
                    state.is_active(),
                    state.enabled,
                ));
            }
            assert_eq!(states[0], states[1]);
            if index == 3 {
                assert_eq!(states[0].0, RunOutcome::TimedOut);
            }
            assert!(reject.attempts() > 1);
            let action = if worker_path {
                "run.finished"
            } else {
                "due.finished"
            };
            if worker_path && index == 2 {
                only(&log, "schedule.disabled");
            }
            assert_terminal(&only(&log, action), &states[0].0);
            let launched = only(
                &log,
                if worker_path {
                    "run.launched"
                } else {
                    "due.launched"
                },
            );
            assert_eq!(launched.correlation_id, only(&log, action).correlation_id);
            assert_envelope(&log);
        }
    }
}

#[cfg(feature = "monty")]
#[tokio::test]
async fn monty_recording_and_rejection_preserve_success_failure_refusal_and_timeout() {
    let root = std::env::var_os("SC_CRON_TIMEOUT_WITNESS_ROOT").map(std::path::PathBuf::from);
    if let Some(root) = &root {
        std::fs::write(root.join("ready"), "ready").unwrap();
    }
    monty_outcome_table(root.is_some()).await;
    if let Some(root) = root {
        std::fs::write(root.join("result"), "passed").unwrap();
    }
}

#[cfg(feature = "monty")]
#[test]
fn monty_nonterminating_feeds_have_external_deadline() {
    let root = tempfile::tempdir().unwrap();
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "monty_recording_and_rejection_preserve_success_failure_refusal_and_timeout",
            "--nocapture",
        ])
        .env("SC_CRON_TIMEOUT_WITNESS_ROOT", root.path());
    let output = owned_child::output(&mut command, owned_child::FAILURE_GUARD);
    assert!(
        root.path().join("ready").is_file(),
        "child never became ready"
    );
    assert!(
        output.status.success(),
        "deadline subprocess failed: {}\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("result")).unwrap(),
        "passed"
    );
}

fn assert_fixed_row(event: &LogEvent) {
    let (target, level, outcome, code, fields): (&str, Level, Option<&str>, Option<&str>, &[&str]) =
        match event.action.as_str() {
            "target.resolve_failed" => (
                "cron.worker",
                Level::Warn,
                Some("failed"),
                Some("TARGET_RESOLVE_FAILED"),
                &["schedule", "target", "error"],
            ),
            "schedule.reload_failed" => (
                "cron.worker",
                Level::Error,
                Some("failed"),
                Some("SCHEDULE_RELOAD_FAILED"),
                &["error"],
            ),
            "schedule.cancelled" => (
                "cron.worker",
                Level::Info,
                Some("stopped"),
                None,
                &["schedule", "reason"],
            ),
            "run.timed_out" => (
                "cron.worker",
                Level::Warn,
                Some("timeout"),
                Some("RUN_TIMEOUT"),
                &["schedule", "deadline_remaining_ms"],
            ),
            "run.skipped_in_flight" => (
                "cron.worker",
                Level::Info,
                None,
                None,
                &["schedule", "reason"],
            ),
            "run.missed_skipped" => ("cron.worker", Level::Info, None, None, &["schedule"]),
            "run.missed_replayed" => ("cron.worker", Level::Info, None, None, &["schedule"]),
            "run.launched" => (
                "cron.worker",
                Level::Info,
                None,
                None,
                &["schedule", "deadline_remaining_ms"],
            ),
            "run.record_failed" => (
                "cron.worker",
                Level::Error,
                Some("failed"),
                Some("RUN_RECORD_FAILED"),
                &["schedule", "error"],
            ),
            "schedule.next_failed" => (
                "cron.worker",
                Level::Error,
                Some("failed"),
                Some("SCHEDULE_NEXT_FAILED"),
                &["schedule", "error"],
            ),
            "schedule.stopped" => (
                "cron.worker",
                Level::Info,
                Some("stopped"),
                None,
                &["schedule", "reason"],
            ),
            "schedule.stop_failed" => (
                "cron.worker",
                Level::Error,
                Some("failed"),
                Some("SCHEDULE_STOP_FAILED"),
                &["schedule", "error"],
            ),
            "schedule.disabled" => (
                "cron.worker",
                Level::Info,
                Some("stopped"),
                None,
                &["schedule", "reason"],
            ),
            "schedule.disable_failed" => (
                "cron.worker",
                Level::Error,
                Some("failed"),
                Some("SCHEDULE_DISABLE_FAILED"),
                &["schedule", "error"],
            ),
            "run.fenced" => (
                "cron.worker",
                Level::Warn,
                Some("fenced"),
                Some("SCHEDULE_FENCED"),
                &["schedule", "operation"],
            ),
            "due.launched" => (
                "cron.scheduler",
                Level::Info,
                None,
                None,
                &["schedule", "deadline_remaining_ms"],
            ),
            "due.fenced" => (
                "cron.scheduler",
                Level::Warn,
                Some("fenced"),
                Some("SCHEDULE_FENCED"),
                &["schedule", "operation"],
            ),
            "due.partial_write" => (
                "cron.scheduler",
                Level::Warn,
                Some("partial"),
                Some("FOLLOW_UP_FENCED"),
                &["schedule", "outcome"],
            ),
            "due.follow_up_failed" => (
                "cron.scheduler",
                Level::Error,
                Some("partial"),
                Some("FOLLOW_UP_WRITE_FAILED"),
                &["schedule", "error", "outcome"],
            ),
            "due.record_failed" => (
                "cron.scheduler",
                Level::Error,
                Some("failed"),
                Some("RUN_RECORD_FAILED"),
                &["schedule", "error"],
            ),
            "due.stopped" => (
                "cron.scheduler",
                Level::Info,
                Some("stopped"),
                None,
                &["schedule"],
            ),
            "due.stop_failed" => (
                "cron.scheduler",
                Level::Error,
                Some("failed"),
                Some("SCHEDULE_STOP_FAILED"),
                &["schedule", "error"],
            ),
            "due.next_failed" => (
                "cron.scheduler",
                Level::Error,
                Some("failed"),
                Some("SCHEDULE_NEXT_FAILED"),
                &["schedule", "error"],
            ),
            "job.join_failed" => (
                "cron.worker",
                Level::Error,
                Some("failed"),
                Some("JOB_JOIN_FAILED"),
                &["schedule", "error"],
            ),
            "due.join_failed" => (
                "cron.scheduler",
                Level::Error,
                Some("failed"),
                Some("DUE_JOIN_FAILED"),
                &["schedule", "error"],
            ),
            "due.task_failed" => (
                "cron.scheduler",
                Level::Error,
                Some("failed"),
                Some("RUN_TASK_FAILED"),
                &["schedule", "error"],
            ),
            "monty.resolve_failed" => (
                "cron.scheduler",
                Level::Error,
                Some("failed"),
                Some("MONTY_RESOLVE"),
                &["schedule", "error"],
            ),
            "monty.tick_failed" => (
                "cron.scheduler",
                Level::Error,
                Some("failed"),
                Some("MONTY_TICK"),
                &["schedule", "error"],
            ),
            "feed.join_failed" => (
                "cron.monty",
                Level::Error,
                Some("failed"),
                Some("FEED_JOIN_FAILED"),
                &["schedule", "error"],
            ),
            "run.finished" | "due.finished" => {
                assert!(event.fields["schedule"].is_string());
                return;
            }
            other => panic!("unexpected event action: {other}"),
        };
    assert_eq!(event.target.as_str(), target);
    assert_eq!(event.level, level);
    assert_eq!(event.outcome.as_ref().map(|v| v.as_str()), outcome);
    assert_eq!(event.diagnostic.as_ref().map(|v| v.code.as_str()), code);
    for field in fields {
        if *field == "deadline_remaining_ms" {
            assert!(event.fields[*field].as_u64().is_some());
        } else {
            assert!(
                event.fields[*field].is_string(),
                "missing {field}: {event:?}"
            );
        }
    }
}

#[tokio::test]
async fn logical_occurrences_and_restarted_generations_have_distinct_correlations() {
    let sources: &[Option<&str>] = &[
        None,
        #[cfg(feature = "monty")]
        Some(
            "def cron_stop(hook):\n return {'action': 'continue', 'reason': 'ok'}\ndef cron_tick(hook):\n return None\n",
        ),
    ];
    for &source in sources {
        for worker_path in [false, true] {
            let log = recorder();
            let fixture = Fixture::new(log.clone());
            let mut target = spec("occurrences");
            if let Some(source) = source {
                target.hook = HookTarget::monty(source).unwrap();
            }
            let mut row = fixture.scheduler.start(target.clone()).unwrap();
            let first_generation = row.generation;
            let mut correlations = Vec::new();
            for occurrence in 0..3 {
                if occurrence == 2 {
                    fixture
                        .scheduler
                        .stop(row.id, row.generation, "restart")
                        .unwrap();
                    let restarted = fixture.scheduler.start(target.clone()).unwrap();
                    assert_eq!(restarted.id, row.id);
                    assert_ne!(restarted.generation, first_generation);
                    row = restarted;
                }
                let selected = fixture.row(&row).next_run_at.unwrap().as_datetime();
                let expected = format!(
                    "cron-s{}-g{}-t{}-n{}",
                    row.id,
                    row.generation,
                    selected.timestamp(),
                    selected.timestamp_subsec_nanos()
                );
                if worker_path {
                    let worker = fixture.worker(TestJob::returning(RunOutcome::Ok)).await;
                    fixture.advance(60).await;
                    wait_event(&log, "run.finished", occurrence + 1).await;
                    assert_eq!(events(&log, "run.finished").len(), occurrence + 1);
                    common::shutdown(worker).await;
                } else {
                    fixture.clock.advance(chrono::Duration::seconds(60));
                    assert_eq!(
                        fixture
                            .scheduler
                            .run_due(TestJob::returning(RunOutcome::Ok))
                            .await
                            .unwrap()[0]
                            .outcome,
                        RunOutcome::Ok
                    );
                }
                let launch_action = if worker_path {
                    "run.launched"
                } else {
                    "due.launched"
                };
                let finish_action = if worker_path {
                    "run.finished"
                } else {
                    "due.finished"
                };
                let events = log.events();
                let launch = events
                    .iter()
                    .filter(|event| event.action.as_str() == launch_action)
                    .nth(occurrence)
                    .unwrap();
                let finish = events
                    .iter()
                    .filter(|event| event.action.as_str() == finish_action)
                    .nth(occurrence)
                    .unwrap();
                assert_eq!(launch.correlation_id.as_ref().unwrap().as_str(), expected);
                assert_eq!(launch.correlation_id, finish.correlation_id);
                correlations.push(launch.correlation_id.clone().unwrap());
            }
            assert_ne!(correlations[0], correlations[1]);
            assert_ne!(correlations[1], correlations[2]);
            assert_envelope(&log);
        }
    }
}
