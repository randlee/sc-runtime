//! Atomic enable and disable operations by schedule name.
use super::CronRow;
use super::adapter::{CronStorage, Value};
use crate::{CronError, ScheduleName, StoreError, StoreErrorKind};
use sc_storage::{
    Condition, Filter, FilterOperator, Order, StorageValue, TransactionMode, TransactionSpec,
};
use std::num::NonZeroU32;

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
                    let mut rows = Vec::with_capacity(flags.len());
                    let order = Order::new::<CronRow>("id", false)?;
                    for (name, enabled) in flags {
                        let filter = Filter::new(vec![
                            Condition::new::<CronRow>(
                                "name",
                                FilterOperator::Eq,
                                vec![StorageValue::Text(name.as_str().into())],
                            )?,
                            Condition::is_null::<CronRow>("ended_at")?,
                        ])?;
                        let Some(mut row) = tx
                            .read_where::<CronRow>(&filter, &order, NonZeroU32::MIN)
                            .await?
                            .pop()
                        else {
                            return Ok(Box::new(false) as Value);
                        };
                        row.enabled = i64::from(enabled);
                        rows.push(row);
                    }
                    for row in rows {
                        mutated.store(true, std::sync::atomic::Ordering::Release);
                        tx.write(&row).await?;
                    }
                    Ok(Box::new(true) as Value)
                })
            })
            .await?;
        value.downcast::<bool>().map(|value| *value).map_err(|_| {
            StoreError::new(StoreErrorKind::Other, "transaction result type mismatch").into()
        })
    }
}
