//! Bounded schedule queries and corrupt-row reporting.
use super::CronRow;
use super::adapter::{CronStorage, Value, finish_read, storage_error, unbox};
use crate::{
    CronError, Schedule, SchedulePage, ScheduleQuery, StoreError, StoreErrorKind, store_core,
};
use sc_storage::{StorageError, StorageRow, StorageValue, TransactionMode, TransactionSpec};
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
        super::adapter::check_ready(&self.quarantined, context)?;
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
                        .read_where::<ScanRow>(&filter, &order, NonZeroU32::MAX)
                        .await?;
                    Ok(Box::new(rows) as Value)
                })
            })
            .await
            .map_err(storage_error)?;
        let rows: Vec<ScanRow> = unbox(result)?;
        Ok(decode_rows(rows, &self.warned, || {
            self.logger
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        }))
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
        super::adapter::check_ready(&self.quarantined, context)?;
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
        page(unbox(result)?, query)
    }
}

pub(crate) fn page(
    mut rows: Vec<CronRow>,
    query: &ScheduleQuery,
) -> Result<SchedulePage, CronError> {
    let more = rows.len() > query.limit as usize;
    if more {
        rows.pop();
    }
    let items = rows
        .into_iter()
        .map(store_core::schedule_from_row)
        .collect::<Result<_, _>>()?;
    Ok(store_core::schedule_page(items, more))
}

pub(crate) fn decode_rows(
    rows: Vec<ScanRow>,
    warned: &std::sync::Mutex<std::collections::HashSet<i64>>,
    logger: impl Fn() -> sc_command::observability::SharedCanonicalLog,
) -> Vec<Schedule> {
    let mut schedules = Vec::new();
    for row in rows {
        let id = row.0.first().and_then(|value| match value {
            StorageValue::Integer(id) => Some(*id),
            _ => None,
        });
        let name = row.0.get(2).and_then(|value| match value {
            StorageValue::Text(name) => Some(name.clone()),
            _ => None,
        });
        let decoded = CronRow::decode(row.0).map_err(|error| {
            CronError::from(
                StoreError::new(StoreErrorKind::Corrupt, "corrupt schedule row").with_source(error),
            )
        });
        let schedule = decoded.and_then(store_core::schedule_from_row);
        match schedule {
            Ok(schedule) => schedules.push(schedule),
            Err(error) => store_core::warn_corrupt(warned, &logger, id, name.as_deref(), &error),
        }
    }
    schedules
}

/// Defers typed decoding until after the scan, so one malformed row is isolated.
pub(crate) struct ScanRow(Vec<StorageValue>);

impl StorageRow for ScanRow {
    const TABLE: &'static str = CronRow::TABLE;
    const COLUMNS: &'static [&'static str] = CronRow::COLUMNS;
    const KEY_COLUMNS: &'static [&'static str] = CronRow::KEY_COLUMNS;

    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(self.0.clone())
    }

    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        Ok(Self(values))
    }
}

