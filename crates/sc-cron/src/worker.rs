//! The worker task that ticks every active schedule.
//!
//! The worker keeps one slot per active schedule: its stored row (whose
//! expression is already parsed), its next run time and at most one run in
//! flight. Each loop pass it (1) reloads the rows if signalled or a retry is
//! due, (2) times out runs past their deadline, (3) launches the runs that
//! are due, then sleeps on the clock until the next run time, the nearest
//! run deadline, a reload signal, a run finishing or shutdown. The worker is
//! the only caller of [`Clock::sleep_until`], so a manual clock's parks tell
//! a test that the worker has settled. Shutdown is checked between slots,
//! so a stop request is honoured before the next store call.
//!
//! Each run is its own tokio task: stop check, then the job, under one
//! deadline on the clock's monotonic timeline. A timed-out run is aborted at
//! its deadline by the worker loop, so the next tick is never delayed by it,
//! and a wall-clock jump cannot cut it short. A tick that comes due while
//! the previous run is still in flight is skipped and logged. Every store
//! write names `(id, generation)`; a fenced write makes the worker reload.
//!
//! A run is the row's [`HookTarget`]: a Rust job or `python3 <module>`
//! (REQ-CRON-0013). The worker reads that hook once per launch, before the
//! stop check; a Python path that cannot be built is recorded
//! [`RunOutcome::Failed`] and the schedule stays active and enabled. The stop
//! check answers continue, disable or delete (REQ-CRON-0005,
//! ADR-CRON-0007). A disabled schedule has no slot, so it never fires
//! (REQ-CRON-0014).
//!
//! Nothing signals this worker when another process starts, restarts,
//! enables, disables or stops a schedule, and a schedule it holds no slot for
//! (new, disabled, ended) wakes nothing. So the worker reloads at least once
//! per [`DEFAULT_RELOAD_POLL`] (or the interval set with
//! `Scheduler::with_reload_poll`) on the injected clock, whatever the rows
//! are: a change made elsewhere is noticed at most one interval after it is
//! stored (REQ-CRON-0014). A reload is one `list_active` query that keeps
//! every unchanged slot, so the poll is cheap.

use crate::constants as events;
use crate::constants::EXHAUSTED;
use crate::constants::RELOAD_RETRY_MAX_SECS;
use crate::constants::RELOAD_RETRY_MAX_SHIFT;

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use tokio::sync::{oneshot, watch};
use tokio::task::{JoinError, JoinHandle};

use crate::clock::wall_after;
use crate::coord::{MontyFeedGuard, RunCoord};
use crate::hook::{ResolvedTarget, Step, stop_step, tick_outcome};
use crate::{
    Clock, CronError, HookCall, HookEvent, HookTarget, Job, MissedTickPolicy, PythonHook,
    RunOutcome, Schedule, StopDecision, Timestamp,
};

mod event_rows;
#[cfg(test)]
mod reconciliation_tests;
mod store_calls;
mod worker_runs;

pub(crate) use event_rows::{emit, log, recording_event};
use worker_runs::{cancel_slot_run, finished, panic_message};
pub(crate) use worker_runs::{event_record, failed_outcome, terminal_event};

impl Schedule {
    pub(crate) fn deadline(&self, now: Instant) -> Option<Instant> {
        now.checked_add(self.spec.timeout.get())
    }
}

pub(crate) fn deadline_overflow() -> RunOutcome {
    CronError::HookFailed("deadline overflows the clock".into()).recorded()
}

pub(crate) fn launched_fields(deadline: Instant, now: Instant) -> serde_json::Value {
    serde_json::json!({"deadline_remaining_ms": deadline.saturating_duration_since(now).as_millis() as u64})
}

pub(crate) fn join_failure_detail(
    schedule: &Schedule,
    rust_detail: impl FnOnce() -> String,
    redacted: &str,
) -> String {
    if matches!(schedule.spec.hook, HookTarget::Rust) {
        rust_detail()
    } else {
        redacted.to_owned()
    }
}

pub(crate) use crate::correlation::{RunCorrelation, run_correlation};

/// What a run task reports back to the worker.
#[derive(Debug)]
pub(crate) enum Report {
    /// The stop check asked to end the schedule; the job did not run.
    Delete(String),
    /// The stop check asked to disable the schedule; the job did not run.
    Disable(String),
    /// The job ran with this outcome, or the run was skipped with one.
    Ran(RunOutcome),
}

/// The join a slot holds. Monty joins are not aborted when the slot drops.
enum RunHandle {
    Abortable(JoinHandle<Report>),
    #[cfg(feature = "monty")]
    Monty(JoinHandle<crate::monty_run::FeedDone>),
}

/// One run in flight.
struct InFlight {
    correlation: RunCorrelation,
    handle: Option<RunHandle>,
    /// On the clock's monotonic timeline. Ignored while `is_monty` is set:
    /// that run is not woken or expired from this instant.
    deadline: Instant,
    guard: Option<MontyFeedGuard>,
}

