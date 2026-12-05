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
        crate::async_store::scoped_call(
            Arc::clone(&self.store),
            Arc::clone(&self.controller),
            self.cooperative,
            self.stopping,
            operation,
        )
        .await
    }

    pub(super) fn persistence_requires_reconciliation(&self, error: &CronError) -> bool {
        crate::async_store::persistence_requires_reconciliation(self.cooperative, error)
    }
}
