//! In-flight worker run management, including the optional Monty feed lifecycle.

use crate::constants as events;
#[cfg(feature = "monty")]
use crate::constants::CODE_FEED_JOIN_FAILED;
#[cfg(feature = "monty")]
use crate::constants::FEED_JOIN_RECOVERY;

use std::future::poll_fn;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::task::Poll;
use std::time::Instant;

use tokio::task::JoinError;

use super::*;
use crate::clock::sleep_until_monotonic;

impl<S, C> Worker<S, C>
where
    S: ScheduleStore + 'static,
    C: Clock + 'static,
{
    /// Joins every in-flight run at once.
    ///
    /// Rust and Python abort and join at their own monotonic deadline when
    /// no Monty feed is outstanding. At a handle deadline they are cancelled
    /// and joined without a new outcome, unless a Monty feed is outstanding;
    /// then those siblings retain their `TimedOut` outcomes. Monty joins are
    /// not aborted.
    pub(super) async fn drain(&mut self) {
        let mut siblings_aborted = false;
        let mut lifecycle = self
            .controller
            .as_ref()
            .map(|controller| controller.subscribe());
        loop {
            if !self.slots.iter().any(|slot| slot.run.is_some()) {
                return;
            }
            let monty_busy = self.coord.feeds.load(Ordering::Acquire) > 0;
            let nearest = if monty_busy {
                None
            } else {
                self.nearest_abortable_deadline()
            };
            if let Some(budget) = self.controller.as_ref().and_then(|c| c.budget()) {
                self.handle_deadline = Some(budget.grace.into());
            }
            let shutdown_at = self.handle_deadline.filter(|_| !siblings_aborted);
            let clock = Arc::clone(&self.clock);
            tokio::select! {
                biased;
                () = async {
                    if let Some(lifecycle) = &mut lifecycle { let _ = lifecycle.changed().await; }
                    else { std::future::pending::<()>().await; }
                } => {}
                (index, finished, guard) = finished(&mut self.slots) => {
                    self.on_finished(index, finished, guard).await;
                }
                () = sleep_until_monotonic(clock.as_ref(), nearest.unwrap_or(Instant::now())), if nearest.is_some() => {
                    self.abort_abortable(Some(self.clock.monotonic_now()), "run deadline passed").await;
                }
                () = async {
                    if let Some(deadline) = shutdown_at {
                        let _ = tokio::time::timeout_at(deadline, std::future::pending::<()>()).await;
                    }
                }, if shutdown_at.is_some() => {
                    siblings_aborted = true;
                    if monty_busy {
                        self.coord.note_shutdown_deadline();
                        self.abort_abortable(None, "shutdown deadline passed while a Monty feed is in flight").await;
                    } else {
                        self.discard_abortable().await;
                    }
                }
            }
        }
    }

    /// Joins cancelled runs without introducing outcomes after a handle timeout.
    async fn discard_abortable(&mut self) {
        for slot in &mut self.slots {
            if !slot.run.as_ref().is_some_and(InFlight::is_monty) {
                cancel_slot_run(slot).await;
            }
        }
        if let Some(controller) = &self.controller {
            controller.note_ordinary_completion();
        }
    }

    fn nearest_abortable_deadline(&self) -> Option<Instant> {
        self.slots
            .iter()
            .filter_map(|slot| {
                slot.run
                    .as_ref()
                    .filter(|run| !run.is_monty())
                    .map(|run| run.deadline)
            })
            .min()
    }

    async fn abort_abortable(&mut self, cutoff: Option<Instant>, detail: &'static str) {
        let mut index = 0;
        while index < self.slots.len() {
            let due = self.slots.get(index).is_some_and(|slot| {
                slot.run
                    .as_ref()
                    .is_some_and(|run| !run.is_monty() && cutoff.is_none_or(|c| run.deadline <= c))
            });
            if !due {
                index += 1;
                continue;
            }
            let Some(run) = self.slots[index].run.take() else {
                index += 1;
                continue;
            };
            let correlation = run.correlation.clone();
            let event = detail_event(
                self.coord.logger.service_name().clone(),
                &self.slots[index].schedule,
                events::RUN_TIMED_OUT,
                detail,
            );
            crate::worker::emit(&self.coord.logger, event, correlation.as_ref());
            let result = await_aborted(run).await;
            if !self.complete(index, result, correlation).await {
                index += 1;
            }
        }
    }

    pub(super) async fn on_finished(
        &mut self,
        index: usize,
        finished: Finished,
        guard: Option<MontyFeedGuard>,
    ) {
        let correlation = self
            .slots
            .get(index)
            .and_then(|slot| slot.run.as_ref())
            .and_then(|run| run.correlation.clone());
        if let Some(slot) = self.slots.get_mut(index) {
            slot.run = None;
        }
        match finished {
            Finished::Report(result) => {
                drop(guard);
                self.complete(index, result, correlation).await;
            }
            #[cfg(feature = "monty")]
            Finished::Monty(result) => self.finish_monty(index, result, guard, correlation).await,
        }
    }

    #[cfg(feature = "monty")]
    pub(super) fn launch_monty(&mut self, index: usize, correlation: RunCorrelation) {
        let name = self
            .slots
            .get(index)
            .map(|slot| slot.schedule.spec.name.clone());
        let session = name.as_ref().and_then(|name| self.coord.take_repl(name));
        let guard = MontyFeedGuard::enter(&self.coord);
        self.spawn_feed(
            index,
            crate::monty_run::MontyPhase::Stop,
            session,
            guard,
            correlation,
        );
    }

    #[cfg(feature = "monty")]
    fn spawn_feed(
        &mut self,
        index: usize,
        phase: crate::monty_run::MontyPhase,
        session: Option<crate::monty_run::MontySession>,
        guard: MontyFeedGuard,
        correlation: RunCorrelation,
    ) {
        let Some(slot) = self.slots.get(index) else {
            drop(guard);
            return;
        };
        let HookTarget::Monty { source } = slot.schedule.spec.hook.clone() else {
            drop(guard);
            return;
        };
        let schedule = slot.schedule.clone();
        let clock = Arc::clone(&self.clock);
        let monotonic = self.clock.monotonic_now();
        let deadline = if phase == crate::monty_run::MontyPhase::Tick {
            session.as_ref().map_or(monotonic, |s| s.deadline)
        } else {
            monotonic
                .checked_add(schedule.spec.timeout.get())
                .unwrap_or(monotonic)
        };
        let snapshot = if phase == crate::monty_run::MontyPhase::Tick {
            session.as_ref().map(|s| Arc::clone(&s.environment))
        } else {
            None
        };
        let environment_host = Arc::clone(&self.environment);
        let hosts = Arc::clone(&self.hosts);
        let logger = Arc::clone(&self.coord.logger);
        let feed_correlation = correlation.clone();
        let handle = tokio::spawn(async move {
            let environment = match snapshot {
                Some(environment) => environment,
                None => match environment_host
                    .snapshot(clock.as_ref(), &schedule, deadline)
                    .await
                {
                    Ok(environment) => environment,
                    Err(outcome) => {
                        return crate::monty_run::FeedDone {
                            session: None,
                            result: crate::monty_run::FeedResult::Outcome(outcome),
                        };
                    }
                },
            };
            crate::monty_run::drive_feed(
                clock.as_ref(),
                crate::monty_run::FeedLaunch {
                    logger,
                    correlation: feed_correlation,
                    session,
                    source,
                    phase,
                    generation: schedule.generation,
                    name: schedule.spec.name.clone(),
                    payload: schedule.spec.payload.clone(),
                    timeout: schedule.spec.timeout,
                    deadline,
                    hosts,
                    environment,
                },
            )
            .await
        });
        self.install_feed(
            index,
            RunHandle::Monty(handle),
            deadline,
            guard,
            phase == crate::monty_run::MontyPhase::Stop,
            correlation,
        );
    }

    #[cfg(feature = "monty")]
    fn install_feed(
        &mut self,
        index: usize,
        handle: RunHandle,
        deadline: Instant,
        guard: MontyFeedGuard,
        launching: bool,
        correlation: RunCorrelation,
    ) {
        let Some(slot) = self.slots.get_mut(index) else {
            drop(guard);
            return;
        };
        if launching {
            let event = event_record(
                self.coord.logger.service_name().clone(),
                events::RUN_LAUNCHED,
                Some(&slot.schedule),
                serde_json::json!({"deadline_remaining_ms": deadline.saturating_duration_since(self.clock.monotonic_now()).as_millis() as u64}),
            );
            crate::worker::emit(&self.coord.logger, event, correlation.as_ref());
        }
        slot.run = Some(InFlight {
            correlation,
            handle: Some(handle),
            deadline,
            guard: Some(guard),
        });
    }

    #[cfg(feature = "monty")]
    async fn finish_monty(
        &mut self,
        index: usize,
        result: Result<crate::monty_run::FeedDone, JoinError>,
        guard: Option<MontyFeedGuard>,
        correlation: RunCorrelation,
    ) {
        let Some((done, guard)) = self
            .monty_feed_from_join(index, result, guard, correlation.clone())
            .await
        else {
            return;
        };
        self.apply_monty_feed_done(index, done, guard, correlation)
            .await;
    }

    #[cfg(feature = "monty")]
    async fn monty_feed_from_join(
        &mut self,
        index: usize,
        result: Result<crate::monty_run::FeedDone, JoinError>,
        guard: Option<MontyFeedGuard>,
        correlation: RunCorrelation,
    ) -> Option<(crate::monty_run::FeedDone, Option<MontyFeedGuard>)> {
        match result {
            Ok(done) => Some((done, guard)),
            Err(error) if error.is_panic() => {
                let message = "monty feed task panicked";
                if let Some(slot) = self.slots.get(index) {
                    let schedule = slot.schedule.clone();
                    let event = event_record(
                        self.coord.logger.service_name().clone(),
                        events::FEED_JOIN_FAILED,
                        Some(&schedule),
                        serde_json::json!({"error": message}),
                    );
                    crate::worker::emit(&self.coord.logger, event, correlation.as_ref());
                    self.record(
                        &schedule,
                        RunOutcome::Failed(format!(
                            "{CODE_FEED_JOIN_FAILED}: monty feed task panicked: {message}; {FEED_JOIN_RECOVERY}"
                        )),
                        correlation.clone(),
                    )
                    .await;
                }
                self.forget_repl(index);
                drop(guard);
                None
            }
            Err(error) => {
                if let Some(slot) = self.slots.get(index) {
                    let event = detail_event(
                        self.coord.logger.service_name().clone(),
                        &slot.schedule,
                        events::SCHEDULE_CANCELLED,
                        &error.to_string(),
                    );
                    crate::worker::emit(&self.coord.logger, event, correlation.as_ref());
                }
                drop(guard);
                None
            }
        }
    }

    #[cfg(feature = "monty")]
    async fn apply_monty_feed_done(
        &mut self,
        index: usize,
        done: crate::monty_run::FeedDone,
        guard: Option<MontyFeedGuard>,
        correlation: RunCorrelation,
    ) {
        use crate::monty_run::{FeedResult, MontyPhase};
        let Some(slot) = self.slots.get(index) else {
            drop(done.session);
            drop(guard);
            return;
        };
        let schedule = slot.schedule.clone();
        let queued = slot.queued.clone();
        let interrupt = self.stopping || !matches!(queued, Queued::None);
        match done.result {
            FeedResult::Disable(reason) => {
                drop(done.session);
                self.disable(&schedule, &reason, correlation.clone()).await;
                drop(guard);
                self.remove_or_settle_monty_slot(index, &queued).await;
            }
            FeedResult::Delete(reason) => {
                drop(done.session);
                if !self.end(&schedule, &reason, correlation.clone()).await {
                    self.rebuild_later();
                }
                drop(guard);
                self.remove_or_settle_monty_slot(index, &queued).await;
            }
            FeedResult::Continue if interrupt => {
                drop(done.session);
                drop(guard);
                self.settle_queued(index).await;
            }
            FeedResult::Continue => {
                let tick_guard = MontyFeedGuard::enter(&self.coord);
                drop(guard);
                self.spawn_feed(
                    index,
                    MontyPhase::Tick,
                    done.session,
                    tick_guard,
                    correlation.clone(),
                );
            }
            FeedResult::Outcome(outcome) => {
                let keep = matches!(outcome, RunOutcome::Ok) && !interrupt;
                self.record(&schedule, outcome, correlation.clone()).await;
                if keep {
                    if let Some(session) = done.session {
                        self.coord.store_repl(schedule.spec.name.clone(), session);
                    }
                } else {
                    self.coord.drop_repl(&schedule.spec.name);
                    drop(done.session);
                }
                drop(guard);
                if interrupt {
                    self.settle_queued(index).await;
                }
            }
        }
    }

    #[cfg(feature = "monty")]
    async fn remove_or_settle_monty_slot(&mut self, index: usize, queued: &Queued) {
        if matches!(queued, Queued::Replace(_)) {
            self.settle_queued(index).await;
        } else {
            self.slots.remove(index);
        }
    }

    #[cfg(feature = "monty")]
    fn forget_repl(&mut self, index: usize) {
        if let Some(slot) = self.slots.get(index) {
            self.coord.drop_repl(&slot.schedule.spec.name);
        }
    }

    #[cfg(feature = "monty")]
    async fn settle_queued(&mut self, index: usize) {
        let Some(slot) = self.slots.get_mut(index) else {
            return;
        };
        let queued = std::mem::replace(&mut slot.queued, Queued::None);
        match queued {
            Queued::Replace(schedule) => {
                let schedule = *schedule;
                self.slots.remove(index);
                if !self.stop_requested()
                    && let Some(slot) = self.new_slot(schedule).await
                {
                    self.slots.push(slot);
                }
            }
            Queued::None | Queued::Disable | Queued::Delete => {
                self.slots.remove(index);
            }
        }
    }
}

