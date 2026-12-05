//! Native cooperative command admission and independently controlled physical shutdown.
use super::*;

impl<S: Send + Sync + 'static, C: Clock + 'static, J: JitterSource + 'static> Scheduler<S, C, J> {
    /// Sets the finite shared command intake bound before any work starts.
    ///
    /// # Errors
    /// Rejects values outside 1..=65536 or configuration after work starts.
    pub fn with_command_capacity(self, capacity: u32) -> Result<Self, CronError> {
        self.core.controller.configure(capacity)?;
        Ok(self)
    }

    /// Starts a schedule through bounded, physically owned cooperative admission.
    ///
    /// # Errors
    /// Rejects unsupported stores, stopped/expired scopes and full intake before submission.
    pub async fn start_with_context(
        &self,
        spec: ScheduleSpec,
        context: crate::StoreOperationContext,
    ) -> Result<Schedule, CronError> {
        let core = Arc::clone(&self.core);
        self.command(context, move |context| async move {
            core.start_scoped(spec, Some(context)).await
        })
        .await
    }

    /// Ends the exact generation and returns its terminal row.
    ///
    /// # Errors
    /// Returns fencing, admission or provider errors without replaying the mutation.
    pub async fn stop_with_context(
        &self,
        id: ScheduleId,
        generation: Generation,
        reason: String,
        context: crate::StoreOperationContext,
    ) -> Result<Schedule, CronError> {
        let core = Arc::clone(&self.core);
        self.command(context, move |context| async move {
            let mut row = crate::async_store::get_scoped(&core.store, id, Some(&context))
                .await?
                .filter(|row| row.generation == generation && row.is_active())
                .ok_or(CronError::Fenced { id, generation })?;
            let at = core
                .stop_scoped(id, generation, &reason, Some(context))
                .await?;
            row.ended_at = Some(at);
            row.stop_reason = Some(reason);
            row.next_run_at = None;
            Ok(row)
        })
        .await
    }

    /// Queries active, ended or all rows with bounded id continuation.
    ///
    /// # Errors
    /// Returns invalid query, admission or provider errors.
    pub async fn query_with_context(
        &self,
        query: crate::ScheduleQuery,
        context: crate::StoreOperationContext,
    ) -> Result<crate::SchedulePage, CronError> {
        let core = Arc::clone(&self.core);
        self.command(context, move |context| async move {
            crate::async_store::query_scoped(&core.store, &query, Some(&context)).await
        })
        .await
    }

    async fn command<T, F, Fut>(
        &self,
        context: crate::StoreOperationContext,
        operation: F,
    ) -> Result<T, CronError>
    where
        T: Send + 'static,
        F: FnOnce(crate::StoreOperationContext) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<T, CronError>> + Send + 'static,
    {
        if !self.core.store.cooperative() {
            return Err(crate::consumer_contract::unavailable(
                crate::error::StoreErrorReason::ContextUnsupported,
            ));
        }
        let context = context.bind(Arc::clone(&self.core.controller));
        context.check()?;
        let guard =
            self.core
                .controller
                .register(context.cleanup, context.external_deadline(), true)?;
        self.core.controller.run(guard, operation(context)).await
    }

    /// Starts a worker using the store's declared cooperative operation contract.
    ///
    /// # Errors
    /// Refuses legacy stores before spawning tasks or loading rows.
    pub fn spawn_worker_cooperative(&self, job: Arc<dyn Job>) -> Result<WorkerHandle, CronError> {
        if !self.core.store.cooperative() {
            return Err(crate::consumer_contract::unavailable(
                crate::error::StoreErrorReason::ContextUnsupported,
            ));
        }
        if self.core.controller.stopping() {
            return Err(crate::consumer_contract::unavailable(
                crate::error::StoreErrorReason::Stopping,
            ));
        }
        let runtime = current_runtime()?;
        self.claim_worker()?;
        Ok(self.spawn_claimed_worker(job, true, runtime))
    }
}

impl WorkerHandle {
    /// Returns stop control independent of the physical join owner.
    #[must_use]
    pub fn stop_control(&self) -> WorkerStopControl {
        WorkerStopControl {
            application_owned: false,
            controller: Arc::clone(&self.controller),
        }
    }

    /// Physically joins the worker and every admitted command closure.
    ///
    /// # Errors
    /// Reports a worker panic; arbitrary native code may prolong physical completion.
    pub async fn join_owned(mut self) -> Result<crate::ShutdownReport, CronError> {
        let joined = match self.task.take() {
            Some(task) => task.await.map_err(|error| {
                StoreError::new(StoreErrorKind::Other, "worker_join_failed").with_source(error)
            }),
            None => Ok(()),
        };
        self.shutdown.take();
        self.controller.join().await;
        joined?;
        let (ordinary_completed, cleanup_completed) = self.controller.completion_times();
        let cleanup_outcome = self.controller.cleanup_outcome();
        let budget = self.controller.budget();
        self.controller.status(crate::ShutdownStatus::Joined);
        Ok(crate::ShutdownReport {
            grace_exceeded: budget
                .is_some_and(|b| ordinary_completed.is_some_and(|at| at >= b.grace)),
            cleanup_exceeded: budget
                .is_some_and(|b| cleanup_completed.is_some_and(|at| at >= b.cleanup))
                || cleanup_outcome.is_some_and(|outcome| outcome.completed_after_cutoff),
            cleanup: cleanup_outcome.unwrap_or(crate::TransactionOutcome {
                admission: crate::CommitAdmission::NotAttempted,
                persistence: crate::PersistenceOutcome::NoMutationAttempted,
                completed_after_cutoff: false,
            }),
        })
    }
}

