//! Persistence and recovery helpers for externally driven due runs.

use crate::constants as events;
#[cfg(feature = "monty")]
use crate::constants::CODE_DUE_JOIN_FAILED;
#[cfg(feature = "monty")]
use crate::constants::CODE_MONTY_TICK;
use crate::constants::CODE_RUN_TASK;
#[cfg(feature = "monty")]
use crate::constants::DUE_JOIN_RECOVERY;
#[cfg(feature = "monty")]
use crate::constants::MONTY_TICK_RECOVERY;
use crate::constants::RUN_TASK_RECOVERY;

use std::sync::Arc;

use chrono::{DateTime, Utc};

use super::*;
use crate::CronError;
#[cfg(feature = "monty")]
use crate::HookEvent;
use crate::HookTarget;
use crate::coord::NameInFlightGuard;
#[cfg(feature = "monty")]
use crate::coord::RunCoord;
use crate::storage::Change;
use crate::worker::{
    RunCorrelation, event_record, failed_outcome, join_failure_detail, launched_fields, resolve,
    run_correlation, run_target_with_environment,
};

async fn due_change<C: Clock, J: JitterSource>(
    core: &Core<C, J>,
    id: crate::ScheduleId,
    generation: crate::Generation,
    change: Change,
) -> Result<bool, CronError> {
    let cooperative = true;
    crate::async_store::scoped_call(
        Arc::clone(&core.store),
        Arc::clone(&core.controller),
        cooperative,
        false,
        move |store, context| async move {
            crate::async_store::change(&store, id, generation, change, context).await
        },
    )
    .await
}

async fn due_list<C: Clock, J: JitterSource>(
    core: &Core<C, J>,
) -> Result<Vec<Schedule>, CronError> {
    let cooperative = true;
    crate::async_store::scoped_call(
        Arc::clone(&core.store),
        Arc::clone(&core.controller),
        cooperative,
        false,
        |store, context| async move {
            crate::async_store::execute(store, crate::async_store::Request::List, context).await
        },
    )
    .await
}

pub(super) async fn record_due<C, J>(
    core: Arc<Core<C, J>>,
    logger: sc_command::observability::SharedCanonicalLog,
    row: &Schedule,
    report: Report,
    next: Option<DateTime<Utc>>,
    correlation: RunCorrelation,
) -> DueRun
where
    C: Clock + 'static,
    J: JitterSource + 'static,
{
    let (id, generation) = (row.id, row.generation);
    let at = Timestamp::from_datetime(core.clock.now());
    let outcome = match &report {
        Report::Ran(outcome) => outcome.clone(),
        Report::Disable(reason) | Report::Delete(reason) => RunOutcome::Refused(reason.clone()),
    };
    let recorded = outcome.clone();
    let operation = match &report {
        Report::Disable(_) => "disable",
        Report::Delete(_) => "stop",
        Report::Ran(_) => "record_run",
    };
    let result = persist_report(core, id, generation, at, row.next_run_at, report, next).await;
    for event in recording_events(
        logger.service_name().clone(),
        row,
        &recorded,
        result,
        operation,
    ) {
        crate::events::emit(&logger, Some(event), correlation.as_ref());
    }
    DueRun {
        name: row.spec.name.clone(),
        outcome: recorded,
    }
}

async fn persist_report<C: Clock, J: JitterSource>(
    core: Arc<Core<C, J>>,
    id: crate::ScheduleId,
    generation: crate::Generation,
    at: Timestamp,
    occurrence: Option<Timestamp>,
    report: Report,
    next: Option<DateTime<Utc>>,
) -> Result<Finish, CronError> {
    let write = |wrote| {
        if wrote {
            Finish::Recorded
        } else {
            Finish::Fenced
        }
    };
    match report {
        Report::Disable(reason) => due_change(
            &core,
            id,
            generation,
            Change::Disable(at, occurrence, reason),
        )
        .await
        .map(write),
        Report::Delete(reason) => {
            core.signal_reload();
            due_change(&core, id, generation, Change::Stop(at, reason))
                .await
                .map(write)
        }
        Report::Ran(outcome) => {
            let occurrence = occurrence.ok_or_else(|| {
                crate::StoreError::new(crate::StoreErrorKind::Other, "missing_run_occurrence")
            })?;
            if !due_change(
                &core,
                id,
                generation,
                Change::Record(at, occurrence, outcome),
            )
            .await?
            {
                return Ok(Finish::Fenced);
            }
            let change = match next {
                Some(next) => Change::Next(Timestamp::from_datetime(next)),
                None => Change::Stop(at, EXHAUSTED.into()),
            };
            Ok(follow_up_finish(
                due_change(&core, id, generation, change).await,
            ))
        }
    }
}

/// Pure event construction preserves terminal-before-follow-up ordering.
fn recording_events(
    service: sc_observability_types::ServiceName,
    row: &Schedule,
    recorded: &RunOutcome,
    result: Result<Finish, CronError>,
    operation: &str,
) -> Vec<sc_observability_types::LogEvent> {
    let (result, follow_up) = match result {
        Ok(Finish::Recorded) => (Ok(true), None),
        Ok(Finish::Fenced) => (Ok(false), None),
        Ok(Finish::Partial) => (
            Ok(true),
            Some((
                events::DUE_PARTIAL_WRITE,
                serde_json::json!({"outcome": recorded.to_string()}),
            )),
        ),
        Ok(Finish::FollowUp(error)) => (
            Ok(true),
            Some((
                events::DUE_FOLLOW_UP_FAILED,
                serde_json::json!({"outcome": recorded.to_string(), "error": error.to_string()}),
            )),
        ),
        Err(error) => (Err(error), None),
    };
    let mut events: Vec<_> = crate::worker::recording_event(
        service.clone(),
        row,
        recorded,
        result,
        [
            events::DUE_FINISHED,
            events::DUE_FENCED,
            events::DUE_RECORD_FAILED,
        ],
        operation,
    )
    .into_iter()
    .collect();
    if let Some((kind, fields)) = follow_up
        && let Some(event) = event_record(service, kind, Some(row), fields)
    {
        events.push(event);
    }
    events
}

