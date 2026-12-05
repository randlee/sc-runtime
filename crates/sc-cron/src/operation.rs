//! Shared admission and physical completion ownership for cooperative work.
use crate::{CronError, ShutdownBudget, ShutdownStatus};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
tokio::task_local! { pub(crate) static PHYSICAL: Arc<PhysicalGuard>; }
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::JoinSet;

type PhysicalJob = Pin<Box<dyn Future<Output = ()> + Send + 'static>>;

struct PhysicalExecutor {
    sender: mpsc::UnboundedSender<PhysicalJob>,
}

struct State {
    budget: Option<ShutdownBudget>,
    cancelled: bool,
    started: bool,
    capacity: u32,
    commands: u32,
    active: usize,
    interrupts: Vec<(Arc<rusqlite::InterruptHandle>, bool)>,
    cleanup: Option<crate::TransactionOutcome>,
    ordinary_completed: Option<Instant>,
    cleanup_completed: Option<Instant>,
    worker_finished: bool,
}

pub(crate) struct Controller {
    state: Arc<Mutex<State>>,
    pub(crate) changed: Arc<Notify>,
    executor: Mutex<Option<PhysicalExecutor>>,
    status: watch::Sender<ShutdownStatus>,
    runtime: Mutex<Option<tokio::runtime::Handle>>,
    #[cfg(test)]
    pub(crate) timer_armed: Notify,
    // Test-only causal witnesses; these do not change admission or shutdown.
    #[cfg(test)]
    pub(crate) cleanup_admitted: Notify,
    #[cfg(test)]
    pub(crate) worker_completed: Notify,
    #[cfg(test)]
    pub(crate) ordinary_admitted: Notify,
}
impl std::fmt::Debug for Controller {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Controller")
            .field("active", &self.lock().active)
            .finish_non_exhaustive()
    }
}
impl Controller {
    pub(crate) fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                budget: None,
                cancelled: false,
                started: false,
                capacity: 64,
                commands: 0,
                active: 0,
                interrupts: Vec::new(),
                cleanup: None,
                ordinary_completed: None,
                cleanup_completed: None,
                worker_finished: false,
            })),
            changed: Arc::new(Notify::new()),
            executor: Mutex::new(None),
            status: watch::channel(ShutdownStatus::Running).0,
            runtime: Mutex::new(None),
            #[cfg(test)]
            timer_armed: Notify::new(),
            #[cfg(test)]
            cleanup_admitted: Notify::new(),
            #[cfg(test)]
            worker_completed: Notify::new(),
            #[cfg(test)]
            ordinary_admitted: Notify::new(),
        }
    }
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    fn physical_executor(&self) -> Result<mpsc::UnboundedSender<PhysicalJob>, CronError> {
        let mut executor = self
            .executor
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if executor.is_none() {
            let (sender, mut receiver) = mpsc::unbounded_channel::<PhysicalJob>();
            let (ready, started) = std::sync::mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("sc-cron-physical".into())
                .spawn(move || {
                    match tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    {
                        Ok(runtime) => {
                            let _ = ready.send(Ok(()));
                            runtime.block_on(async move {
                                let mut tasks = JoinSet::new();
                                loop {
                                    tokio::select! {
                                        job = receiver.recv() => match job {
                                            Some(job) => { tasks.spawn(job); }
                                            None => break,
                                        },
                                        Some(_) = tasks.join_next(), if !tasks.is_empty() => {}
                                    }
                                }
                                while tasks.join_next().await.is_some() {}
                            });
                        }
                        Err(error) => {
                            let _ = ready.send(Err(error));
                        }
                    }
                })
                .map_err(|error| {
                    crate::StoreError::new(
                        crate::StoreErrorKind::Unavailable,
                        "physical_executor_unavailable",
                    )
                    .with_source(error)
                })?;
            match started.recv() {
                Ok(Ok(())) => *executor = Some(PhysicalExecutor { sender }),
                Ok(Err(error)) => {
                    return Err(crate::StoreError::new(
                        crate::StoreErrorKind::Unavailable,
                        "physical_executor_unavailable",
                    )
                    .with_source(error)
                    .into());
                }
                Err(error) => {
                    return Err(crate::StoreError::new(
                        crate::StoreErrorKind::Unavailable,
                        "physical_executor_unavailable",
                    )
                    .with_source(error)
                    .into());
                }
            }
        }
        Ok(executor.as_ref().unwrap().sender.clone())
    }
    pub(crate) fn bind_runtime(&self, runtime: tokio::runtime::Handle) {
        *self
            .runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(runtime);
    }
    pub(crate) fn configure(&self, capacity: u32) -> Result<(), CronError> {
        let mut state = self.lock();
        if !(1..=65536).contains(&capacity) || state.started {
            return Err(CronError::InvalidSpec(
                "command capacity must be 1..=65536 and configured before first operation".into(),
            ));
        }
        state.capacity = capacity;
        Ok(())
    }
    pub(crate) fn mark_started(&self) {
        self.lock().started = true;
    }
    pub(crate) fn stopping(&self) -> bool {
        self.lock().budget.is_some()
    }
    pub(crate) fn cancelled(&self, cleanup: bool) -> bool {
        let state = self.lock();
        !cleanup && state.cancelled
    }
    pub(crate) fn cutoff(&self, cleanup: bool) -> Option<Instant> {
        self.lock()
            .budget
            .map(|b| if cleanup { b.cleanup } else { b.grace })
    }
    pub(crate) fn budget(&self) -> Option<ShutdownBudget> {
        self.lock().budget
    }
    pub(crate) fn subscribe(&self) -> watch::Receiver<ShutdownStatus> {
        self.status.subscribe()
    }
    pub(crate) fn status(&self, status: ShutdownStatus) {
        fn rank(status: ShutdownStatus) -> u8 {
            match status {
                ShutdownStatus::Running => 0,
                ShutdownStatus::Draining => 1,
                ShutdownStatus::CleaningUp => 2,
                ShutdownStatus::DeadlineExceeded => 3,
                ShutdownStatus::Joined => 4,
            }
        }
        self.status.send_if_modified(|current| {
            if rank(status) > rank(*current) {
                *current = status;
                true
            } else {
                false
            }
        });
    }
    pub(crate) fn stop(self: &Arc<Self>, budget: ShutdownBudget) -> Result<(), CronError> {
        ShutdownBudget::new(budget.grace, budget.cleanup)?;
        {
            let mut state = self.lock();
            if let Some(old) = state.budget {
                state.cancelled = true;
                state.budget = Some(ShutdownBudget {
                    grace: old.grace.min(budget.grace).min(Instant::now()),
                    cleanup: old.cleanup.min(budget.cleanup),
                });
            } else {
                state.budget = Some(budget);
            }
            self.status(ShutdownStatus::Draining);
        }
        self.changed.notify_waiters();
        self.interrupt_if_expired();
        let owner = Arc::clone(self);
        let runtime = self
            .runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(runtime) = runtime {
            runtime.spawn(async move {
                let mut lifecycle = owner.subscribe();
                loop {
                    if *lifecycle.borrow() == ShutdownStatus::Joined {
                        return;
                    }
                    let Some(budget) = owner.budget() else {
                        return;
                    };
                    let now = tokio::time::Instant::now().into_std();
                    owner.interrupt_if_expired_at(now);
                    let cutoff = if now < budget.grace {
                        budget.grace
                    } else if now < budget.cleanup {
                        budget.cleanup
                    } else {
                        return;
                    };
                    #[cfg(test)]
                    owner.timer_armed.notify_one();
                    tokio::select! {
                        _ = tokio::time::timeout_at(cutoff.into(), std::future::pending::<()>()) => {},
                        _ = lifecycle.changed() => {}
                    }
                }
            });
        }
        Ok(())
    }
    fn interrupt_if_expired(&self) {
        self.interrupt_if_expired_at(Instant::now());
    }
    fn interrupt_if_expired_at(&self, now: Instant) {
        let handles = {
            let state = self.lock();
            if state.worker_finished && state.active == 0 {
                // A native completion can beat this timer after the cutoff. Preserve
                // the physical evidence instead of making status depend on poll order.
                let missed = state.budget.is_some_and(|budget| {
                    state
                        .ordinary_completed
                        .is_some_and(|at| at >= budget.grace)
                        || state
                            .cleanup_completed
                            .is_some_and(|at| at >= budget.cleanup)
                });
                if missed {
                    self.status(ShutdownStatus::DeadlineExceeded);
                }
                return;
            }
            if !state.cancelled && state.budget.is_none_or(|b| now < b.grace) {
                return;
            }
            state
                .interrupts
                .iter()
                .filter(|(_, cleanup)| {
                    if *cleanup {
                        state.budget.is_some_and(|b| now >= b.cleanup)
                    } else {
                        state.cancelled || state.budget.is_some_and(|b| now >= b.grace)
                    }
                })
                .map(|(handle, _)| Arc::clone(handle))
                .collect::<Vec<_>>()
        };
        self.status(ShutdownStatus::DeadlineExceeded);
        for handle in handles {
            handle.interrupt();
        }
        self.changed.notify_waiters();
    }
    /// Drives the existing expiry callback without advancing time over native I/O.
    #[cfg(test)]
    pub(crate) fn expire_at(&self, now: Instant) {
        self.interrupt_if_expired_at(now);
    }
    pub(crate) fn cancel(self: &Arc<Self>) {
        let now = Instant::now();
        let _ = self.stop(ShutdownBudget {
            grace: now,
            cleanup: now,
        });
        self.lock().cancelled = true;
        self.interrupt_if_expired();
    }
    pub(crate) fn register(
        self: &Arc<Self>,
        cleanup: bool,
        external: Option<Instant>,
        command: bool,
    ) -> Result<PhysicalGuard, CronError> {
        let mut state = self.lock();
        if external.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(crate::error::deadline_exceeded());
        }
        if state.budget.is_some() && !cleanup {
            return Err(refusal(
                crate::StoreErrorKind::Unavailable,
                crate::error::StoreErrorReason::Stopping,
            ));
        }
        if cleanup
            && state
                .budget
                .is_some_and(|budget| Instant::now() >= budget.cleanup)
        {
            return Err(crate::error::deadline_exceeded());
        }
        if command && state.commands >= state.capacity {
            return Err(refusal(
                crate::StoreErrorKind::CapacityExhausted,
                crate::error::StoreErrorReason::CommandCapacityExhausted,
            ));
        }
        state.started = true;
        state.active += 1;
        if command {
            state.commands += 1;
        }
        #[cfg(test)]
        if cleanup {
            self.cleanup_admitted.notify_one();
        }
        #[cfg(test)]
        if !cleanup {
            self.ordinary_admitted.notify_one();
        }
        Ok(PhysicalGuard {
            state: Arc::clone(&self.state),
            changed: Arc::clone(&self.changed),
            command,
            cleanup,
        })
    }
    /// Serializes final admission with stop/shortening, without holding across native COMMIT.
    pub(crate) fn admit_commit(&self, cleanup: bool, external: Option<Instant>) -> bool {
        let state = self.lock();
        let cutoff = state
            .budget
            .map(|b| if cleanup { b.cleanup } else { b.grace });
        if !cleanup && state.cancelled {
            return false;
        }
        if cutoff
            .into_iter()
            .chain(external)
            .any(|cutoff| Instant::now() >= cutoff)
        {
            return false;
        }
        // Local deadlines and foreign parents are checked before taking this controller lock.
        true
    }
    pub(crate) fn admit_launch(&self) -> bool {
        self.lock().budget.is_none()
    }
    pub(crate) fn record_cleanup(&self, outcome: crate::TransactionOutcome) {
        let mut state = self.lock();
        if outcome.persistence != crate::PersistenceOutcome::NoMutationAttempted
            || outcome.completed_after_cutoff
        {
            let mut observed = outcome;
            if let Some(previous) = state.cleanup {
                observed.completed_after_cutoff |= previous.completed_after_cutoff;
                if previous.persistence == crate::PersistenceOutcome::Indeterminate
                    || observed.persistence == crate::PersistenceOutcome::NoMutationAttempted
                {
                    observed.admission = previous.admission;
                    observed.persistence = previous.persistence;
                }
            }
            state.cleanup = Some(observed);
        }
    }
    pub(crate) fn note_ordinary_completion(&self) {
        self.lock().ordinary_completed = Some(Instant::now());
    }
    pub(crate) fn worker_finished(&self) {
        self.lock().worker_finished = true;
        self.changed.notify_waiters();
        #[cfg(test)]
        self.worker_completed.notify_one();
    }
    pub(crate) fn completion_times(&self) -> (Option<Instant>, Option<Instant>) {
        let state = self.lock();
        (state.ordinary_completed, state.cleanup_completed)
    }
    pub(crate) fn cleanup_outcome(&self) -> Option<crate::TransactionOutcome> {
        self.lock().cleanup
    }
    #[cfg(feature = "blocking")]
    pub(crate) fn add_interrupt(&self, handle: Arc<rusqlite::InterruptHandle>, cleanup: bool) {
        self.lock().interrupts.push((handle, cleanup));
        self.interrupt_if_expired();
    }
    #[cfg(feature = "blocking")]
    pub(crate) fn remove_interrupt(&self, handle: &Arc<rusqlite::InterruptHandle>) {
        self.lock()
            .interrupts
            .retain(|(item, _)| !Arc::ptr_eq(item, handle));
    }
    pub(crate) fn has_active_work(&self) -> bool {
        self.lock().active != 0
    }
    #[cfg(test)]
    pub(crate) fn counts(&self) -> (usize, u32) {
        let state = self.lock();
        (state.active, state.commands)
    }
    pub(crate) async fn run<T: Send + 'static>(
        &self,
        guard: PhysicalGuard,
        operation: impl std::future::Future<Output = Result<T, CronError>> + Send + 'static,
    ) -> Result<T, CronError> {
        let executor = self.physical_executor()?;
        let (send, receive) = tokio::sync::oneshot::channel();
        let job = Box::pin(async move {
            let result = PHYSICAL.scope(Arc::new(guard), operation).await;
            let _ = send.send(result);
        });
        executor.send(job).map_err(|_| {
            crate::CronError::from(crate::StoreError::new(
                crate::StoreErrorKind::Unavailable,
                "physical_executor_unavailable",
            ))
        })?;
        receive.await.map_err(|_| {
            crate::StoreError::new(
                crate::StoreErrorKind::Indeterminate,
                "operation_persistence_indeterminate",
            )
        })?
    }
    pub(crate) async fn join(&self) {
        loop {
            let notified = self.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.lock().active == 0 {
                return;
            }
            notified.await;
        }
    }
}

