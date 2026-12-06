//! In-flight worker run management, including the optional Monty feed lifecycle.

use crate::constants as events;
#[cfg(feature = "monty")]
use crate::constants::CODE_FEED_JOIN_FAILED;
#[cfg(feature = "monty")]
use crate::constants::FEED_JOIN_RECOVERY;
use crate::events::{Event, event_row};

use std::future::poll_fn;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::task::Poll;
use std::time::Instant;

use tokio::task::JoinError;

use super::*;

#[cfg(feature = "monty")]
fn reused_environment(
    phase: crate::HookEvent,
    session: Option<&crate::monty_run::MontySession>,
) -> Option<Arc<crate::environment::EnvironmentSnapshot>> {
    if phase == crate::HookEvent::Tick {
        session.map(|s| Arc::clone(&s.environment))
    } else {
        None
    }
}

#[cfg(feature = "monty")]
async fn feed_environment<C: Clock>(
    snapshot: Option<Arc<crate::environment::EnvironmentSnapshot>>,
    host: &crate::HookEnvironmentHost,
    clock: &C,
    schedule: &Schedule,
    deadline: Instant,
) -> Result<Arc<crate::environment::EnvironmentSnapshot>, crate::monty_run::FeedDone> {
    match snapshot {
        Some(environment) => Ok(environment),
        None => host
            .snapshot(clock, schedule, deadline)
            .await
            .map_err(|outcome| crate::monty_run::FeedDone {
                session: None,
                result: crate::monty_run::FeedResult::Outcome(outcome),
            }),
    }
}