/// The stored next run is an occurrence already recorded, and the expression
/// has nothing after that record.
pub(crate) fn consumed_last_occurrence(row: &Schedule) -> bool {
    match (row.next_run_at, row.last_occurrence_at) {
        (Some(next), Some(last)) if next == last => row
            .spec
            .expr
            .next_run(row.jitter, last.as_datetime())
            .is_none(),
        _ => false,
    }
}

/// A stop-check disable records [`RunOutcome::Refused`]. Re-enabling that row
/// must not run the occurrence again and must not end it.
pub(crate) fn last_outcome_refused(row: &Schedule) -> bool {
    matches!(row.last_outcome, Some(RunOutcome::Refused(_)))
}

/// Ends a final run whose record committed and whose `stop` did not.
pub(super) async fn end_recorded_final<S, C, J>(scheduler: &Scheduler<S, C, J>, row: &Schedule)
where
    C: Clock + 'static,
    J: JitterSource + 'static,
{
    let (id, generation) = (row.id, row.generation);
    let at = Timestamp::from_datetime(scheduler.core.clock.now());
    let core = Arc::clone(&scheduler.core);
    match due_change(&core, id, generation, Change::Stop(at, EXHAUSTED.into())).await {
        Ok(true) => {
            crate::worker::log(
                &scheduler.coord.logger,
                events::DUE_STOPPED,
                Some(row),
                serde_json::json!({}),
                None,
            );
        }
        Ok(false) => {
            crate::worker::log(
                &scheduler.coord.logger,
                events::DUE_FENCED,
                Some(row),
                serde_json::json!({"operation": "stop"}),
                None,
            );
        }
        Err(error) => {
            crate::worker::log(
                &scheduler.coord.logger,
                events::DUE_STOP_FAILED,
                Some(row),
                serde_json::json!({"error": error.to_string()}),
                None,
            );
        }
    }
}

/// How recording a due run left the row.
enum Finish {
    Recorded,
    Fenced,
    /// The outcome was written; a later `set_next` or `stop` was refused.
    Partial,
    /// The outcome was written; a later `set_next` or `stop` failed.
    FollowUp(CronError),
}

/// Classifies a follow-up `set_next` or `stop` after `record_run` committed.
fn follow_up_finish(result: Result<bool, CronError>) -> Finish {
    match result {
        Ok(true) => Finish::Recorded,
        Ok(false) => Finish::Partial,
        Err(error) => Finish::FollowUp(error),
    }
}

type Launched = (Schedule, Option<DateTime<Utc>>, DueTask, RunCorrelation);

pub(super) async fn drive<S, C, J>(
    scheduler: &Scheduler<S, C, J>,
    job: Arc<dyn Job>,
) -> Result<Vec<DueRun>, CronError>
where
    C: Clock + 'static,
    J: JitterSource + 'static,
{
    let core = Arc::clone(&scheduler.core);
    let rows = due_list(&core).await?;
    let now = scheduler.core.clock.now();
    let mut runs = Vec::new();
    for row in rows {
        match launch_row(scheduler, &job, row, now).await {
            Ok(Some(launched)) => runs.push(launched),
            Ok(None) => {}
            Err(error) => {
                collect_runs(scheduler, runs).await;
                return Err(error);
            }
        }
    }
    Ok(collect_runs(scheduler, runs).await)
}

async fn launch_row<S, C, J>(
    scheduler: &Scheduler<S, C, J>,
    job: &Arc<dyn Job>,
    row: Schedule,
    now: DateTime<Utc>,
) -> Result<Option<Launched>, CronError>
where
    C: Clock + 'static,
    J: JitterSource + 'static,
{
    if !row.enabled || row.next_run_at.is_none_or(|at| at.as_datetime() > now) {
        return Ok(None);
    }
    if consumed_last_occurrence(&row) {
        if !last_outcome_refused(&row) {
            end_recorded_final(scheduler, &row).await;
        }
        return Ok(None);
    }
    let source = match &row.spec.hook {
        HookTarget::Monty { source } => Some(source.clone()),
        _ => None,
    };
    let monty = source.is_some();
    let name_guard = if monty {
        let Some(guard) = NameInFlightGuard::try_insert(&scheduler.coord.names, &row.spec.name)
        else {
            return Ok(None);
        };
        Some(guard)
    } else {
        None
    };
    let correlation = run_correlation(&row, row.next_run_at.map(|at| at.as_datetime()));
    let next = row.spec.expr.next_run(row.jitter, now);
    if !advance_for_launch(scheduler, &row, next).await? {
        return Ok(None);
    }
    let monotonic = scheduler.core.clock.monotonic_now();
    let Some(deadline) = row.deadline(monotonic) else {
        drop(name_guard);
        return Ok(Some(overflowed_due(row, next, correlation)));
    };
    let clock = Arc::clone(&scheduler.core.clock);
    crate::worker::log(
        &scheduler.coord.logger,
        events::DUE_LAUNCHED,
        Some(&row),
        launched_fields(deadline, scheduler.core.clock.monotonic_now()),
        correlation.as_ref(),
    );
    #[cfg(feature = "monty")]
    if let Some(source) = source {
        return Ok(Some(spawn_monty_due(
            scheduler,
            (row, source),
            next,
            deadline,
            clock,
            name_guard,
            correlation,
        )));
    }
    drop(name_guard);
    Ok(Some(spawn_abortable_due(
        job,
        row,
        next,
        deadline,
        clock,
        Arc::clone(&scheduler.coord.logger),
        (Arc::clone(&scheduler.environment), correlation),
    )))
}

