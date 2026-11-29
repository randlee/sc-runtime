#[cfg(windows)]
mod common {
    pub(super) const WAIT: std::time::Duration = std::time::Duration::from_secs(5);
}
#[path = "../tests/hook_environment/owned_child.rs"]
mod owned_child;
fn python_program() -> &'static str {
    if cfg!(windows) { "python" } else { "python3" }
}
fn supervised(name: &str) -> bool {
    if std::env::var("SC_C5_OWNED_TEST").as_deref() == Ok(name) {
        return false;
    }
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            &format!("sqlite::cooperative_tests::{name}"),
            "--nocapture",
        ])
        .env("SC_C5_OWNED_TEST", name);
    // Leave room for the child's own failure-only handshake guard and cleanup
    // to report their diagnostics before this enclosing owner reclaims it.
    let output = owned_child::output(&mut command, Duration::from_secs(900));
    assert!(
        output.status.success(),
        "owned test failed: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    true
}
// Causal tests use held physical locks and commit-hook barriers, with watchdogs only for failure.
use super::*;
use crate::{
    CommitAdmission, PersistenceOutcome, ScheduleQuery, ScheduleSelection, Scheduler,
    ShutdownBudget, ShutdownStatus, StoreOperationContext, SystemClock, SystemJitter,
};
use std::sync::{Arc, mpsc};
use std::time::Instant;

type TestScheduler = Scheduler<SqliteScheduleStore, SystemClock, SystemJitter>;
fn make_scheduler(capacity: u32) -> TestScheduler {
    Scheduler::new(
        Arc::new(SqliteScheduleStore::open_in_memory(ScheduleLimits::default()).unwrap()),
        Arc::new(SystemClock),
        Arc::new(SystemJitter),
    )
    .with_command_capacity(capacity)
    .unwrap()
}
fn spec(name: &str) -> ScheduleSpec {
    ScheduleSpec::new(
        name,
        "* * * * *",
        Duration::from_secs(1),
        serde_json::json!({}),
    )
    .unwrap()
}
struct Noop;
#[async_trait::async_trait]
impl crate::Job for Noop {
    async fn run(&self, _: &serde_json::Value, _: Instant) -> RunOutcome {
        RunOutcome::Ok
    }
    async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
        crate::StopDecision::Continue
    }
}
struct PhysicalTask<T> {
    thread: std::thread::JoinHandle<T>,
    completed: mpsc::Receiver<()>,
}

fn spawn_physical<T: Send + 'static>(
    operation: impl FnOnce() -> T + Send + 'static,
) -> PhysicalTask<T> {
    let (finished, completed) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        struct NotifyOnDrop(mpsc::Sender<()>);
        impl Drop for NotifyOnDrop {
            fn drop(&mut self) {
                let _ = self.0.send(());
            }
        }
        let _finished = NotifyOnDrop(finished);
        operation()
    });
    PhysicalTask { thread, completed }
}

fn hold(store: Arc<SqliteScheduleStore>) -> (mpsc::Sender<()>, PhysicalTask<()>) {
    let (held, entered) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let thread = spawn_physical(move || {
        let _connection = store.connection.lock().unwrap();
        held.send(()).unwrap();
        let _ = wait.recv();
    });
    eprintln!("waiting for connection holder readiness");
    entered
        .recv_timeout(TEST_HANG_BACKSTOP)
        .expect("HANG waiting for connection holder");
    (release, thread)
}
// Release and physically join even if an assertion/watchdog fails.
struct HeldConnection(Option<mpsc::Sender<()>>, Option<PhysicalTask<()>>);
impl Drop for HeldConnection {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            let _ = release.send(());
        }
        if let Some(holder) = self.1.take() {
            let _ = physical_join(holder);
        }
    }
}