impl<C> Worker<C>
where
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
        let mut lifecycle = self.controller.subscribe();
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
            if let Some(budget) = self.controller.budget() {
                self.handle_deadline = Some(budget.grace.into());
            }
            let shutdown_at = self.handle_deadline.filter(|_| !siblings_aborted);
            let clock = Arc::clone(&self.clock);
            tokio::select! {
                biased;
                _ = lifecycle.changed() => {}
                (index, finished, guard) = finished(&mut self.slots) => {
                    self.on_finished(index, finished, guard).await;
                }
                () = clock.sleep_until_monotonic(nearest.unwrap_or_else(|| clock.monotonic_now())), if nearest.is_some() => {
                    self.abort_abortable(Some(self.clock.monotonic_now())).await;
                }
                () = async {
                    if let Some(deadline) = shutdown_at {
                        let _ = tokio::time::timeout_at(deadline, std::future::pending::<()>()).await;
                    }
                }, if shutdown_at.is_some() => {
                    siblings_aborted = true;
                    if monty_busy {
                        #[cfg(test)]
                        self.coord.note_shutdown_deadline();
                        self.abort_abortable(None).await;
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
        self.controller.note_ordinary_completion();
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

    pub(super) async fn abort_abortable(&mut self, cutoff: Option<Instant>) {
        let mut index = 0;
        while index < self.slots.len() {
            if !self.stopping && self.stop_requested() {
                return;
            }
            // Expiry observes time again after each join/write; shutdown uses
            // the fixed cutoff selected by drain.
            let cutoff = cutoff.map(|at| {
                if self.stopping {
                    at
                } else {
                    self.clock.monotonic_now()
                }
            });
            let Some(run) = self.slots[index]
                .run
                .take_if(|run| !run.is_monty() && cutoff.is_none_or(|c| run.deadline <= c))
            else {
                index += 1;
                continue;
            };
            let correlation = run.correlation.clone();
            crate::worker::log(
                &self.coord.logger,
                events::RUN_TIMED_OUT,
                Some(&self.slots[index].schedule),
                serde_json::json!({"deadline_remaining_ms": 0}),
                correlation.as_ref(),
            );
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
    pub(super) async fn launch_monty(&mut self, index: usize, correlation: RunCorrelation) {
        let name = self
            .slots
            .get(index)
            .map(|slot| slot.schedule.spec.name.clone());
        let session = name.as_ref().and_then(|name| self.coord.take_repl(name));
        let guard = MontyFeedGuard::enter(&self.coord);
        self.spawn_feed(index, crate::HookEvent::Stop, session, guard, correlation)
            .await;
    }

    #[cfg(feature = "monty")]
    async fn spawn_feed(
        &mut self,
        index: usize,
        phase: crate::HookEvent,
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
        let deadline = if phase == crate::HookEvent::Tick {
            Some(session.as_ref().map_or(monotonic, |s| s.deadline))
        } else {
            schedule.deadline(monotonic)
        };
        let Some(deadline) = deadline else {
            drop(guard);
            self.controller.note_ordinary_completion();
            self.record(&schedule, super::deadline_overflow(), correlation)
                .await;
            return;
        };
        let snapshot = reused_environment(phase, session.as_ref());
        let environment_host = Arc::clone(&self.environment);
        let hosts = Arc::clone(&self.hosts);
        let logger = Arc::clone(&self.coord.logger);
        let feed_correlation = correlation.clone();
        let handle = tokio::spawn(async move {
            let environment = match feed_environment(
                snapshot,
                &environment_host,
                clock.as_ref(),
                &schedule,
                deadline,
            )
            .await
            {
                Ok(environment) => environment,
                Err(done) => return done,
            };
            crate::monty_run::drive_feed(
                clock,
                crate::monty_run::FeedLaunch::for_schedule(
                    &schedule,
                    phase,
                    session,
                    source,
                    deadline,
                    crate::monty_run::FeedEnv {
                        hosts,
                        environment,
                        logger,
                        correlation: feed_correlation,
                    },
                ),
            )
            .await
        });
        self.install_feed(
            index,
            RunHandle::Monty(handle),
            deadline,
            guard,
            phase == crate::HookEvent::Stop,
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
            crate::worker::log(
                &self.coord.logger,
                events::RUN_LAUNCHED,
                Some(&slot.schedule),
                launched_fields(deadline, self.clock.monotonic_now()),
                correlation.as_ref(),
            );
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
                    crate::worker::log(
                        &self.coord.logger,
                        events::FEED_JOIN_FAILED,
                        Some(&schedule),
                        serde_json::json!({"error": message}),
                        correlation.as_ref(),
                    );
                    self.record(
                        &schedule,
                        failed_outcome(CODE_FEED_JOIN_FAILED, message, FEED_JOIN_RECOVERY),
                        correlation.clone(),
                    )
                    .await;
                }
                self.forget_repl(index);
                self.finish_failed_feed(index, correlation).await;
                drop(guard);
                None
            }
            Err(error) => {
                if let Some(slot) = self.slots.get(index) {
                    crate::worker::log(
                        &self.coord.logger,
                        events::SCHEDULE_CANCELLED,
                        Some(&slot.schedule),
                        serde_json::json!({"reason": &error.to_string()}),
                        correlation.as_ref(),
                    );
                }
                self.finish_failed_feed(index, correlation).await;
                drop(guard);
                None
            }
        }
    }

    #[cfg(feature = "monty")]
    async fn finish_failed_feed(&mut self, index: usize, correlation: RunCorrelation) {
        if self
            .slots
            .get(index)
            .is_some_and(|slot| !matches!(slot.queued, Queued::None))
        {
            self.settle_queued(index).await;
            return;
        }
        if !self.stop_requested()
            && let Some(schedule) = self.slots.get(index).map(|slot| slot.schedule.clone())
        {
            self.finish_exhausted(index, &schedule, correlation).await;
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
        use crate::monty_run::FeedResult;
        let Some(slot) = self.slots.get(index) else {
            drop(done.session);
            drop(guard);
            return;
        };
        let schedule = slot.schedule.clone();
        let queued = slot.queued.clone();
        let interrupt = self.stopping
            || !matches!(queued, Queued::None)
            || (matches!(&done.result, FeedResult::Continue)
                && (self.stop_requested() || !self.controller.admit_launch()));
        match done.result {
            FeedResult::Disable(reason) => {
                drop(done.session);
                self.disable(&schedule, &reason, correlation.clone()).await;
                drop(guard);
                self.remove_or_settle_monty_slot(index, &queued).await;
            }
            FeedResult::Delete(reason) => {
                drop(done.session);
                if self.end(&schedule, &reason, correlation.clone()).await == EndResult::Retry {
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
                    HookEvent::Tick,
                    done.session,
                    tick_guard,
                    correlation.clone(),
                )
                .await;
            }
            FeedResult::Outcome(outcome) => {
                let exhausted = !interrupt
                    && self
                        .slots
                        .get(index)
                        .is_some_and(|slot| slot.next.is_none());
                let keep = matches!(outcome, RunOutcome::Ok) && !interrupt && !exhausted;
                self.record(&schedule, outcome, correlation.clone()).await;
                if keep {
                    if let Some(session) = done.session {
                        self.coord.store_repl(schedule.spec.name.clone(), session);
                    }
                } else {
                    drop(self.coord.take_repl(&schedule.spec.name));
                    drop(done.session);
                }
                if exhausted {
                    self.finish_exhausted(index, &schedule, correlation).await;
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
            drop(self.coord.take_repl(&slot.schedule.spec.name));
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
    match run.handle.take() {
        Some(RunHandle::Abortable(mut handle)) => {
            handle.abort();
            match (&mut handle).await {
                Err(error) if error.is_cancelled() => Ok(Report::Ran(RunOutcome::TimedOut)),
                other => other,
            }
        }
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

/// Fixed consumer format for persisted driver failures.
pub(crate) fn failed_outcome(
    code: &'static str,
    detail: impl std::fmt::Display,
    recovery: &'static str,
) -> RunOutcome {
    RunOutcome::Failed {
        code: Some(code),
        message: detail.to_string(),
        recovery: Some(recovery),
    }
}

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
        crate::constants::DEFAULT_EVENT_RECOVERY,
    )
}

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
        RunOutcome::Failed {
            code,
            message,
            recovery,
        } => (
            Level::Error,
            "failed",
            Some("JOB_FAILED"),
            serde_json::json!({"error": crate::run_failure::detail(*code, message, *recovery)}),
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
        crate::constants::DEFAULT_EVENT_RECOVERY,
    )
}

#[cfg(test)]
#[path = "event_contract_tests.rs"]
mod event_contract_tests;