impl InFlight {
    fn is_monty(&self) -> bool {
        #[cfg(feature = "monty")]
        {
            matches!(self.handle, Some(RunHandle::Monty(_)))
        }
        #[cfg(not(feature = "monty"))]
        {
            false
        }
    }
}

/// A fallback for unwinding or dropping the worker future. Normal removal and
/// shutdown take and join the handle before this drop. Async cleanup cannot run
/// from Drop; callers must await `WorkerHandle::shutdown` to completion.
impl Drop for InFlight {
    fn drop(&mut self) {
        if let Some(RunHandle::Abortable(handle)) = self.handle.take() {
            handle.abort();
        }
    }
}

/// A row change that arrived while a Monty feed was still inside this slot.
#[cfg_attr(not(feature = "monty"), allow(dead_code))]
#[derive(Clone, Debug)]
enum Queued {
    None,
    Replace(Box<Schedule>),
    Disable,
    Delete,
}

/// One active schedule as the worker tracks it.
struct Slot {
    schedule: Schedule,
    next: Option<DateTime<Utc>>,
    run: Option<InFlight>,
    queued: Queued,
    /// Logging-only deduplication while run_due retains this name.
    last_skipped: Option<DateTime<Utc>>,
}

/// Backoff for a failed reload, or for a failed stop or disable write: 1 s
/// doubling per failure, capped at 60 s.
#[derive(Debug, Default)]
struct ReloadRetry {
    failures: u32,
    due: Option<DateTime<Utc>>,
}

impl ReloadRetry {
    fn delay(failures: u32) -> chrono::Duration {
        let secs = (1i64 << failures.min(RELOAD_RETRY_MAX_SHIFT)).min(RELOAD_RETRY_MAX_SECS);
        chrono::Duration::seconds(secs)
    }

    fn failed(&mut self, now: DateTime<Utc>) {
        self.due = Some(now + Self::delay(self.failures));
        self.failures = self.failures.saturating_add(1);
    }

    fn succeeded(&mut self) {
        *self = Self::default();
    }