fn physical_join<T>(task: PhysicalTask<T>) -> std::thread::Result<T> {
    if let Err(error) = task.completed.recv_timeout(TEST_HANG_BACKSTOP) {
        let message = format!("HANG waiting for physical thread completion: {error}");
        if std::thread::panicking() {
            eprintln!("{message}");
            return Err(Box::new(message));
        }
        panic!("{message}");
    }
    task.thread.join()
}
struct PhysicalThread<T> {
    thread: Option<PhysicalTask<T>>,
    release: mpsc::Sender<()>,
}
impl<T> PhysicalThread<T> {
    fn new(thread: PhysicalTask<T>, release: mpsc::Sender<()>) -> Self {
        Self {
            thread: Some(thread),
            release,
        }
    }
    fn join(mut self) -> std::thread::Result<T> {
        match self.thread.take() {
            Some(thread) => physical_join(thread),
            None => unreachable!("join owner consumed"),
        }
    }
}
impl<T> Drop for PhysicalThread<T> {
    fn drop(&mut self) {
        let _ = self.release.send(());
        if let Some(thread) = self.thread.take() {
            let _ = physical_join(thread);
        }
    }
}

const TEST_HANG_BACKSTOP: Duration = Duration::from_secs(300);

async fn wait_counts(
    context: &StoreOperationContext,
    name: &str,
    condition: impl Fn((usize, u32)) -> bool,
) {
    eprintln!(
        "waiting for {name}; current admission counts: {:?}",
        context.state.counts()
    );
    let wait = async {
        loop {
            let notified = context.state.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if condition(context.state.counts()) {
                return;
            }
            notified.await;
        }
    };
    tokio::time::timeout(TEST_HANG_BACKSTOP, wait)
        .await
        .unwrap_or_else(|_| {
            panic!(
                "HANG waiting for {name}; admission counts: {:?}",
                context.state.counts()
            )
        });
}

async fn commands(context: &StoreOperationContext, count: u32) {
    wait_counts(context, "command admission", |counts| counts.1 == count).await;
}