pub(super) enum Finished {
    Report(Result<Report, JoinError>),
    #[cfg(feature = "monty")]
    Monty(Result<crate::monty_run::FeedDone, JoinError>),
}

/// Cancels a removed slot and retains its handle until cancellation completes.
pub(super) async fn cancel_slot_run(slot: &mut Slot) {
    if let Some(run) = slot.run.take() {
        let _ = await_aborted(run).await;
    }
}

/// Aborts a cooperative run and reads `TimedOut` from that cancellation.
pub(super) async fn await_aborted(mut run: InFlight) -> Result<Report, JoinError> {
    run.abort_if_cooperative();
    match run.handle.take() {
        Some(RunHandle::Abortable(mut handle)) => match (&mut handle).await {
            Err(error) if error.is_cancelled() => Ok(Report::Ran(RunOutcome::TimedOut)),
            other => other,
        },
        _ => Ok(Report::Ran(RunOutcome::TimedOut)),
    }
}

/// Resolves when any slot's run finishes. The feed guard is taken out so the
/// caller can drop it after the outcome write.
pub(super) async fn finished(slots: &mut [Slot]) -> (usize, Finished, Option<MontyFeedGuard>) {
    poll_fn(|context| {
        for (index, slot) in slots.iter_mut().enumerate() {
            let Some(run) = slot.run.as_mut() else {
                continue;
            };
            let ready = match run.handle.as_mut() {
                Some(RunHandle::Abortable(handle)) => match Pin::new(handle).poll(context) {
                    Poll::Ready(result) => Some(Finished::Report(result)),
                    Poll::Pending => None,
                },
                #[cfg(feature = "monty")]
                Some(RunHandle::Monty(handle)) => match Pin::new(handle).poll(context) {
                    Poll::Ready(result) => Some(Finished::Monty(result)),
                    Poll::Pending => None,
                },
                None => None,
            };
            if let Some(finished) = ready {
                let guard = run.guard.take();
                return Poll::Ready((index, finished, guard));
            }
        }
        Poll::Pending
    })
    .await
}

