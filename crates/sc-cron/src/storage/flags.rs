//! Atomic enable and disable operations by schedule name.
use super::adapter::{CronStorage, Value, unbox};
use super::create::load_flags;
use crate::{CronError, ScheduleName};
use sc_storage::{TransactionMode, TransactionSpec};

impl CronStorage {
    /// Changes the enabled flag of one active schedule.
    ///
    /// # Errors
    /// Returns a storage failure.
    pub async fn set_enabled(&self, name: &ScheduleName, enabled: bool) -> Result<bool, CronError> {
        self.set_enabled_many(&[(name.clone(), enabled)]).await
    }

    /// Changes all flags together, or none when a name is not active.
    ///
    /// # Errors
    /// Returns a storage failure.
    pub async fn set_enabled_many(
        &self,
        flags: &[(ScheduleName, bool)],
    ) -> Result<bool, CronError> {
        self.set_enabled_many_scoped(flags, None).await
    }

    pub(crate) async fn set_enabled_many_scoped(
        &self,
        flags: &[(ScheduleName, bool)],
        context: Option<crate::StoreOperationContext>,
    ) -> Result<bool, CronError> {
        let flags = flags.to_vec();
        let mutated = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let spec = TransactionSpec::new("cron set enabled", TransactionMode::ReadWrite);
        let value = self
            .mutate(&spec, context, std::sync::Arc::clone(&mutated), &mut |tx| {
                let flags = flags.clone();
                let mutated = std::sync::Arc::clone(&mutated);
                Box::pin(async move {
                    let Some(rows) = load_flags(tx, &flags).await? else {
                        return Ok(Box::new(false) as Value);
                    };
                    for row in rows {
                        mutated.store(true, std::sync::atomic::Ordering::Release);
                        tx.write(&row).await?;
                    }
                    Ok(Box::new(true) as Value)
                })
            })
            .await?;
        unbox(value)
    }
}