impl WorkerStopControl {
    /// Creates application-owned live cancellation/deadline control without a worker.
    ///
    /// The application owns admission, physical work, cleanup and joins in its
    /// custom CronOperations. This control only owns shared scope notification.
    /// The creating runtime must outlive those operations and their stop timer.
    ///
    /// # Errors
    /// Returns an unavailable error unless called inside the owning Tokio runtime.
    pub fn new() -> Result<Self, CronError> {
        let runtime = current_runtime()?;
        let controller = Arc::new(crate::operation::Controller::new());
        controller.bind_runtime(runtime);
        Ok(Self {
            controller,
            application_owned: true,
        })
    }

    /// Acknowledges physical completion by an application-owned provider.
    ///
    /// Call only after closing intake and joining all custom tasks, native calls
    /// and cleanup. Custom work is caller-owned; this method cannot join it.
    /// Controls obtained from a framework WorkerHandle reject this operation.
    ///
    /// # Errors
    /// Refuses framework-owned controls, live registered work or missing stop.
    pub fn finish_application_shutdown(&self) -> Result<(), CronError> {
        if !self.application_owned
            || !self.controller.stopping()
            || self.controller.has_active_work()
        {
            return Err(crate::consumer_contract::unavailable(
                crate::error::StoreErrorReason::CompletionOwnerRequired,
            ));
        }
        self.controller.cancel();
        self.controller.worker_finished();
        self.controller.status(crate::ShutdownStatus::Joined);
        Ok(())
    }
    /// Closes intake and shortens the live absolute shutdown cutoffs.
    ///
    /// # Errors
    /// Rejects cleanup cutoffs preceding grace.
    pub fn request_stop(&self, budget: crate::ShutdownBudget) -> Result<(), CronError> {
        self.controller.stop(budget)
    }
    /// Cancels ordinary work immediately without extending cleanup.
    pub fn cancel_now(&self) {
        self.controller.cancel();
    }
    /// Returns a live scope sharing this worker's controller.
    #[must_use]
    pub fn operation_context(&self) -> crate::StoreOperationContext {
        crate::StoreOperationContext::root(Arc::clone(&self.controller))
    }
    /// Subscribes to expiry independently of physical join.
    #[must_use]
    pub fn subscribe_status(&self) -> watch::Receiver<crate::ShutdownStatus> {
        self.controller.subscribe()
    }
}

impl<S: Send + Sync + 'static, C: Clock + 'static, J: JitterSource + 'static> crate::CronOperations
    for Scheduler<S, C, J>
{
    fn start(
        &self,
        context: crate::StoreOperationContext,
        spec: ScheduleSpec,
    ) -> crate::CronOperationFuture<'_, Schedule> {
        Box::pin(self.start_with_context(spec, context))
    }
    fn end(
        &self,
        context: crate::StoreOperationContext,
        request: crate::EndSchedule,
    ) -> crate::CronOperationFuture<'_, crate::EndedSchedule> {
        Box::pin(async move {
            let core = Arc::clone(&self.core);
            self.command(context, move |context| async move {
                let page = crate::async_store::query_scoped(
                    &core.store,
                    &crate::ScheduleQuery {
                        name: Some(request.name.clone()),
                        selection: crate::ScheduleSelection::Active,
                        limit: 1,
                        ..Default::default()
                    },
                    Some(&context),
                )
                .await?;
                let row = page
                    .items
                    .into_iter()
                    .next()
                    .ok_or(CronError::NotFound(request.name))?;
                core.stop_scoped(row.id, request.generation, &request.reason, Some(context))
                    .await?;
                Ok(crate::EndedSchedule {
                    id: row.id,
                    generation: request.generation,
                })
            })
            .await
        })
    }
    fn query(
        &self,
        context: crate::StoreOperationContext,
        query: crate::ScheduleQuery,
    ) -> crate::CronOperationFuture<'_, crate::SchedulePage> {
        Box::pin(self.query_with_context(query, context))
    }
}

fn current_runtime() -> Result<tokio::runtime::Handle, CronError> {
    tokio::runtime::Handle::try_current().map_err(|_| {
        crate::consumer_contract::unavailable(
            crate::error::StoreErrorReason::WorkerRuntimeUnavailable,
        )
    })
}
