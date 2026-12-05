//! Worker store scopes and persistence reconciliation policy.
use super::*;

impl<C: Clock + 'static> Worker<C> {
    pub(super) async fn store_call<T, F, Fut>(&self, operation: F) -> Result<T, CronError>
    where
        T: Send + 'static,
        F: FnOnce(
                Arc<dyn crate::async_store::AsyncStore>,
                Option<crate::StoreOperationContext>,
            ) -> Fut
            + Send
            + 'static,
        Fut: std::future::Future<Output = Result<T, CronError>> + Send + 'static,
    {
        let store = Arc::clone(&self.store);
        if !self.cooperative {
            return operation(store, None).await;
        }
        let controller = &self.controller;
        let root = crate::StoreOperationContext::root(Arc::clone(controller));
        let context = if self.stopping { root.terminal() } else { root };
        if let Err(error) = context.check() {
            if context.cleanup {
                controller.record_cleanup(crate::TransactionOutcome {
                    admission: crate::CommitAdmission::NotAttempted,
                    persistence: crate::PersistenceOutcome::NoMutationAttempted,
                    completed_after_cutoff: true,
                });
            }
            return Err(error);
        }
        let guard = controller.register(context.cleanup, context.external_deadline(), false)?;
        controller
            .run(guard, async move { operation(store, Some(context)).await })
            .await
    }

    pub(super) fn persistence_requires_reconciliation(&self, error: &CronError) -> bool {
        self.cooperative
            && matches!(error, CronError::Store(error) if error.kind() == crate::StoreErrorKind::Indeterminate || error.transaction_outcome().is_some_and(|outcome| matches!(outcome.persistence, crate::PersistenceOutcome::Committed | crate::PersistenceOutcome::Indeterminate)))
    }
}