    fn is_due(&self, now: DateTime<Utc>) -> bool {
        self.due.is_some_and(|due| due <= now)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EndResult {
    Answered,
    Retry,
    Reconcile,
}

pub(crate) struct WorkerParts<C> {
    pub(crate) store: Arc<dyn crate::async_store::AsyncStore>,
    pub(crate) clock: Arc<C>,
    pub(crate) job: Arc<dyn Job>,
    pub(crate) policy: MissedTickPolicy,
    pub(crate) coord: Arc<RunCoord>,
    pub(crate) environment: Arc<crate::HookEnvironmentHost>,
    #[cfg(feature = "monty")]
    pub(crate) hosts: Arc<crate::MontyHostRegistry>,
    pub(crate) controller: Arc<crate::operation::Controller>,
    pub(crate) cooperative: bool,
    pub(crate) reload_poll: Duration,
    pub(crate) shutdown: oneshot::Receiver<Option<tokio::time::Instant>>,
}

pub(crate) struct Worker<C> {
    store: Arc<dyn crate::async_store::AsyncStore>,
    clock: Arc<C>,
    job: Arc<dyn Job>,
    policy: MissedTickPolicy,
    coord: Arc<RunCoord>,
    environment: Arc<crate::HookEnvironmentHost>,
    #[cfg(feature = "monty")]
    hosts: Arc<crate::MontyHostRegistry>,
    controller: Arc<crate::operation::Controller>,
    cooperative: bool,
    shutdown: oneshot::Receiver<Option<tokio::time::Instant>>,
    /// Tokio instant from [`crate::WorkerHandle::shutdown`]. `None` when the
    /// handle was dropped, which stops the worker without a handle deadline.
    handle_deadline: Option<tokio::time::Instant>,
    stopping: bool,
    slots: Vec<Slot>,
    reload_wanted: bool,
    retry: ReloadRetry,
    /// Backoff for the writes a stop check or an exhausted schedule needs.
    /// Unlike `retry`, a successful reload does not reset it: only a write
    /// that reached the store does, so a store that keeps failing that write
    /// is retried at 1 s, 2 s, ... 60 s, not every second.
    write_retry: ReloadRetry,
    /// Exhausted schedules whose ending write failed. Their last occurrence
    /// has run, but the stored next run is still that occurrence, so a slot
    /// rebuilt from the row would run it again: no slot is built for these,
    /// and the write is retried until the store answers.
    pending_ends: Vec<(Schedule, RunCorrelation)>,
    /// Final occurrences whose ending write has no known terminal result.
    /// Suppress them until a successful read shows the generation inactive.
    uncertain_ends: Vec<(crate::ScheduleId, crate::Generation)>,
    /// The most the worker waits between reloads.
    reload_poll: chrono::Duration,
    /// When the next periodic reload is due; `None` until the first reload
    /// succeeds, and while a failed reload is being retried by the backoff.
    poll_due: Option<DateTime<Utc>>,
}

/// Resolves the stored hook of one launch of `schedule`.
///
/// An error is the outcome to record, [`RunOutcome::Failed`], with the
/// schedule left active and enabled; it is logged as `resolve_failed`.
pub(crate) fn resolve(
    job: &Arc<dyn Job>,
    schedule: &Schedule,
    logger: &sc_command::observability::SharedCanonicalLog,
    correlation: RunCorrelation,
) -> Result<ResolvedTarget, RunOutcome> {
    let (target, error) = match &schedule.spec.hook {
        HookTarget::Rust => return Ok(ResolvedTarget::Rust(Arc::clone(job))),
        HookTarget::Python { module } => {
            match PythonHook::new_with_logger(module, Arc::clone(logger)) {
                Ok(hook) => {
                    return Ok(ResolvedTarget::Python(
                        hook.with_correlation(correlation.clone()),
                    ));
                }
                Err(error) => (module.display().to_string(), error),
            }
        }
        HookTarget::Monty { .. } => (
            "monty".to_owned(),
            CronError::HookFailed(
                "Monty hooks require sc-cron's optional `monty` feature".to_owned(),
            ),
        ),
    };
    let detail = crate::run_failure::detail(Some(error.code()), &error.to_string(), None);
    crate::worker::log(
        logger,
        events::TARGET_RESOLVE_FAILED,
        Some(schedule),
        serde_json::json!({"target": target, "error": detail}),
        correlation.as_ref(),
    );
    Err(failed_outcome(
        events::CODE_TARGET_RESOLVE,
        detail,
        events::TARGET_RESOLVE_RECOVERY,
    ))
}

/// One run of `target` for `schedule`: the stop check, then the run, under
/// `deadline` on `clock`'s monotonic timeline (REQ-CRON-0005, REQ-CRON-0013).
pub(crate) async fn run_target_with_environment<C: Clock + ?Sized>(
    target: ResolvedTarget,
    clock: Arc<C>,
    schedule: &Schedule,
    deadline: Instant,
    host: &crate::HookEnvironmentHost,
) -> Report {
    if let Err(error) = schedule.spec.validate_environment() {
        return Report::Ran(error.recorded());
    }
    let payload = &schedule.spec.payload;
    match target {
        ResolvedTarget::Rust(job) => match job.should_stop(payload).await {
            StopDecision::Continue => Report::Ran(job.run(payload, deadline).await),
            StopDecision::Disable(reason) => Report::Disable(reason),
            StopDecision::Delete(reason) => Report::Delete(reason),
        },
        ResolvedTarget::Python(hook) => {
            let environment = match host.snapshot(clock.as_ref(), schedule, deadline).await {
                Ok(environment) => environment,
                Err(outcome) => return Report::Ran(outcome),
            };
            let hook = hook.with_env(environment.child_env());
            // resolve installed RunCoord's identical logger Arc. The resolved
            // hook carries it through this future into supervise_with_logger.
            let call = |event| HookCall {
                event,
                schedule: &schedule.spec.name,
                payload,
                timeout: schedule.spec.timeout,
                deadline,
            };
            match stop_step(&hook, clock.as_ref(), &call(HookEvent::Stop), &environment).await {
                Step::Run => Report::Ran(
                    tick_outcome(&hook, clock.as_ref(), &call(HookEvent::Tick), &environment).await,
                ),
                Step::Skip(outcome) => Report::Ran(outcome),
                Step::Disable(reason) => Report::Disable(reason),
                Step::Delete(reason) => Report::Delete(reason),
            }
        }
    }
}

#[cfg(test)]
pub(crate) async fn run_target<C: Clock + ?Sized>(
    target: ResolvedTarget,
    clock: Arc<C>,
    schedule: &Schedule,
    deadline: Instant,
) -> Report {
    run_target_with_environment(
        target,
        clock,
        schedule,
        deadline,
        &crate::HookEnvironmentHost::new(),
    )
    .await
}

impl<C> Worker<C>
where
    C: Clock + 'static,
{
    pub(crate) fn new(parts: WorkerParts<C>) -> Self {
        Self {
            store: parts.store,
            clock: parts.clock,
            job: parts.job,
            policy: parts.policy,
            coord: parts.coord,
            environment: parts.environment,
            #[cfg(feature = "monty")]
            hosts: parts.hosts,
            controller: parts.controller,
            cooperative: parts.cooperative,
            shutdown: parts.shutdown,
            handle_deadline: None,
            stopping: false,
            slots: Vec::new(),
            reload_wanted: true,
            retry: ReloadRetry::default(),
            write_retry: ReloadRetry::default(),
            pending_ends: Vec::new(),
            uncertain_ends: Vec::new(),
            reload_poll: chrono::Duration::from_std(parts.reload_poll)
                .unwrap_or(chrono::Duration::MAX),
            poll_due: None,
        }
    }

    /// Returns whether shutdown was requested, without waiting.
    fn note_stop(&mut self, deadline: Option<tokio::time::Instant>) {
        self.stopping = true;
        if deadline.is_some() {
            self.handle_deadline = deadline;
        }
    }

    fn stop_requested(&mut self) -> bool {
        if let Some(budget) = self.controller.budget() {
            self.note_stop(Some(budget.grace.into()));
        }
        if !self.stopping {
            match self.shutdown.try_recv() {
                Ok(deadline) => self.note_stop(deadline),
                Err(oneshot::error::TryRecvError::Closed) => self.stopping = true,
                Err(oneshot::error::TryRecvError::Empty) => {}
            }
        }
        self.stopping
    }

    pub(crate) async fn run(mut self, mut reload: watch::Receiver<u64>) {
        let mut reload_open = true;
        let mut lifecycle = self.controller.subscribe();
        loop {
            if self.stop_requested() {
                break;
            }
            let due = self.clock.now();
            let write_due = self.write_retry.is_due(due);
            if write_due {
                self.write_retry.due = None;
                self.retry_ends().await;
            }
            if self.reload_wanted || write_due || self.retry.is_due(due) || self.poll_is_due(due) {
                self.reload().await;
            }
            self.abort_abortable(Some(self.clock.monotonic_now())).await;
            let now = self.clock.now();
            self.launch_due(now).await;
            if self.stop_requested() {
                break;
            }
            // A fenced write asks for a reload: do it now, not at the next wake.
            let wake = if self.reload_wanted { now } else { self.wake() };
            let clock = Arc::clone(&self.clock);
            tokio::select! {
                biased;
                _ = lifecycle.changed() => {}
                message = &mut self.shutdown => {
                    self.note_stop(message.ok().flatten());
                    break;
                }
                changed = reload.changed(), if reload_open => {
                    // A dropped scheduler cannot signal again; keep ticking.
                    reload_open = changed.is_ok();
                    self.reload_wanted |= reload_open;
                }
                (index, finished, guard) = finished(&mut self.slots) => {
                    self.on_finished(index, finished, guard).await;
                }
                () = clock.sleep_until(wake) => {}
            }
        }
        self.controller.note_ordinary_completion();
        if self.cooperative {
            self.controller.status(crate::ShutdownStatus::CleaningUp);
        }
        self.drain().await;
    }

    /// The earliest wall-clock instant the worker has something to do.
    fn wake(&self) -> DateTime<Utc> {
        let (now, monotonic) = (self.clock.now(), self.clock.monotonic_now());
        let slots = self.slots.iter().flat_map(|slot| {
            let deadline = slot
                .run
                .as_ref()
                .filter(|run| !run.is_monty())
                .map(|run| wall_after(now, run.deadline.saturating_duration_since(monotonic)));
            let next = slot
                .next
                .into_iter()
                .filter(|_| !self.coord.name_in_flight(&slot.schedule.spec.name));
            next.chain(deadline)
        });
        slots
            .chain(self.retry.due)
            .chain(self.write_retry.due)
            .chain(self.poll_due)
            .min()
            .unwrap_or(DateTime::<Utc>::MAX_UTC)
    }

    fn poll_is_due(&self, now: DateTime<Utc>) -> bool {
        self.poll_due.is_some_and(|due| due <= now)
    }

    /// Asks for a reload, with backoff, after a store error on a stop check's
    /// `Delete` or `Disable` left a schedule without a slot, so it is not
    /// silently lost. The reload rebuilds the slot from the row, which is
    /// still active and enabled, and its next run was already advanced.
    ///
    /// Not for an exhausted schedule: its stored next run is the occurrence
    /// that has already run, so a rebuilt slot would run it again. Those go
    /// through [`Worker::end_exhausted`].
    fn rebuild_later(&mut self) {
        self.write_retry.failed(self.clock.now());
    }

    /// Called when a stop or disable write reached the store.
    fn write_answered(&mut self) {
        if self.pending_ends.is_empty() {
            self.write_retry.failures = 0;
        }
    }

    fn is_pending_end(&self, schedule: &Schedule) -> bool {
        self.uncertain_ends
            .contains(&(schedule.id, schedule.generation))
            || self.pending_ends.iter().any(|(ending, _)| {
                ending.id == schedule.id && ending.generation == schedule.generation
            })
    }

    /// Ends a consumed final occurrence. Retryable failures back off; an
    /// uncertain write is reconciled by reads. Neither can rebuild a slot.
    async fn end_exhausted(&mut self, schedule: &Schedule, correlation: RunCorrelation) {
        match self.end(schedule, EXHAUSTED, correlation.clone()).await {
            EndResult::Answered => {}
            EndResult::Reconcile => self.uncertain_ends.push((schedule.id, schedule.generation)),
            EndResult::Retry => {
                if !self.is_pending_end(schedule) {
                    self.pending_ends.push((schedule.clone(), correlation));
                }
                self.write_retry.failed(self.clock.now());
            }
        }
    }

    /// Retries only ending writes known to be safe to repeat.
    async fn retry_ends(&mut self) {
        for (schedule, correlation) in std::mem::take(&mut self.pending_ends) {
            if self.stop_requested() {
                self.pending_ends.push((schedule, correlation));
            } else {
                self.end_exhausted(&schedule, correlation).await;
            }
        }
    }

    fn now_stamp(&self) -> Timestamp {
        Timestamp::from_datetime(self.clock.now())
    }

    async fn reload(&mut self) {
        self.reload_wanted = false;
        // A successful reload arms the poll again; a failed one is retried by
        // the backoff, so a past deadline must not linger and spin the loop.
        self.poll_due = None;
        // The interval counts from before the query: a write made after the
        // rows were read is then at most one interval from the next reload.
        let started = self.clock.now();
        match self
            .store_call(|store, context| async move {
                crate::async_store::list_active_scoped(&store, context.as_ref()).await
            })
            .await
        {
            Ok(rows) => {
                self.retry.succeeded();
                self.poll_due = started.checked_add_signed(self.reload_poll);
                self.merge(rows).await;
            }
            Err(error) => {
                crate::worker::log(
                    &self.coord.logger,
                    events::SCHEDULE_RELOAD_FAILED,
                    None,
                    serde_json::json!({"error": error.to_string()}),
                    None,
                );
                self.retry.failed(self.clock.now());
            }
        }
    }

    /// Keeps the slots whose `(id, generation)` is unchanged, builds the rest.
    ///
    /// Once shutdown is requested no new slot is built (that needs store
    /// calls), but the keep-matching pass still runs to the end: an unchanged
    /// slot's in-flight run must reach `drain` and be recorded, not be
    /// cancelled by dropping its slot.
    async fn merge(&mut self, rows: Vec<Schedule>) {
        self.uncertain_ends.retain(|&(id, generation)| {
            rows.iter()
                .any(|row| row.is_active() && row.id == id && row.generation == generation)
        });
        let mut previous = std::mem::take(&mut self.slots);
        for schedule in rows.into_iter().filter(|schedule| schedule.is_active()) {
            if let Some(index) = previous.iter().position(|slot| {
                slot.schedule.id == schedule.id && slot.schedule.generation == schedule.generation
            }) {
                let mut slot = previous.swap_remove(index);
                if schedule.enabled {
                    if slot.run.as_ref().is_some_and(InFlight::is_monty)
                        && !matches!(slot.queued, Queued::None)
                    {
                        slot.queued = Queued::Replace(Box::new(schedule));
                    }
                    self.slots.push(slot);
                    continue;
                } else if slot.run.as_ref().is_some_and(InFlight::is_monty) {
                    slot.queued = Queued::Disable;
                    self.slots.push(slot);
                    continue;
                } else if slot.run.is_some() {
                    crate::worker::log(
                        &self.coord.logger,
                        events::SCHEDULE_CANCELLED,
                        Some(&slot.schedule),
                        serde_json::json!({"reason": "schedule disabled"}),
                        slot.run.as_ref().and_then(|run| run.correlation.as_ref()),
                    );
                }
                cancel_slot_run(&mut slot).await;
                continue;
            }
            if let Some(index) = previous.iter().position(|slot| {
                slot.schedule.spec.name == schedule.spec.name
                    && slot.run.as_ref().is_some_and(InFlight::is_monty)
            }) {
                let mut slot = previous.swap_remove(index);
                slot.queued = if schedule.enabled {
                    Queued::Replace(Box::new(schedule))
                } else {
                    Queued::Disable
                };
                self.slots.push(slot);
                continue;
            }
            if schedule.enabled
                && !self.stop_requested()
                && let Some(slot) = self.new_slot(schedule).await
            {
                self.slots.push(slot);
            }
        }
        for mut slot in previous {
            if slot.run.as_ref().is_some_and(InFlight::is_monty) {
                slot.queued = Queued::Delete;
                self.slots.push(slot);
                continue;
            } else if slot.run.is_some() {
                crate::worker::log(
                    &self.coord.logger,
                    events::SCHEDULE_CANCELLED,
                    Some(&slot.schedule),
                    serde_json::json!({"reason": "schedule ended, disabled or restarted"}),
                    slot.run.as_ref().and_then(|run| run.correlation.as_ref()),
                );
            }
            cancel_slot_run(&mut slot).await;
        }
    }

    async fn new_slot(&mut self, schedule: Schedule) -> Option<Slot> {
        if self.is_pending_end(&schedule) {
            // Its last occurrence has run; only the ending write is missing.
            return None;
        }
        if crate::scheduler::run_due::consumed_last_occurrence(&schedule) {
            if !crate::scheduler::run_due::last_outcome_refused(&schedule) {
                self.end_exhausted(&schedule, None).await;
            }
            return None;
        }
        let next = if let Some(next) = schedule.next_run_at {
            Some(next.as_datetime())
        } else {
            // The port allows an active row without a next run (a store
            // that never had one); compute it. A corrupt stored value
            // never reaches here: it fails decoding in the store.
            let next = schedule
                .spec
                .expr
                .next_run(schedule.jitter, self.clock.now());
            if let Some(next) = next {
                self.persist_next(&schedule, next).await;
            }
            next
        };
        if next.is_none() {
            self.end_exhausted(&schedule, None).await;
            return None;
        }
        Some(Slot {
            schedule,
            next,
            run: None,
            queued: Queued::None,
            last_skipped: None,
        })
    }

    /// Launches every due slot, per the missed-tick policy.
    async fn launch_due(&mut self, now: DateTime<Utc>) {
        let mut index = 0;
        while index < self.slots.len() {
            if self.stop_requested() {
                return;
            }
            let Some(slot) = self.slots.get_mut(index) else {
                return;
            };
            if self.coord.name_in_flight(&slot.schedule.spec.name) {
                if let Some(due) = slot.next.filter(|next| *next <= now)
                    && slot.last_skipped != Some(due)
                {
                    slot.last_skipped = Some(due);
                    crate::worker::log(
                        &self.coord.logger,
                        events::RUN_SKIPPED_IN_FLIGHT,
                        Some(&slot.schedule),
                        serde_json::json!({"reason": "run_due still holds this name"}),
                        None,
                    );
                }
                index += 1;
                continue;
            }
            let Some(due) = slot.next.filter(|next| *next <= now) else {
                index += 1;
                continue;
            };
            let (expr, jitter) = (&slot.schedule.spec.expr, slot.schedule.jitter);
            let missed = expr.next_run(jitter, due).is_some_and(|after| after <= now);
            let next = expr.next_run(jitter, now);
            slot.next = next;
            let schedule = slot.schedule.clone();
            if let Some(next) = next
                && !self.persist_next(&schedule, next).await
            {
                // Fenced: the schedule changed under us; the reload decides.
                index += 1;
                continue;
            }
            match self
                .dispatch_selected(index, missed, due, next, &schedule)
                .await
            {
                Some(true) => index += 1,
                Some(false) => {}
                None => return,
            }
        }
    }

    async fn dispatch_selected(
        &mut self,
        index: usize,
        missed: bool,
        due: DateTime<Utc>,
        next: Option<DateTime<Utc>>,
        schedule: &Schedule,
    ) -> Option<bool> {
        if let Some(slot) = self.slots.get_mut(index)
            && slot.run.is_none()
            && !(missed && self.policy == MissedTickPolicy::Skip)
        {
            slot.schedule.next_run_at = Some(Timestamp::from_datetime(due));
        }
        if !self
            .launch_selected(index, missed, run_correlation(schedule, Some(due)))
            .await
        {
            if let Some(next) = next {
                self.restore_refused_next(schedule, next, due).await;
            }
            return None;
        }
        let slot = self.slots.get(index)?;
        if slot.next.is_none() && slot.run.is_none() {
            let slot = self.slots.remove(index);
            self.end_exhausted(&slot.schedule, None).await;
            Some(false)
        } else {
            Some(true)
        }
    }

    async fn launch_selected(
        &mut self,
        index: usize,
        missed: bool,
        correlation: RunCorrelation,
    ) -> bool {
        let Some(slot) = self.slots.get(index) else {
            return false;
        };
        if slot.run.is_some() {
            crate::worker::log(
                &self.coord.logger,
                events::RUN_SKIPPED_IN_FLIGHT,
                Some(&slot.schedule),
                serde_json::json!({"reason": "previous run still in flight"}),
                None,
            );
        } else if missed && self.policy == MissedTickPolicy::Skip {
            crate::worker::log(
                &self.coord.logger,
                events::RUN_MISSED_SKIPPED,
                Some(&slot.schedule),
                serde_json::json!({}),
                None,
            );
        } else {
            if missed {
                crate::worker::log(
                    &self.coord.logger,
                    events::RUN_MISSED_REPLAYED,
                    Some(&slot.schedule),
                    serde_json::json!({}),
                    None,
                );
            }
            if self.stop_requested() {
                return false;
            }
            return self.launch(index, correlation).await;
        }
        true
    }

    async fn launch(&mut self, index: usize, correlation: RunCorrelation) -> bool {
        if !self.controller.admit_launch() {
            return false;
        }
        #[cfg(feature = "monty")]
        if matches!(
            self.slots.get(index).map(|slot| &slot.schedule.spec.hook),
            Some(HookTarget::Monty { .. })
        ) {
            self.launch_monty(index, correlation).await;
            return true;
        }
        let monotonic = self.clock.monotonic_now();
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        let Some(deadline) = slot.schedule.deadline(monotonic) else {
            let schedule = slot.schedule.clone();
            self.controller.note_ordinary_completion();
            self.record(&schedule, deadline_overflow(), correlation)
                .await;
            return true;
        };
        let handle = match resolve(
            &self.job,
            &slot.schedule,
            &self.coord.logger,
            correlation.clone(),
        ) {
            Ok(target) => {
                let clock = Arc::clone(&self.clock);
                let schedule = slot.schedule.clone();
                let environment = Arc::clone(&self.environment);
                tokio::spawn(async move {
                    run_target_with_environment(target, clock, &schedule, deadline, &environment)
                        .await
                })
            }
            Err(outcome) => tokio::spawn(async move { Report::Ran(outcome) }),
        };
        crate::worker::log(
            &self.coord.logger,
            events::RUN_LAUNCHED,
            Some(&slot.schedule),
            launched_fields(deadline, self.clock.monotonic_now()),
            correlation.as_ref(),
        );
        slot.run = Some(InFlight {
            correlation,
            handle: Some(RunHandle::Abortable(handle)),
            deadline,
            guard: None,
        });
        true
    }

    /// Records a finished run. Returns whether the slot was removed.
    async fn complete(
        &mut self,
        index: usize,
        result: Result<Report, JoinError>,
        correlation: RunCorrelation,
    ) -> bool {
        self.controller.note_ordinary_completion();
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        slot.run = None;
        let schedule = slot.schedule.clone();
        match result {
            Ok(Report::Delete(reason)) => {
                self.slots.remove(index);
                if self.end(&schedule, &reason, correlation.clone()).await == EndResult::Retry {
                    self.rebuild_later();
                }
                return true;
            }
            Ok(Report::Disable(reason)) => {
                self.slots.remove(index);
                self.disable(&schedule, &reason, correlation.clone()).await;
                return true;
            }
            Ok(Report::Ran(outcome)) => self.record(&schedule, outcome, correlation.clone()).await,
            Err(error) if error.is_panic() => {
                let message = join_failure_detail(
                    &schedule,
                    || panic_message(error),
                    "hook or environment provider task panicked",
                );
                crate::worker::log(
                    &self.coord.logger,
                    events::JOB_JOIN_FAILED,
                    Some(&schedule),
                    serde_json::json!({"error": message}),
                    correlation.as_ref(),
                );
                self.record(
                    &schedule,
                    failed_outcome(events::CODE_JOB_JOIN, message, events::JOB_JOIN_RECOVERY),
                    correlation.clone(),
                )
                .await;
            }
            Err(error) => {
                crate::worker::log(
                    &self.coord.logger,
                    events::SCHEDULE_CANCELLED,
                    Some(&schedule),
                    serde_json::json!({"reason": &error.to_string()}),
                    correlation.as_ref(),
                );
            }
        }
        self.finish_exhausted(index, &schedule, correlation).await
    }

    async fn finish_exhausted(
        &mut self,
        index: usize,
        schedule: &Schedule,
        correlation: RunCorrelation,
    ) -> bool {
        if self
            .slots
            .get(index)
            .is_some_and(|slot| slot.next.is_none())
        {
            self.slots.remove(index);
            self.end_exhausted(schedule, correlation).await;
            return true;
        }
        false
    }

    async fn record(
        &mut self,
        schedule: &Schedule,
        outcome: RunOutcome,
        correlation: RunCorrelation,
    ) {
        let (id, generation) = (schedule.id, schedule.generation);
        let at = self.now_stamp();
        let recorded = outcome.clone();
        let result = if let Some(occurrence) = schedule.next_run_at {
            self.store_call(move |store, context| async move {
                crate::async_store::change(
                    &store,
                    id,
                    generation,
                    crate::storage::Change::Record(at, occurrence, outcome),
                    context,
                )
                .await
            })
            .await
        } else {
            Err(
                crate::StoreError::new(crate::StoreErrorKind::Other, "missing_run_occurrence")
                    .into(),
            )
        };
        let fenced = matches!(result, Ok(false));
        emit(
            &self.coord.logger,
            recording_event(
                self.coord.logger.service_name().clone(),
                schedule,
                &recorded,
                result,
                [
                    events::RUN_FINISHED,
                    events::RUN_FENCED,
                    events::RUN_RECORD_FAILED,
                ],
                "record_run",
            ),
            correlation.as_ref(),
        );
        if fenced {
            self.reload_wanted = true;
        }
    }

    async fn restore_refused_next(
        &mut self,
        schedule: &Schedule,
        expected: DateTime<Utc>,
        previous: DateTime<Utc>,
    ) {
        let (id, generation) = (schedule.id, schedule.generation);
        let change = crate::storage::Change::RestoreNext(
            Timestamp::from_datetime(expected),
            Timestamp::from_datetime(previous),
        );
        self.stop_requested();
        let result = self
            .store_call(move |store, context| async move {
                crate::async_store::change(&store, id, generation, change, context).await
            })
            .await;
        if let Err(error) = result {
            crate::worker::log(
                &self.coord.logger,
                events::SCHEDULE_NEXT_FAILED,
                Some(schedule),
                serde_json::json!({"error": error.to_string()}),
                None,
            );
        }
    }

    /// Stores the next run time; fencing or uncertain persistence refuses launch.
    async fn persist_next(&mut self, schedule: &Schedule, next: DateTime<Utc>) -> bool {
        let (id, generation) = (schedule.id, schedule.generation);
        let next = Timestamp::from_datetime(next);
        match self
            .store_call(move |store, context| async move {
                crate::async_store::change(
                    &store,
                    id,
                    generation,
                    crate::storage::Change::Next(next),
                    context,
                )
                .await
            })
            .await
        {
            Ok(true) => true,
            Ok(false) => {
                self.fenced(schedule, "set_next", None);
                false
            }
            Err(error) => {
                // Uncertain persistence cannot authorize an external launch or automatic replay.
                let reconcile = self.persistence_requires_reconciliation(&error);
                crate::worker::log(
                    &self.coord.logger,
                    events::SCHEDULE_NEXT_FAILED,
                    Some(schedule),
                    serde_json::json!({"error": error.to_string()}),
                    None,
                );
                !reconcile
            }
        }
    }

    /// Writes the end of a schedule; known failures may retry, while uncertain
    /// or committed-late writes remain reported and cannot be replayed.
    async fn end(
        &mut self,
        schedule: &Schedule,
        reason: &str,
        correlation: RunCorrelation,
    ) -> EndResult {
        let (id, generation) = (schedule.id, schedule.generation);
        let at = self.now_stamp();
        let owned = reason.to_owned();
        match self
            .store_call(move |store, context| async move {
                crate::async_store::change(
                    &store,
                    id,
                    generation,
                    crate::storage::Change::Stop(at, owned),
                    context,
                )
                .await
            })
            .await
        {
            Ok(true) => {
                crate::worker::log(
                    &self.coord.logger,
                    events::SCHEDULE_STOPPED,
                    Some(schedule),
                    serde_json::json!({"reason": reason}),
                    correlation.as_ref(),
                );
            }
            Ok(false) => self.fenced(schedule, "stop", correlation.clone()),
            Err(error) => {
                crate::worker::log(
                    &self.coord.logger,
                    events::SCHEDULE_STOP_FAILED,
                    Some(schedule),
                    serde_json::json!({"error": error.to_string()}),
                    correlation.as_ref(),
                );
                return if self.persistence_requires_reconciliation(&error) {
                    EndResult::Reconcile
                } else {
                    EndResult::Retry
                };
            }
        }
        self.write_answered();
        EndResult::Answered
    }

    /// Disables the schedule on its stop check's say-so; fenced like every write.
    async fn disable(&mut self, schedule: &Schedule, reason: &str, correlation: RunCorrelation) {
        let (id, generation) = (schedule.id, schedule.generation);
        let at = self.now_stamp();
        let owned = reason.to_owned();
        let occurrence = schedule.next_run_at;
        match self
            .store_call(move |store, context| async move {
                crate::async_store::change(
                    &store,
                    id,
                    generation,
                    crate::storage::Change::Disable(at, occurrence, owned),
                    context,
                )
                .await
            })
            .await
        {
            Ok(true) => {
                crate::worker::log(
                    &self.coord.logger,
                    events::SCHEDULE_DISABLED,
                    Some(schedule),
                    serde_json::json!({"reason": reason}),
                    correlation.as_ref(),
                );
                let event = terminal_event(
                    self.coord.logger.service_name().clone(),
                    events::RUN_FINISHED,
                    schedule,
                    &RunOutcome::Refused(reason.to_owned()),
                );
                crate::events::emit(&self.coord.logger, event, correlation.as_ref());
                self.write_answered();
            }
            Ok(false) => self.fenced(schedule, "disable", correlation.clone()),
            Err(error) => {
                // The slot is gone but the row is still enabled: rebuild it.
                crate::worker::log(
                    &self.coord.logger,
                    events::SCHEDULE_DISABLE_FAILED,
                    Some(schedule),
                    serde_json::json!({"error": error.to_string()}),
                    correlation.as_ref(),
                );
                if !self.persistence_requires_reconciliation(&error) {
                    self.rebuild_later();
                }
            }
        }
    }

    fn fenced(&mut self, schedule: &Schedule, operation: &str, correlation: RunCorrelation) {
        crate::worker::log(
            &self.coord.logger,
            events::RUN_FENCED,
            Some(schedule),
            serde_json::json!({"operation": operation}),
            correlation.as_ref(),
        );
        self.reload_wanted = true;
    }
}

#[cfg(test)]
mod tests;
