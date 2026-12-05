//! Bounded schedule queries and corrupt-row reporting.
use super::CronRow;
use super::adapter::{CronStorage, Value, finish_read, storage_error};
use crate::{
    CronError, Schedule, SchedulePage, ScheduleQuery, StoreError, StoreErrorKind, store_core,
};
use sc_storage::{TransactionMode, TransactionSpec};
use std::num::NonZeroU32;

impl CronStorage {
    /// Lists active rows in creation order, skipping and reporting corrupt rows.
    ///
    /// # Errors
    /// Returns a storage failure.
    pub async fn list_active(&self) -> Result<Vec<Schedule>, CronError> {
        self.list_active_scoped(None).await
    }

    pub(crate) async fn list_active_scoped(
        &self,
        context: Option<&crate::StoreOperationContext>,
    ) -> Result<Vec<Schedule>, CronError> {
        self.check_ready(context)?;
        let result = self.list_active_inner().await;
        finish_read(context, result)
    }

    async fn list_active_inner(&self) -> Result<Vec<Schedule>, CronError> {
        let spec = TransactionSpec::new("cron list active", TransactionMode::ReadOnly);
        let result = self
            .adapter
            .transaction(&spec, &mut |tx| {
                Box::pin(async move {
                    let filter = store_core::active_filter()?;
                    let order = store_core::created_order()?;
                    let rows = tx
                        .read_where::<CronRow>(&filter, &order, NonZeroU32::MAX)
                        .await?;
                    Ok(Box::new(rows) as Value)
                })
            })
            .await
            .map_err(storage_error)?;
        let rows = *result.downcast::<Vec<CronRow>>().map_err(|_| {
            StoreError::new(StoreErrorKind::Other, "transaction result type mismatch")
        })?;
        let mut schedules = Vec::new();
        for row in rows {
            let id = Some(row.id);
            let name = Some(row.name.clone());
            match store_core::schedule_from_row(row) {
                Ok(schedule) => schedules.push(schedule),
                Err(error) => self.warn_corrupt(id, name.as_deref(), &error),
            }
        }
        Ok(schedules)
    }

    fn warn_corrupt(&self, id: Option<i64>, name: Option<&str>, error: &CronError) {
        if let Some(id) = id {
            let mut warned = self
                .warned
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !warned.insert(id) {
                return;
            }
        }
        let logger = self
            .logger
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let mut fields = serde_json::Map::new();
        fields.insert("error".into(), error.to_string().into());
        if let Some(id) = id {
            fields.insert("schedule_id".into(), id.into());
        }
        if let Some(name) = name {
            fields.insert("schedule_name".into(), name.into());
        }
        let event = crate::component_event(
            logger.service_name().clone(),
            "cron.store",
            "row.corrupt",
            sc_observability_types::Level::Warn,
            "failed",
            Some("CORRUPT_SCHEDULE_ROW"),
            fields,
        );
        crate::events::emit(&logger, event, None);
    }

    /// Reads one bounded page in ascending ID order.
    ///
    /// # Errors
    /// Returns an invalid query or storage failure.
    pub async fn query(&self, query: &ScheduleQuery) -> Result<SchedulePage, CronError> {
        self.query_scoped(query, None).await
    }

    pub(crate) async fn query_scoped(
        &self,
        query: &ScheduleQuery,
        context: Option<&crate::StoreOperationContext>,
    ) -> Result<SchedulePage, CronError> {
        self.check_ready(context)?;
        let limit = store_core::query_limit(query)?;
        let after = store_core::query_cursor(query)?;
        let filter = store_core::query_filter(query, after).map_err(storage_error)?;
        let order = store_core::id_order(false).map_err(storage_error)?;
        let spec = TransactionSpec::new("cron query", TransactionMode::ReadOnly);
        let result = self
            .adapter
            .transaction(&spec, &mut |tx| {
                let filter = filter.clone();
                let order = order.clone();
                Box::pin(async move {
                    tx.read_where::<CronRow>(&filter, &order, limit)
                        .await
                        .map(|rows| Box::new(rows) as Value)
                })
            })
            .await
            .map_err(storage_error);
        let result = finish_read(context, result)?;
        let mut rows = *result.downcast::<Vec<CronRow>>().map_err(|_| {
            StoreError::new(StoreErrorKind::Other, "transaction result type mismatch")
        })?;
        let more = rows.len() > query.limit as usize;
        if more {
            rows.pop();
        }
        let items: Vec<_> = rows
            .into_iter()
            .map(store_core::schedule_from_row)
            .collect::<Result<_, _>>()?;
        let next_after_id = if more {
            items.last().map(|row| row.id)
        } else {
            None
        };
        Ok(SchedulePage {
            items,
            next_after_id,
        })
    }
}