async fn advance_for_launch<S, C: Clock + 'static, J: JitterSource + 'static>(
    scheduler: &Scheduler<S, C, J>,
    row: &Schedule,
    next: Option<DateTime<Utc>>,
) -> Result<bool, CronError> {
    let (allowed, written) = store_next_before_launch(scheduler, row, next).await;
    if !scheduler.core.controller.admit_launch() {
        if written && let (Some(expected), Some(previous)) = (next, row.next_run_at) {
            restore_refused_next(
                &scheduler.core,
                row,
                Timestamp::from_datetime(expected),
                previous,
            )
            .await?;
        }
        return Ok(false);
    }
    Ok(allowed)
}

async fn restore_refused_next<C: Clock, J: JitterSource>(
    core: &Core<C, J>,
    row: &Schedule,
    expected: Timestamp,
    previous: Timestamp,
) -> Result<(), CronError> {
    let store = core.restore_store.clone().ok_or_else(|| {
        crate::StoreError::new(
            crate::StoreErrorKind::Indeterminate,
            "conditional_restore_unsupported",
        )
    })?;
    let (id, generation) = (row.id, row.generation);
    crate::async_store::scoped_call(
        Arc::clone(&core.store),
        Arc::clone(&core.controller),
        true,
        true,
        move |_, context| async move {
            store
                .change(
                    id,
                    generation,
                    Change::RestoreNext(expected, previous),
                    context,
                )
                .await
        },
    )
    .await
    .map(|_| ())
    .map_err(|error| {
        crate::StoreError::new(
            crate::StoreErrorKind::Indeterminate,
            "conditional_restore_failed",
        )
        .with_source(error)
        .into()
    })
}

fn overflowed_due(
    row: Schedule,
    next: Option<DateTime<Utc>>,
    correlation: RunCorrelation,
) -> Launched {
    let handle = tokio::spawn(async { Report::Ran(crate::worker::deadline_overflow()) });
    (row, next, DueTask::Abortable(handle), correlation)
}

async fn store_next_before_launch<S, C, J>(
    scheduler: &Scheduler<S, C, J>,
    row: &Schedule,
    next: Option<DateTime<Utc>>,
) -> (bool, bool)
where
    C: Clock + 'static,
    J: JitterSource + 'static,
{
    let Some(next_at) = next else {
        return (true, false);
    };
    let core = Arc::clone(&scheduler.core);
    let (id, generation) = (row.id, row.generation);
    let stamp = Timestamp::from_datetime(next_at);
    match due_change(&core, id, generation, Change::Next(stamp)).await {
        Ok(true) => (true, true),
        Ok(false) => {
            crate::worker::log(
                &scheduler.coord.logger,
                events::DUE_FENCED,
                Some(row),
                serde_json::json!({"operation": "set_next"}),
                None,
            );
            (false, false)
        }
        Err(error) => {
            crate::worker::log(
                &scheduler.coord.logger,
                events::DUE_NEXT_FAILED,
                Some(row),
                serde_json::json!({"error": error.to_string()}),
                None,
            );
            let allowed = !crate::async_store::persistence_requires_reconciliation(true, &error);
            let written = matches!(&error, CronError::Store(error) if error.transaction_outcome().is_some_and(|outcome| outcome.persistence == crate::PersistenceOutcome::Committed));
            (allowed, written)
        }
    }
}

fn spawn_abortable_due<C: Clock + 'static>(
    job: &Arc<dyn Job>,
    row: Schedule,
    next: Option<DateTime<Utc>>,
    deadline: std::time::Instant,
    clock: Arc<C>,
    logger: sc_command::observability::SharedCanonicalLog,
    execution: (Arc<crate::HookEnvironmentHost>, RunCorrelation),
) -> Launched {
    let (environment, correlation) = execution;
    let target = resolve(job, &row, &logger, correlation.clone());
    let schedule = row.clone();
    let handle = tokio::spawn(async move {
        let target = match target {
            Ok(target) => target,
            Err(outcome) => return Report::Ran(outcome),
        };
        let run = run_target_with_environment(
            target,
            Arc::clone(&clock),
            &schedule,
            deadline,
            &environment,
        );
        tokio::select! {
            report = run => report,
            () = clock.sleep_until_monotonic(deadline) => Report::Ran(RunOutcome::TimedOut),
        }
    });
    (row, next, DueTask::Abortable(handle), correlation)
}