fn assert_reason(error: CronError, reason: &str) {
    let CronError::Store(error) = error else {
        panic!("expected store error");
    };
    assert_eq!(error.context(), reason);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn held_initial_load_and_cancelled_waiters_retain_capacity_until_physical_completion() {
    if supervised(
        "held_initial_load_and_cancelled_waiters_retain_capacity_until_physical_completion",
    ) {
        return;
    }
    let scheduler = Arc::new(make_scheduler(1));
    let (release, holder) = hold(Arc::clone(scheduler.store()));
    let _holder = HeldConnection(Some(release.clone()), Some(holder));
    let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
    let control = worker.stop_control();
    let context = control.operation_context();
    let admitted = {
        let scheduler = Arc::clone(&scheduler);
        let context = context.clone();
        tokio::spawn(async move { scheduler.start_with_context(spec("held"), context).await })
    };
    commands(&context, 1).await;
    assert_reason(
        scheduler
            .query_with_context(ScheduleQuery::default(), context.clone())
            .await
            .unwrap_err(),
        "command_capacity_exhausted",
    );
    admitted.abort();
    let _ = admitted.await;
    assert_eq!(
        context.state.counts().1,
        1,
        "dropping transport must retain the root permit"
    );
    let now = Instant::now();
    control
        .request_stop(
            ShutdownBudget::new(
                now + Duration::from_secs(60),
                now + Duration::from_secs(120),
            )
            .unwrap(),
        )
        .unwrap();
    control
        .request_stop(
            ShutdownBudget::new(
                now + Duration::from_secs(100),
                now + Duration::from_secs(200),
            )
            .unwrap(),
        )
        .unwrap();
    let budget = context.state.budget().unwrap();
    assert!(budget.grace() <= Instant::now());
    assert_eq!(budget.cleanup(), now + Duration::from_secs(120));
    // Physical mutex remains held: cancellation must reach waiting store work independently.
    tokio::time::timeout(TEST_HANG_BACKSTOP, context.state.join())
        .await
        .expect("HANG waiting for physical operation join");
    assert_eq!(context.state.counts(), (0, 0));
    let report = tokio::time::timeout(TEST_HANG_BACKSTOP, worker.join_owned())
        .await
        .expect("HANG waiting for worker join")
        .unwrap();
    assert!(report.grace_exceeded);
    let _ = release.send(());
    assert!(scheduler.store().list_active().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_default64_is_shared_by_handles_and_configuration_latches() {
    if supervised("full_default64_is_shared_by_handles_and_configuration_latches") {
        return;
    }
    let scheduler = Arc::new(Scheduler::new(
        Arc::new(SqliteScheduleStore::open_in_memory(ScheduleLimits::default()).unwrap()),
        Arc::new(SystemClock),
        Arc::new(SystemJitter),
    ));
    let (release, holder) = hold(Arc::clone(scheduler.store()));
    let _holder = HeldConnection(Some(release.clone()), Some(holder));
    let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
    let control = worker.stop_control();
    let context = control.operation_context();
    assert!(scheduler.share().with_command_capacity(2).is_err());
    let mut waiters = Vec::new();
    for n in 0..64 {
        let shared = scheduler.share();
        let context = context.clone();
        waiters.push(tokio::spawn(async move {
            shared
                .start_with_context(spec(&format!("queued-{n}")), context)
                .await
        }));
    }
    commands(&context, 64).await;
    assert_reason(
        scheduler
            .share()
            .query_with_context(ScheduleQuery::default(), context.clone())
            .await
            .unwrap_err(),
        "command_capacity_exhausted",
    );
    control.cancel_now();
    for waiter in waiters {
        assert!(waiter.await.unwrap().is_err());
    }
    tokio::time::timeout(TEST_HANG_BACKSTOP, worker.join_owned())
        .await
        .expect("HANG waiting for cancelled worker join")
        .unwrap();
    let _ = release.send(());
    assert!(scheduler.store().list_active().unwrap().is_empty());
    for capacity in [0, 65537] {
        assert!(make_scheduler(1).with_command_capacity(capacity).is_err());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_grace_expiry_is_published_without_join_or_releasing_connection() {
    if supervised("real_grace_expiry_is_published_without_join_or_releasing_connection") {
        return;
    }
    let scheduler = make_scheduler(2);
    let (release, holder) = hold(Arc::clone(scheduler.store()));
    let _holder = HeldConnection(Some(release.clone()), Some(holder));
    let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
    let control = worker.stop_control();
    let mut status = control.subscribe_status();
    let context = control.operation_context();
    wait_counts(&context, "initial load admission", |counts| counts.0 > 0).await;
    let now = Instant::now();
    let grace = now + Duration::from_nanos(1);
    let cleanup = grace + Duration::from_nanos(1);
    *context.state.forced_now.lock().unwrap() = Some(now);
    let (advance, injected) = tokio::sync::oneshot::channel();
    *context.state.injected_cutoff.lock().unwrap() = Some(injected);
    control
        .request_stop(ShutdownBudget::new(grace, cleanup).unwrap())
        .unwrap();
    tokio::time::timeout(TEST_HANG_BACKSTOP, context.state.timer_armed.notified())
        .await
        .expect("HANG waiting for timer to arm");
    *context.state.forced_now.lock().unwrap() = Some(grace);
    advance.send(grace).expect("advance injected cutoff");
    tokio::time::timeout(
        TEST_HANG_BACKSTOP,
        status.wait_for(|status| *status == ShutdownStatus::DeadlineExceeded),
    )
    .await
    .expect("HANG waiting for deadline status")
    .unwrap();
    assert!(control.operation_context().check().is_err());
    tokio::time::timeout(TEST_HANG_BACKSTOP, worker.join_owned())
        .await
        .expect("HANG joining worker after injected expiry")
        .unwrap();
}

#[tokio::test]
async fn completed_work_retains_missed_deadline_status_before_timer_is_polled() {
    if supervised("completed_work_retains_missed_deadline_status_before_timer_is_polled") {
        return;
    }
    for cleanup in [false, true] {
        let controller = Arc::new(crate::operation::Controller::new());
        // No spawned timer can run until the first await. The physical operation
        // completes after the chosen cutoff, then the worker finishes before stop.
        let cutoff = Instant::now();
        let guard = controller.register(cleanup, None, false).unwrap();
        drop(guard);
        controller.worker_finished();
        let mut status = controller.subscribe();
        controller
            .stop(ShutdownBudget::new(cutoff, cutoff).unwrap())
            .unwrap();
        assert_eq!(
            *status.borrow_and_update(),
            ShutdownStatus::DeadlineExceeded
        );
        controller.join().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn query_is_bounded_includes_ended_and_end_fences_replacement() {
    if supervised("query_is_bounded_includes_ended_and_end_fences_replacement") {
        return;
    }
    let scheduler = make_scheduler(2);
    let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
    let control = worker.stop_control();
    let context = control.operation_context();
    let a = scheduler
        .start_with_context(spec("a"), context.clone())
        .await
        .unwrap();
    let b = scheduler
        .start_with_context(spec("b"), context.clone())
        .await
        .unwrap();
    scheduler
        .stop_with_context(a.id, a.generation, "ended".into(), context.clone())
        .await
        .unwrap();
    let page = scheduler
        .query_with_context(
            ScheduleQuery {
                selection: ScheduleSelection::All,
                limit: 1,
                ..Default::default()
            },
            context.clone(),
        )
        .await
        .unwrap();
    assert_eq!(page.items[0].id, a.id);
    assert_eq!(page.next_after_id, Some(a.id));
    let next = scheduler
        .query_with_context(
            ScheduleQuery {
                selection: ScheduleSelection::All,
                limit: 1,
                after_id: page.next_after_id,
                ..Default::default()
            },
            context.clone(),
        )
        .await
        .unwrap();
    assert_eq!(next.items[0].id, b.id);
    assert!(next.next_after_id.is_none());
    assert_eq!(
        scheduler
            .query_with_context(
                ScheduleQuery {
                    selection: ScheduleSelection::Ended,
                    ..Default::default()
                },
                context.clone()
            )
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    let replacement = scheduler
        .start_with_context(spec("a"), context.clone())
        .await
        .unwrap();
    assert!(matches!(
        crate::CronOperations::end(
            &scheduler,
            context.clone(),
            crate::EndSchedule {
                name: a.spec.name,
                generation: a.generation,
                reason: "stale".into()
            }
        )
        .await,
        Err(CronError::Fenced { .. })
    ));
    assert_eq!(
        scheduler.store().get(a.id).unwrap().unwrap().generation,
        replacement.generation
    );
    for limit in [0, 1001] {
        assert!(
            scheduler
                .query_with_context(
                    ScheduleQuery {
                        limit,
                        ..Default::default()
                    },
                    context.clone()
                )
                .await
                .is_err()
        );
    }
    assert!(
        scheduler
            .query_with_context(
                ScheduleQuery {
                    after_id: Some(ScheduleId::new(0)),
                    ..Default::default()
                },
                context
            )
            .await
            .is_err()
    );
    control.cancel_now();
    worker.join_owned().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_store_path_observes_shortening_while_waiting_on_real_connection_mutex() {
    if supervised("every_store_path_observes_shortening_while_waiting_on_real_connection_mutex") {
        return;
    }
    for operation in 0..12 {
        let scheduler = make_scheduler(2);
        let row = scheduler.start(spec("existing")).unwrap();
        let store = Arc::clone(scheduler.store());
        let (release, holder) = hold(Arc::clone(&store));
        let _holder = HeldConnection(Some(release.clone()), Some(holder));
        let controller = Arc::new(crate::operation::Controller::new());
        let context = StoreOperationContext::root(Arc::clone(&controller));
        let (entered, wait_entered) = mpsc::channel();
        let physical = spawn_physical(move || {
            scope::set_observer(move |stage| {
                if stage == scope::TestStage::LockWait {
                    let _ = entered.send(());
                }
            });
            store.with_operation_context(&context, |store| {
                let now = Timestamp::from_datetime(chrono::Utc::now());
                let flags = [(row.spec.name.clone(), false)];
                match operation {
                    0 => store.get(row.id).map(|_| ()),
                    1 => store.list_active().map(|_| ()),
                    2 => store.query(&ScheduleQuery::default()).map(|_| ()),
                    3 => store
                        .record_run(row.id, row.generation, now, &RunOutcome::Ok)
                        .map(|_| ()),
                    4 => store.set_next(row.id, row.generation, now).map(|_| ()),
                    5 => store.stop(row.id, row.generation, now, "stop").map(|_| ()),
                    6 => store.set_enabled(&row.spec.name, false).map(|_| ()),
                    7 => store
                        .disable(row.id, row.generation, now, "disable")
                        .map(|_| ()),
                    8 => store.set_enabled_many(&flags).map(|_| ()),
                    9 => store
                        .replace_and_set_enabled(
                            &NewSchedule {
                                spec: spec("replacement"),
                                jitter: Duration::ZERO,
                                next_run_at: now,
                            },
                            true,
                            now,
                            &flags,
                        )
                        .map(|_| ()),
                    10 => store
                        .create(
                            &NewSchedule {
                                spec: spec("new"),
                                jitter: Duration::ZERO,
                                next_run_at: now,
                            },
                            now,
                        )
                        .map(|_| ()),
                    _ => store
                        .create(
                            &NewSchedule {
                                spec: spec("existing"),
                                jitter: Duration::ZERO,
                                next_run_at: now,
                            },
                            now,
                        )
                        .map(|_| ()),
                }
            })
        });
        let physical = PhysicalThread::new(physical, release.clone());
        wait_entered
            .recv_timeout(TEST_HANG_BACKSTOP)
            .expect("HANG waiting for store stage");
        let now = Instant::now();
        controller
            .stop(ShutdownBudget::new(now, now).unwrap())
            .unwrap();
        // The cancellation result is available while the physical mutex is still held.
        let error = physical.join().unwrap().unwrap_err();
        assert!(
            matches!(error, CronError::Store(ref error) if error.kind() == StoreErrorKind::DeadlineExceeded),
            "path {operation}: {error}"
        );
        let _ = release.send(());
        assert_eq!(
            scheduler.store().get(row.id).unwrap().unwrap().last_outcome,
            None
        );
        assert_eq!(scheduler.store().list_active().unwrap().len(), 1);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sqlite_busy_progress_and_row_decode_observe_live_cutoff_and_restore_scope() {
    if supervised("sqlite_busy_progress_and_row_decode_observe_live_cutoff_and_restore_scope") {
        return;
    }
    for stage in [
        scope::TestStage::Busy,
        scope::TestStage::Progress,
        scope::TestStage::Decode,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cron.db");
        let store = Arc::new(SqliteScheduleStore::open(&path, ScheduleLimits::default()).unwrap());
        let now = Timestamp::from_datetime(chrono::Utc::now());
        store
            .create(
                &NewSchedule {
                    spec: spec("existing"),
                    jitter: Duration::ZERO,
                    next_run_at: now,
                },
                now,
            )
            .unwrap();
        let peer = Connection::open(&path).unwrap();
        if stage == scope::TestStage::Busy {
            peer.execute_batch("BEGIN IMMEDIATE").unwrap();
        }
        let controller = Arc::new(crate::operation::Controller::new());
        let context = StoreOperationContext::root(Arc::clone(&controller));
        let (entered, wait_entered) = mpsc::channel();
        let (release, wait_release) = mpsc::channel();
        let physical = {
            let store = Arc::clone(&store);
            spawn_physical(move || {
                let once = std::cell::Cell::new(false);
                scope::set_observer(move |observed| {
                    if observed == stage && !once.replace(true) {
                        entered.send(()).unwrap();
                        let _ = wait_release.recv();
                    }
                });
                store.with_operation_context(&context, |store| {
                match stage {
                    scope::TestStage::Busy => store.set_enabled(&ScheduleName::new("existing").unwrap(), false).map(|_| ()),
                    scope::TestStage::Progress => {
                        let connection = store.lock()?;
                        connection.query_row("WITH RECURSIVE numbers(n) AS (VALUES(0) UNION ALL SELECT n+1 FROM numbers WHERE n<100000000) SELECT sum(n) FROM numbers", [], |row| row.get::<_, i64>(0)).map(|_| ()).map_err(|error| store_error("progress_query", error))
                    }
                    _ => store.list_active().map(|_| ()),
                }
            })
            })
        };
        let physical = PhysicalThread::new(physical, release.clone());
        wait_entered
            .recv_timeout(TEST_HANG_BACKSTOP)
            .expect("HANG waiting for store stage");
        let now = Instant::now();
        controller
            .stop(ShutdownBudget::new(now, now).unwrap())
            .unwrap();
        let _ = release.send(());
        let error = physical.join().unwrap().unwrap_err();
        if stage == scope::TestStage::Busy {
            let CronError::Store(error) = error else {
                panic!("typed busy cancellation");
            };
            assert_eq!(error.kind(), StoreErrorKind::Indeterminate);
            assert_eq!(
                error.transaction_outcome().unwrap().persistence,
                PersistenceOutcome::Indeterminate
            );
            peer.execute_batch("ROLLBACK").unwrap();
            assert!(
                store.list_active().is_err(),
                "unknown mutation evidence quarantines this connection"
            );
            let independent = SqliteScheduleStore::open(&path, ScheduleLimits::default()).unwrap();
            assert!(independent.list_active().unwrap()[0].enabled);
        } else {
            assert!(
                matches!(error, CronError::Store(ref error) if error.kind() == StoreErrorKind::DeadlineExceeded)
            );
            assert!(
                store
                    .set_enabled(&ScheduleName::new("existing").unwrap(), true)
                    .unwrap()
            );
            assert_eq!(store.list_active().unwrap().len(), 1);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn generation_fenced_terminal_cleanup_has_independent_admission_while_command_intake_is_full()
{
    if supervised(
        "generation_fenced_terminal_cleanup_has_independent_admission_while_command_intake_is_full",
    ) {
        return;
    }
    struct GateJob {
        entered: tokio::sync::Notify,
        release: tokio::sync::Notify,
    }
    #[async_trait::async_trait]
    impl crate::Job for GateJob {
        async fn run(&self, _: &serde_json::Value, _: Instant) -> RunOutcome {
            self.entered.notify_one();
            self.release.notified().await;
            RunOutcome::Ok
        }
        async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
            crate::StopDecision::Continue
        }
    }
    let clock = Arc::new(crate::ManualClock::new(
        "2026-10-19T00:00:00Z".parse().unwrap(),
    ));
    let scheduler = Arc::new(
        Scheduler::new(
            Arc::new(SqliteScheduleStore::open_in_memory(ScheduleLimits::default()).unwrap()),
            Arc::clone(&clock),
            Arc::new(crate::SeqJitter::default()),
        )
        .with_command_capacity(1)
        .unwrap(),
    );
    let row = scheduler.start(spec("cleanup")).unwrap();
    let job = Arc::new(GateJob {
        entered: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
    });
    let worker = scheduler.spawn_worker_cooperative(job.clone()).unwrap();
    let control = worker.stop_control();
    let context = control.operation_context();
    clock.wait_parks_above(0).await;
    clock.advance_settled(chrono::Duration::seconds(60)).await;
    tokio::time::timeout(TEST_HANG_BACKSTOP, job.entered.notified())
        .await
        .expect("HANG waiting for job entry");
    let (release, holder) = hold(Arc::clone(scheduler.store()));
    let _holder = HeldConnection(Some(release.clone()), Some(holder));
    let command = {
        let scheduler = Arc::clone(&scheduler);
        let context = context.clone();
        tokio::spawn(async move {
            scheduler
                .query_with_context(ScheduleQuery::default(), context)
                .await
        })
    };
    commands(&context, 1).await;
    let now = Instant::now();
    control
        .request_stop(
            ShutdownBudget::new(
                now + Duration::from_secs(60),
                now + Duration::from_secs(120),
            )
            .unwrap(),
        )
        .unwrap();
    job.release.notify_one();
    wait_counts(&context, "cleanup admission", |counts| counts.0 >= 2).await;
    assert_eq!(
        context.state.counts().1,
        1,
        "cleanup neither consumes nor bypasses public command capacity"
    );
    let _ = release.send(());
    command.await.unwrap().unwrap();
    let report = worker.join_owned().await.unwrap();
    assert!(!report.grace_exceeded);
    assert!(!report.cleanup_exceeded);
    assert_eq!(report.cleanup.persistence, PersistenceOutcome::Committed);
    let actual = scheduler.store().get(row.id).unwrap().unwrap();
    assert_eq!(actual.generation, row.generation);
    assert_eq!(actual.last_outcome, Some(RunOutcome::Ok));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn uncertain_worker_end_is_reported_once_without_automatic_mutation_replay() {
    if supervised("uncertain_worker_end_is_reported_once_without_automatic_mutation_replay") {
        return;
    }
    struct DeleteJob(Arc<SqliteScheduleStore>);
    #[async_trait::async_trait]
    impl crate::Job for DeleteJob {
        async fn run(&self, _: &serde_json::Value, _: Instant) -> RunOutcome {
            panic!("delete stop check must prevent tick")
        }
        async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
            self.0
                .lose_write_result
                .store(true, std::sync::atomic::Ordering::Release);
            crate::StopDecision::Delete("terminal".into())
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("end-loss.db");
    let store = Arc::new(SqliteScheduleStore::open(&path, ScheduleLimits::default()).unwrap());
    let clock = Arc::new(crate::ManualClock::new(
        "2026-10-19T00:00:00Z".parse().unwrap(),
    ));
    let scheduler = Scheduler::new(
        Arc::clone(&store),
        Arc::clone(&clock),
        Arc::new(crate::SeqJitter::default()),
    );
    let row = scheduler.start(spec("uncertain-end")).unwrap();
    let worker = scheduler
        .spawn_worker_cooperative(Arc::new(DeleteJob(Arc::clone(&store))))
        .unwrap();
    let control = worker.stop_control();
    clock.wait_parks_above(0).await;
    clock.advance_settled(chrono::Duration::seconds(60)).await;
    tokio::time::timeout(
        TEST_HANG_BACKSTOP,
        control.operation_context().state.end_processed.notified(),
    )
    .await
    .expect("HANG waiting for uncertain-end bookkeeping");
    assert!(store.quarantined.load(std::sync::atomic::Ordering::Acquire));
    clock.advance_settled(chrono::Duration::seconds(60)).await;
    assert_eq!(
        store
            .stop_attempts
            .load(std::sync::atomic::Ordering::Acquire),
        1,
        "uncertain end must not be replayed by retry bookkeeping"
    );
    control.cancel_now();
    worker.join_owned().await.unwrap();
    let independent = SqliteScheduleStore::open(&path, ScheduleLimits::default()).unwrap();
    let actual = independent.get(row.id).unwrap().unwrap();
    assert_eq!(actual.generation, row.generation);
    assert!(!actual.is_active());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delayed_join_poll_reports_physical_completion_before_shortened_cutoffs() {
    if supervised("delayed_join_poll_reports_physical_completion_before_shortened_cutoffs") {
        return;
    }
    let scheduler = make_scheduler(1);
    let mut worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
    let control = worker.stop_control();
    let now = Instant::now();
    control
        .request_stop(
            ShutdownBudget::new(
                now + Duration::from_secs(60),
                now + Duration::from_secs(120),
            )
            .unwrap(),
        )
        .unwrap();
    tokio::time::timeout(TEST_HANG_BACKSTOP, worker.wait_for_physical_completion())
        .await
        .expect("HANG waiting for physical worker completion");
    // Physically complete before the second, already-current cutoff; no arbitrary sleep is needed.
    let cutoff = Instant::now();
    control
        .request_stop(ShutdownBudget::new(cutoff, cutoff).unwrap())
        .unwrap();
    let report = worker.join_owned().await.unwrap();
    assert!(!report.grace_exceeded);
    assert!(!report.cleanup_exceeded);
    assert_eq!(
        report.cleanup.persistence,
        PersistenceOutcome::NoMutationAttempted
    );
    assert!(!report.cleanup.completed_after_cutoff);
}

#[path = "sqlite_cooperative_lifecycle_tests.rs"]
mod lifecycle;

#[path = "sqlite_cooperative_transaction_tests.rs"]
mod transactions;