pub(super) fn panic_message(error: JoinError) -> String {
    let payload = error.into_panic();
    payload
        .downcast_ref::<&str>()
        .map(|message| (*message).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic".to_owned())
}

/// Typed worker-origin failures keep the persisted consumer format in one place.
pub(super) enum WorkerFailure {
    TargetResolve,
    JobJoin,
}
impl WorkerFailure {
    pub(super) fn outcome(self, detail: impl std::fmt::Display) -> RunOutcome {
        let (code, recovery) = match self {
            Self::TargetResolve => (
                "TARGET_RESOLVE_FAILED",
                "fix hook target configuration and retry",
            ),
            Self::JobJoin => ("JOB_JOIN_FAILED", "fix the job panic and retry"),
        };
        RunOutcome::Failed(format!("{code}: {detail}; {recovery}"))
    }
}

/// Fixed event origins: application prose is never used to choose a diagnostic.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Event(EventRow);

impl Event {
    pub(crate) const fn new(row: EventRow) -> Self {
        Self(row)
    }
}

/// Constructs the fixed origin row without owning or invoking a logger.
pub(crate) fn event_record(
    service: sc_observability_types::ServiceName,
    event: Event,
    schedule: Option<&Schedule>,
    fields: serde_json::Value,
) -> Option<sc_observability_types::LogEvent> {
    event_row(
        service,
        event.0,
        schedule,
        fields,
        "Resolve the job or store failure and retry.",
    )
}

pub(crate) type EventRow = (
    &'static str,
    &'static str,
    sc_observability_types::Level,
    Option<&'static str>,
    Option<&'static str>,
);
/// Constructs a terminal row without changing persistence or emitting it.
pub(crate) fn terminal_event(
    service: sc_observability_types::ServiceName,
    event: Event,
    schedule: &Schedule,
    outcome: &RunOutcome,
) -> Option<sc_observability_types::LogEvent> {
    use sc_observability_types::Level;
    let (level, label, code, fields) = match outcome {
        RunOutcome::Ok => (Level::Info, "success", None, serde_json::json!({})),
        RunOutcome::Refused(reason) => (
            Level::Info,
            "refused",
            None,
            serde_json::json!({"reason": reason}),
        ),
        RunOutcome::Failed(error) => (
            Level::Error,
            "failed",
            Some("JOB_FAILED"),
            serde_json::json!({"error": error}),
        ),
        RunOutcome::TimedOut => (
            Level::Warn,
            "timeout",
            Some("RUN_TIMEOUT"),
            serde_json::json!({"deadline_remaining_ms": 0}),
        ),
    };
    let (target, action, _, _, _) = event.0;
    event_row(
        service,
        (target, action, level, Some(label), code),
        Some(schedule),
        fields,
        "Resolve the job or store failure and retry.",
    )
}

#[cfg(test)]
#[path = "event_contract_tests.rs"]
mod event_contract_tests;