pub(crate) struct PhysicalGuard {
    state: Arc<Mutex<State>>,
    changed: Arc<Notify>,
    command: bool,
    cleanup: bool,
}
impl Drop for PhysicalGuard {
    fn drop(&mut self) {
        {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.active -= 1;
            if self.cleanup {
                state.cleanup_completed = Some(Instant::now());
            } else {
                state.ordinary_completed = Some(Instant::now());
            }
            if self.command {
                state.commands -= 1;
            }
        }
        self.changed.notify_waiters();
    }
}

fn refusal(kind: crate::StoreErrorKind, reason: crate::error::StoreErrorReason) -> CronError {
    crate::StoreError::for_reason(kind, reason)
        .with_transaction_outcome(crate::TransactionOutcome {
            admission: crate::CommitAdmission::NotAttempted,
            persistence: crate::PersistenceOutcome::NoMutationAttempted,
            completed_after_cutoff: false,
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn full_command_intake_has_a_typed_capacity_refusal() {
        let controller = Arc::new(Controller::new());
        controller.configure(1).unwrap();
        let _owned = controller.register(false, None, true).unwrap();
        let error = controller.register(false, None, true).err().unwrap();
        assert_eq!(error.code(), "STORE_FAILED");
        let CronError::Store(error) = error else {
            panic!("expected store refusal");
        };
        assert_eq!(error.kind(), crate::StoreErrorKind::CapacityExhausted);
        assert_eq!(error.kind().as_str(), "capacity_exhausted");
        assert_eq!(error.context(), "command_capacity_exhausted");
        assert_eq!(error.recovery(), error.kind().recovery());
        assert_eq!(
            error.transaction_outcome().unwrap().persistence,
            crate::PersistenceOutcome::NoMutationAttempted
        );
    }

    #[test]
    fn stop_twice_clamps_grace_to_the_real_now() {
        let controller = Arc::new(Controller::new());
        let now = Instant::now();
        let past = now - Duration::from_secs(1);
        controller
            .stop(ShutdownBudget::new(now, now).unwrap())
            .unwrap();
        controller
            .stop(ShutdownBudget::new(past, now).unwrap())
            .unwrap();
        let budget = controller.budget().unwrap();
        assert!(budget.grace() <= Instant::now());
        assert_eq!(budget.grace(), past);
        controller.interrupt_if_expired_at(now);
        assert!(controller.cancelled(false));
    }

    #[tokio::test(start_paused = true)]
    async fn stop_timer_publishes_expiry_on_the_runtime_clock() {
        let controller = Arc::new(Controller::new());
        controller.bind_runtime(tokio::runtime::Handle::current());
        let _owned = controller.register(false, None, false).unwrap();
        let mut status = controller.subscribe();
        let now = tokio::time::Instant::now();
        controller
            .stop(
                ShutdownBudget::new(
                    (now + Duration::from_secs(10)).into_std(),
                    (now + Duration::from_secs(20)).into_std(),
                )
                .unwrap(),
            )
            .unwrap();
        let reached = tokio::time::timeout(crate::ManualClock::HANG_GUARD, async {
            controller.timer_armed.notified().await;
            assert_eq!(*status.borrow(), ShutdownStatus::Draining);
            tokio::time::advance(Duration::from_secs(10)).await;
            status
                .wait_for(|state| *state == ShutdownStatus::DeadlineExceeded)
                .await
                .map(|_| ())
        })
        .await;
        assert!(
            matches!(reached, Ok(Ok(()))),
            "expiry did not publish: {:?}",
            *status.borrow()
        );
    }
}