#[cfg(feature = "monty")]
fn spawn_monty_due<S, C, J>(
    scheduler: &Scheduler<S, C, J>,
    row: (Schedule, String),
    next: Option<DateTime<Utc>>,
    deadline: std::time::Instant,
    clock: Arc<C>,
    name_guard: Option<NameInFlightGuard>,
    correlation: RunCorrelation,
) -> Launched
where
    C: Clock + 'static,
    J: JitterSource + 'static,
{
    let (row, source) = row;
    let coord = Arc::clone(&scheduler.coord);
    let core = Arc::clone(&scheduler.core);
    let hosts = Arc::clone(&scheduler.hosts);
    let environment_host = Arc::clone(&scheduler.environment);
    let schedule = row.clone();
    let feed_guard = crate::coord::MontyFeedGuard::enter(&scheduler.coord);
    let logger = Arc::clone(&coord.logger);
    let run_correlation = correlation.clone();
    let handle = tokio::spawn(async move {
        let _name = name_guard;
        let (report, feed_guard) = run_monty_due(
            coord,
            clock,
            (schedule.clone(), source),
            deadline,
            feed_guard,
            hosts,
            (environment_host, run_correlation.clone()),
        )
        .await;
        let recorded = record_due(core, logger, &schedule, report, next, run_correlation).await;
        drop(feed_guard);
        recorded
    });
    (row, next, DueTask::Monty(handle), correlation)
}

async fn collect_runs<S, C, J>(scheduler: &Scheduler<S, C, J>, runs: Vec<Launched>) -> Vec<DueRun>
where
    C: Clock + 'static,
    J: JitterSource + 'static,
{
    let mut done = Vec::with_capacity(runs.len());
    for (row, next, mut task, correlation) in runs {
        let report = match &mut task {
            DueTask::Abortable(handle) => handle.await.unwrap_or_else(|error| {
                let detail = join_failure_detail(
                    &row,
                    || error.to_string(),
                    "hook or environment provider task panicked or was cancelled",
                );
                crate::worker::log(
                    &scheduler.coord.logger,
                    events::DUE_TASK_FAILED,
                    Some(&row),
                    serde_json::json!({"error": detail}),
                    correlation.as_ref(),
                );
                Report::Ran(failed_outcome(
                    CODE_RUN_TASK,
                    format!("job panicked or was cancelled: {detail}"),
                    RUN_TASK_RECOVERY,
                ))
            }),
            #[cfg(feature = "monty")]
            DueTask::Monty(handle) => match handle.await {
                Ok(recorded) => {
                    done.push(recorded);
                    continue;
                }
                Err(error) => {
                    let detail = if error.is_cancelled() {
                        "monty due task was cancelled"
                    } else {
                        "monty due task panicked"
                    };
                    crate::worker::log(
                        &scheduler.coord.logger,
                        events::DUE_JOIN_FAILED,
                        Some(&row),
                        serde_json::json!({"error": detail}),
                        correlation.as_ref(),
                    );
                    let outcome = failed_outcome(CODE_DUE_JOIN_FAILED, detail, DUE_JOIN_RECOVERY);
                    Report::Ran(outcome)
                }
            },
        };
        done.push(
            record_due(
                Arc::clone(&scheduler.core),
                Arc::clone(&scheduler.coord.logger),
                &row,
                report,
                next,
                correlation.clone(),
            )
            .await,
        );
    }
    done
}

/// One run [`Scheduler::run_due`] started.
///
/// Rust and Python abort when the future is dropped. A Monty feed is forgotten
/// so the interpreter runs to its next checkpoint and the spawned task records
/// the outcome.
enum DueTask {
    Abortable(tokio::task::JoinHandle<Report>),
    #[cfg(feature = "monty")]
    Monty(tokio::task::JoinHandle<DueRun>),
}

impl Drop for DueTask {
    fn drop(&mut self) {
        match self {
            Self::Abortable(handle) => {
                handle.abort();
            }
            #[cfg(feature = "monty")]
            Self::Monty(_) => {}
        }
    }
}

#[cfg(feature = "monty")]
async fn run_monty_due<C: Clock + 'static>(
    coord: Arc<RunCoord>,
    clock: Arc<C>,
    schedule: (Schedule, String),
    deadline: std::time::Instant,
    stop_guard: crate::coord::MontyFeedGuard,
    hosts: Arc<crate::MontyHostRegistry>,
    execution: (Arc<crate::HookEnvironmentHost>, RunCorrelation),
) -> (Report, crate::coord::MontyFeedGuard) {
    let (environment_host, correlation) = execution;
    use crate::monty_run::FeedResult;
    let (schedule, source) = schedule;
    let environment = match environment_host
        .snapshot(clock.as_ref(), &schedule, deadline)
        .await
    {
        Ok(environment) => environment,
        Err(outcome) => return (Report::Ran(outcome), stop_guard),
    };
    let execution = crate::monty_run::FeedEnv {
        hosts,
        environment,
        logger: Arc::clone(&coord.logger),
        correlation,
    };
    let stop = crate::monty_run::drive_feed(
        Arc::clone(&clock),
        crate::monty_run::FeedLaunch::for_schedule(
            &schedule,
            HookEvent::Stop,
            coord.take_repl(&schedule.spec.name),
            source.clone(),
            deadline,
            execution.clone(),
        ),
    )
    .await;
    if matches!(&stop.result, FeedResult::Continue) {
        return run_monty_tick_after_stop(
            coord, clock, schedule, deadline, stop, source, execution,
        )
        .await;
    }
    (tick_report(&coord, &schedule, stop, None), stop_guard)
}

#[cfg(feature = "monty")]
async fn run_monty_tick_after_stop<C: Clock + 'static>(
    coord: Arc<RunCoord>,
    clock: Arc<C>,
    schedule: Schedule,
    deadline: std::time::Instant,
    stop: crate::monty_run::FeedDone,
    source: String,
    execution: crate::monty_run::FeedEnv,
) -> (Report, crate::coord::MontyFeedGuard) {
    use crate::HookEvent;
    let tick_guard = crate::coord::MontyFeedGuard::enter(&coord);
    let correlation = execution.correlation.clone();
    let tick = crate::monty_run::drive_feed(
        clock,
        crate::monty_run::FeedLaunch::for_schedule(
            &schedule,
            HookEvent::Tick,
            stop.session,
            source,
            deadline,
            execution,
        ),
    )
    .await;
    let report = tick_report(&coord, &schedule, tick, correlation);
    (report, tick_guard)
}

#[cfg(feature = "monty")]
fn tick_report(
    coord: &RunCoord,
    schedule: &Schedule,
    tick: crate::monty_run::FeedDone,
    correlation: RunCorrelation,
) -> Report {
    use crate::monty_run::FeedResult;
    match tick.result {
        FeedResult::Outcome(outcome) => {
            if matches!(outcome, RunOutcome::Ok)
                && let Some(session) = tick.session
            {
                coord.store_repl(schedule.spec.name.clone(), session);
            }
            Report::Ran(outcome)
        }
        FeedResult::Disable(reason) => Report::Disable(reason),
        FeedResult::Delete(reason) => Report::Delete(reason),
        FeedResult::Continue => {
            crate::worker::log(
                &coord.logger,
                events::MONTY_TICK_FAILED,
                Some(schedule),
                serde_json::json!({"error": "tick returned a stop action"}),
                correlation.as_ref(),
            );
            Report::Ran(failed_outcome(
                CODE_MONTY_TICK,
                "tick returned a stop action",
                MONTY_TICK_RECOVERY,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CODE_RUN_TASK, RUN_TASK_RECOVERY, failed_outcome};
    use crate::RunOutcome;

    #[test]
    fn a_joined_task_failure_names_a_code_and_recovery() {
        let detail @ RunOutcome::Failed { .. } = failed_outcome(
            CODE_RUN_TASK,
            "job panicked or was cancelled: boom",
            RUN_TASK_RECOVERY,
        ) else {
            panic!("expected Failed");
        };
        assert_eq!(
            detail
                .to_string()
                .strip_prefix("failed: ")
                .expect("failed detail"),
            format!("{CODE_RUN_TASK}: job panicked or was cancelled: boom; {RUN_TASK_RECOVERY}")
        );
    }

    #[cfg(feature = "monty")]
    #[test]
    fn monty_due_failures_name_a_code_and_recovery() {
        use super::{
            CODE_DUE_JOIN_FAILED, CODE_MONTY_TICK, DUE_JOIN_RECOVERY, MONTY_TICK_RECOVERY,
            failed_outcome,
        };

        let tick = failed_outcome(
            CODE_MONTY_TICK,
            "tick returned a stop action",
            MONTY_TICK_RECOVERY,
        );
        let detail @ RunOutcome::Failed { .. } = tick else {
            panic!("expected Failed");
        };
        assert_eq!(
            detail
                .to_string()
                .strip_prefix("failed: ")
                .expect("failed detail"),
            format!("{CODE_MONTY_TICK}: tick returned a stop action; {MONTY_TICK_RECOVERY}")
        );

        let joined = failed_outcome(
            CODE_DUE_JOIN_FAILED,
            "monty due task panicked or was cancelled: boom",
            DUE_JOIN_RECOVERY,
        );
        let detail @ RunOutcome::Failed { .. } = joined else {
            panic!("expected Failed");
        };
        assert!(
            detail
                .to_string()
                .strip_prefix("failed: ")
                .expect("failed detail")
                .starts_with(&format!("{CODE_DUE_JOIN_FAILED}: ")),
            "{detail}"
        );
        assert!(
            detail
                .to_string()
                .strip_prefix("failed: ")
                .expect("failed detail")
                .ends_with(DUE_JOIN_RECOVERY),
            "{detail}"
        );
    }
    #[tokio::test]
    async fn joined_due_tasks_emit_their_origin_before_terminal_recording() {
        use sc_command::observability::RecordingCanonicalLog;
        use sc_observability_types::ServiceName;
        use std::sync::Arc;
        let log = Arc::new(RecordingCanonicalLog::new(
            ServiceName::new("joined").unwrap(),
        ));
        let scheduler = crate::Scheduler::new_with_logger(
            Arc::new(crate::CronStorage::new(
                crate::test_adapter::TestAdapter::default(),
                crate::ScheduleLimits::default(),
            )),
            Arc::new(crate::SystemClock),
            Arc::new(crate::SystemJitter),
            log.clone(),
        );
        let row = scheduler
            .start_async(
                crate::ScheduleSpec::new(
                    "native",
                    "* * * * *",
                    std::time::Duration::from_secs(1),
                    serde_json::json!({}),
                )
                .unwrap(),
            )
            .await
            .unwrap();
        let task: tokio::task::JoinHandle<super::Report> = tokio::spawn(async {
            panic!("native join");
        });
        let runs = super::collect_runs(
            &scheduler,
            vec![(row.clone(), None, super::DueTask::Abortable(task), None)],
        )
        .await;
        assert_eq!(
            runs[0].outcome.failure_parts().unwrap().code,
            Some("RUN_TASK_FAILED")
        );
        let events = log.events();
        let origin = events
            .iter()
            .position(|e| e.action.as_str() == "due.task_failed")
            .unwrap();
        let terminal = events
            .iter()
            .position(|e| e.action.as_str() == "due.finished")
            .unwrap();
        assert!(origin < terminal);
        assert_eq!(
            events[terminal].diagnostic.as_ref().unwrap().code.as_str(),
            "JOB_FAILED"
        );
        #[cfg(feature = "monty")]
        {
            log.clear();
            async fn panic_due() -> super::DueRun {
                panic!("monty join")
            }
            let task = tokio::spawn(panic_due());
            let row = scheduler
                .start_async(
                    crate::ScheduleSpec::new(
                        "monty-joined",
                        "* * * * *",
                        std::time::Duration::from_secs(1),
                        serde_json::json!({}),
                    )
                    .unwrap(),
                )
                .await
                .unwrap();
            let runs = super::collect_runs(
                &scheduler,
                vec![(row.clone(), None, super::DueTask::Monty(task), None)],
            )
            .await;
            assert_eq!(
                runs[0].outcome.failure_parts().unwrap().code,
                Some("DUE_JOIN_FAILED")
            );
            assert_eq!(
                runs[0].outcome.failure_parts().unwrap().message,
                "monty due task panicked"
            );
            let events = log.events();
            assert_eq!(
                events
                    .iter()
                    .map(|event| event.action.as_str())
                    .collect::<Vec<_>>(),
                ["due.join_failed", "due.finished"]
            );
            assert_eq!(
                events[0].diagnostic.as_ref().unwrap().code.as_str(),
                "DUE_JOIN_FAILED"
            );
            assert_eq!(
                events[1].diagnostic.as_ref().unwrap().code.as_str(),
                "JOB_FAILED"
            );
            assert_eq!(
                scheduler
                    .store()
                    .get(row.id)
                    .await
                    .unwrap()
                    .unwrap()
                    .last_outcome,
                Some(runs[0].outcome.clone())
            );
            let cancelled = tokio::spawn(std::future::pending::<super::DueRun>());
            cancelled.abort();
            let cancelled = super::collect_runs(
                &scheduler,
                vec![(row, None, super::DueTask::Monty(cancelled), None)],
            )
            .await;
            assert_eq!(
                cancelled[0].outcome.failure_parts().unwrap().message,
                "monty due task was cancelled"
            );
        }
    }

    #[cfg(feature = "monty")]
    #[tokio::test]
    async fn invalid_monty_origins_use_fixed_typed_codes() {
        use sc_command::observability::RecordingCanonicalLog;
        use sc_observability_types::ServiceName;
        use std::sync::Arc;
        let log = Arc::new(RecordingCanonicalLog::new(
            ServiceName::new("monty-origin").unwrap(),
        ));
        let clock = Arc::new(crate::SystemClock);
        let scheduler = crate::Scheduler::new_with_logger(
            Arc::new(crate::CronStorage::new(
                crate::test_adapter::TestAdapter::default(),
                crate::ScheduleLimits::default(),
            )),
            clock.clone(),
            Arc::new(crate::SystemJitter),
            log.clone(),
        );
        let row = scheduler
            .start_async(
                crate::ScheduleSpec::new(
                    "wrong-target",
                    "* * * * *",
                    std::time::Duration::from_secs(1),
                    serde_json::json!({}),
                )
                .unwrap(),
            )
            .await
            .unwrap();
        let coord = Arc::clone(&scheduler.coord);
        let report = super::tick_report(
            &coord,
            &row,
            crate::monty_run::FeedDone {
                session: None,
                result: crate::monty_run::FeedResult::Continue,
            },
            None,
        );
        assert!(matches!(
            report,
            super::Report::Ran(RunOutcome::Failed { .. })
        ));
        let codes: Vec<_> = log
            .events()
            .iter()
            .filter_map(|e| e.diagnostic.as_ref().map(|d| d.code.as_str().to_owned()))
            .collect();
        assert_eq!(codes, ["MONTY_TICK"]);
    }
}

#[cfg(all(test, feature = "test-utils"))]
mod scoped_store_tests {
    use super::*;
    use crate::{
        AsyncStore, CronStorage, ManualClock, NewSchedule, ScheduleLimits, ScheduleSpec, SeqJitter,
    };
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn schedule() -> NewSchedule {
        let now: Timestamp = "2026-12-05T00:00:00Z".parse().unwrap();
        NewSchedule {
            spec: ScheduleSpec::new(
                "due",
                "* * * * *",
                std::time::Duration::from_secs(10),
                serde_json::json!({}),
            )
            .unwrap(),
            jitter: std::time::Duration::ZERO,
            next_run_at: now,
        }
    }
    fn fixture() -> (
        sc_storage::conformance::MemoryStorage,
        Arc<CronStorage>,
        Arc<ManualClock>,
    ) {
        let memory = sc_storage::conformance::MemoryStorage::new();
        let store = Arc::new(CronStorage::new(memory.clone(), ScheduleLimits::default()));
        let clock = Arc::new(ManualClock::new(schedule().next_run_at.as_datetime()));
        (memory, store, clock)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn due_store_call_is_owned_through_parked_commit_and_stop() {
        let (memory, store, clock) = fixture();
        let row = store
            .create(&schedule(), schedule().next_run_at)
            .await
            .unwrap();
        let scheduler = Scheduler::new(Arc::clone(&store), clock, Arc::new(SeqJitter::default()));
        let core = Arc::clone(&scheduler.core);
        let controller = Arc::clone(&core.controller);
        struct ReleaseGate(sc_storage::conformance::CommitGate);
        impl Drop for ReleaseGate {
            fn drop(&mut self) {
                self.0.release();
            }
        }
        let gate = ReleaseGate(memory.hold_commit());
        let next: Timestamp = "2026-12-05T00:01:00Z".parse().unwrap();
        let task = tokio::spawn(async move {
            due_change(&core, row.id, row.generation, Change::Next(next)).await
        });
        gate.0.wait_parked();
        assert!(
            controller.has_active_work(),
            "parked physical write remains registered"
        );
        controller.cancel();
        assert!(
            controller.has_active_work(),
            "shutdown must retain physical ownership"
        );
        gate.0.release();
        let error = tokio::time::timeout(ManualClock::HANG_GUARD, task)
            .await
            .unwrap()
            .unwrap()
            .unwrap_err();
        let CronError::Store(error) = error else {
            panic!("typed cancellation")
        };
        assert_eq!(
            error.transaction_outcome().unwrap().persistence,
            crate::PersistenceOutcome::Committed
        );
        tokio::time::timeout(ManualClock::HANG_GUARD, controller.join())
            .await
            .expect("controller join hung");
        assert!(!controller.has_active_work());
        assert_eq!(
            store.list_active().await.unwrap()[0].next_run_at,
            Some(next)
        );
    }

    struct IndeterminateNext {
        inner: Arc<CronStorage>,
    }
    impl crate::async_store::sealed::Sealed for IndeterminateNext {
        fn execute(
            self: Arc<Self>,
            request: crate::async_store::Request,
            context: Option<crate::StoreOperationContext>,
        ) -> crate::async_store::Reply {
            if matches!(request, crate::async_store::Request::Next(..)) {
                Box::pin(async {
                    Err(crate::StoreError::new(
                        crate::StoreErrorKind::Indeterminate,
                        "injected next result",
                    )
                    .into())
                })
            } else {
                Arc::clone(&self.inner).execute(request, context)
            }
        }
    }
    impl AsyncStore for IndeterminateNext {
        fn limits(&self) -> ScheduleLimits {
            self.inner.limits()
        }
    }
    struct CountJob(Arc<AtomicUsize>);
    #[async_trait::async_trait]
    impl crate::Job for CountJob {
        async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
            self.0.fetch_add(1, Ordering::SeqCst);
            crate::StopDecision::Continue
        }
        async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> crate::RunOutcome {
            self.0.fetch_add(1, Ordering::SeqCst);
            crate::RunOutcome::Ok
        }
    }

    struct HeldList {
        inner: Arc<CronStorage>,
        entered: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
        release: std::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    }
    impl crate::async_store::sealed::Sealed for HeldList {
        fn execute(
            self: Arc<Self>,
            request: crate::async_store::Request,
            context: Option<crate::StoreOperationContext>,
        ) -> crate::async_store::Reply {
            let list = matches!(request, crate::async_store::Request::List);
            Box::pin(async move {
                let result = Arc::clone(&self.inner).execute(request, context).await;
                if list {
                    let entered = self.entered.lock().unwrap().take().unwrap();
                    let release = self.release.lock().unwrap().take().unwrap();
                    entered.send(()).unwrap();
                    release.await.unwrap();
                }
                result
            })
        }
    }

    struct HeldNext {
        inner: sc_storage::conformance::MemoryStorage,
        fail: Arc<AtomicBool>,
        entered: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
        release: std::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    }
    impl sc_storage::Storage<crate::CronRow> for HeldNext {
        async fn read(
            &self,
            key: &[sc_storage::StorageValue],
        ) -> Result<Option<crate::CronRow>, sc_storage::StorageError> {
            sc_storage::Storage::read(&self.inner, key).await
        }
        async fn read_all(&self) -> Result<Vec<crate::CronRow>, sc_storage::StorageError> {
            sc_storage::Storage::read_all(&self.inner).await
        }
        async fn write(&self, row: &crate::CronRow) -> Result<(), sc_storage::StorageError> {
            sc_storage::Storage::write(&self.inner, row).await
        }
    }
    impl sc_storage::AtomicStorage for HeldNext {
        async fn transaction<R, F>(
            &self,
            spec: &sc_storage::TransactionSpec,
            producer: F,
        ) -> Result<R, sc_storage::StorageError>
        where
            R: Send,
            F: for<'a> FnMut(
                    &'a mut sc_storage::Transaction<'_>,
                ) -> sc_storage::TransactionFuture<'a, R>
                + Send,
        {
            if spec.name() == "cron fenced update" && self.fail.load(Ordering::SeqCst) {
                return Err(sc_storage::StorageError::new(
                    sc_storage::StorageErrorKind::Unavailable,
                    "TEST.RESTORE",
                    "restore refused",
                    false,
                    "reconcile",
                ));
            }
            let result = sc_storage::AtomicStorage::transaction(&self.inner, spec, producer).await;
            if spec.name() == "cron fenced update" {
                let entered = self.entered.lock().unwrap().take();
                let release = self.release.lock().unwrap().take();
                if let (Some(entered), Some(release)) = (entered, release) {
                    entered.send(()).unwrap();
                    let _ = release.await;
                }
            }
            result
        }
    }

    #[tokio::test]
    async fn stop_after_next_commit_preserves_unlaunched_occurrence() {
        for mode in 0..3 {
            let (_, _, clock) = fixture();
            let scheduled = schedule();
            let (entered, observed) = tokio::sync::oneshot::channel();
            let (release, held) = tokio::sync::oneshot::channel();
            let fail = Arc::new(AtomicBool::new(false));
            let store = Arc::new(CronStorage::new(
                HeldNext {
                    inner: sc_storage::conformance::MemoryStorage::new(),
                    fail: Arc::clone(&fail),
                    entered: std::sync::Mutex::new(Some(entered)),
                    release: std::sync::Mutex::new(Some(held)),
                },
                ScheduleLimits::default(),
            ));
            let row = store
                .create(&scheduled, scheduled.next_run_at)
                .await
                .unwrap();
            let original = row.next_run_at;
            let scheduler = Arc::new(Scheduler::new(
                Arc::clone(&store),
                clock,
                Arc::new(SeqJitter::default()),
            ));
            let calls = Arc::new(AtomicUsize::new(0));
            let task = tokio::spawn({
                let scheduler = Arc::clone(&scheduler);
                let job = Arc::new(CountJob(Arc::clone(&calls)));
                async move { scheduler.run_due(job).await }
            });
            tokio::time::timeout(ManualClock::HANG_GUARD, observed)
                .await
                .unwrap()
                .unwrap();
            assert_ne!(
                store.get(row.id).await.unwrap().unwrap().next_run_at,
                original
            );
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3600);
            scheduler
                .core
                .controller
                .stop(crate::ShutdownBudget::new(deadline, deadline).unwrap())
                .unwrap();
            let updated: Timestamp = "2026-12-05T00:05:00Z".parse().unwrap();
            if mode == 1 {
                assert!(
                    store
                        .set_next(row.id, row.generation, updated)
                        .await
                        .unwrap()
                );
            }
            if mode == 2 {
                fail.store(true, Ordering::SeqCst);
            }
            release.send(()).unwrap();
            let result = tokio::time::timeout(ManualClock::HANG_GUARD, task)
                .await
                .unwrap()
                .unwrap();
            if mode == 2 {
                assert!(
                    matches!(result, Err(CronError::Store(error)) if error.kind() == crate::StoreErrorKind::Indeterminate)
                );
            } else {
                assert!(result.unwrap().is_empty());
            }
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            assert_eq!(
                store.get(row.id).await.unwrap().unwrap().next_run_at,
                if mode == 1 {
                    Some(updated)
                } else if mode == 2 {
                    Some("2026-12-05T00:01:00Z".parse().unwrap())
                } else {
                    original
                }
            );
        }
    }

    #[tokio::test]
    async fn nonrestorable_store_reports_indeterminate() {
        let (_, store, clock) = fixture();
        let scheduled = schedule();
        let row = store
            .create(&scheduled, scheduled.next_run_at)
            .await
            .unwrap();
        let (entered, _) = tokio::sync::oneshot::channel();
        let (_, release) = tokio::sync::oneshot::channel();
        let scheduler = Scheduler::new(
            Arc::new(HeldList {
                inner: store,
                entered: std::sync::Mutex::new(Some(entered)),
                release: std::sync::Mutex::new(Some(release)),
            }),
            clock,
            Arc::new(SeqJitter::default()),
        );
        let error = restore_refused_next(
            &scheduler.core,
            &row,
            scheduled.next_run_at,
            scheduled.next_run_at,
        )
        .await
        .unwrap_err();
        assert!(
            matches!(error, CronError::Store(error) if error.kind() == crate::StoreErrorKind::Indeterminate)
        );
    }
    impl AsyncStore for HeldList {
        fn limits(&self) -> ScheduleLimits {
            self.inner.limits()
        }
    }

    #[tokio::test]
    async fn stop_after_due_read_refuses_both_final_and_recurring_launches() {
        for finite in [false, true] {
            let (_, store, clock) = fixture();
            let mut scheduled = schedule();
            if finite {
                scheduled.spec = ScheduleSpec::new(
                    "due",
                    "0 0 0 5 12 * 2026",
                    std::time::Duration::from_secs(10),
                    serde_json::json!({}),
                )
                .unwrap();
            }
            store
                .create(&scheduled, scheduled.next_run_at)
                .await
                .unwrap();
            let (entered, observed) = tokio::sync::oneshot::channel();
            let (release, held) = tokio::sync::oneshot::channel();
            let scheduler = Arc::new(Scheduler::new(
                Arc::new(HeldList {
                    inner: store,
                    entered: std::sync::Mutex::new(Some(entered)),
                    release: std::sync::Mutex::new(Some(held)),
                }),
                clock,
                Arc::new(SeqJitter::default()),
            ));
            let controller = Arc::clone(&scheduler.core.controller);
            let calls = Arc::new(AtomicUsize::new(0));
            let task = tokio::spawn({
                let scheduler = Arc::clone(&scheduler);
                let job = Arc::new(CountJob(Arc::clone(&calls)));
                async move { scheduler.run_due(job).await }
            });
            tokio::time::timeout(ManualClock::HANG_GUARD, observed)
                .await
                .unwrap()
                .unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3600);
            controller
                .stop(crate::ShutdownBudget::new(deadline, deadline).unwrap())
                .unwrap();
            release.send(()).unwrap();
            let runs = tokio::time::timeout(ManualClock::HANG_GUARD, task)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert!(runs.is_empty(), "finite={finite}");
            assert_eq!(calls.load(Ordering::SeqCst), 0, "finite={finite}");
        }
    }
    #[tokio::test]
    async fn due_run_does_not_launch_after_indeterminate_next_write() {
        let (_, store, clock) = fixture();
        store
            .create(&schedule(), schedule().next_run_at)
            .await
            .unwrap();
        let scheduler = Scheduler::new(
            Arc::new(IndeterminateNext { inner: store }),
            clock,
            Arc::new(SeqJitter::default()),
        );
        let calls = Arc::new(AtomicUsize::new(0));
        let runs = scheduler
            .run_due(Arc::new(CountJob(Arc::clone(&calls))))
            .await
            .unwrap();
        assert!(runs.is_empty());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
}
