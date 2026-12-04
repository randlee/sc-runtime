//! Bounded schedule queries and corrupt-row reporting.
use super::CronRow;
use super::adapter::{CronStorage, Value, storage_error};
use super::row::ScanRow;
use crate::{
    CronError, Schedule, SchedulePage, ScheduleQuery, ScheduleSelection, StoreError, StoreErrorKind,
};
use sc_storage::{
    Condition, Filter, FilterOperator, Order, StorageRow, StorageValue, TransactionMode,
    TransactionSpec,
};
use std::num::NonZeroU32;

impl CronStorage {
    /// Lists active rows in creation order, skipping and reporting corrupt rows.
    ///
    /// # Errors
    /// Returns a storage failure.
    pub async fn list_active(&self) -> Result<Vec<Schedule>, CronError> {
        let result = self.list_active_inner().await;
        #[cfg(feature = "test-utils")]
        self.observe(super::TestStorageEvent {
            operation: super::TestStorageOperation::List,
            id: None,
            outcome: if result.is_ok() {
                super::TestStorageOutcome::Applied(true)
            } else {
                super::TestStorageOutcome::Failed
            },
        });
        result
    }

    async fn list_active_inner(&self) -> Result<Vec<Schedule>, CronError> {
        let spec = TransactionSpec::new("cron list active", TransactionMode::ReadOnly);
        let result = self
            .adapter
            .transaction(&spec, &mut |tx| {
                Box::pin(async move {
                    let filter = Filter::new(vec![Condition::is_null::<ScanRow>("ended_at")?])?;
                    let order = Order::new::<ScanRow>("created_at", false)?;
                    let rows = tx
                        .read_where::<ScanRow>(&filter, &order, NonZeroU32::MAX)
                        .await?;
                    Ok(Box::new(rows) as Value)
                })
            })
            .await
            .map_err(storage_error)?;
        let rows = *result.downcast::<Vec<ScanRow>>().map_err(|_| {
            StoreError::new(StoreErrorKind::Other, "transaction result type mismatch")
        })?;
        let mut schedules = Vec::new();
        for ScanRow(values) in rows {
            let id = match values.first() {
                Some(StorageValue::Integer(id)) => Some(*id),
                _ => None,
            };
            let name = match values.get(2) {
                Some(StorageValue::Text(name)) => Some(name.clone()),
                _ => None,
            };
            let decoded = CronRow::decode(values)
                .map_err(|error| {
                    StoreError::new(StoreErrorKind::Corrupt, "invalid schedule row")
                        .with_source(error)
                        .into()
                })
                .and_then(CronRow::decode_schedule);
            match decoded {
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
        crate::worker::emit(&logger, event, None);
    }

    /// Reads one bounded page in ascending ID order.
    ///
    /// # Errors
    /// Returns an invalid query or storage failure.
    pub async fn query(&self, query: &ScheduleQuery) -> Result<SchedulePage, CronError> {
        if !(1..=crate::constants::MAX_QUERY_LIMIT).contains(&query.limit) {
            return Err(CronError::InvalidSpec(format!(
                "query limit must be 1..={}",
                crate::constants::MAX_QUERY_LIMIT
            )));
        }
        let after = match query.after_id {
            Some(id) => i64::try_from(id.get())
                .ok()
                .filter(|id| *id > 0)
                .ok_or_else(|| CronError::InvalidSpec("invalid query cursor".into()))?,
            None => 0,
        };
        let mut conditions = vec![
            Condition::new::<CronRow>("id", FilterOperator::Gt, vec![StorageValue::Integer(after)])
                .map_err(storage_error)?,
        ];
        match query.selection {
            ScheduleSelection::Active => {
                conditions.push(Condition::is_null::<CronRow>("ended_at").map_err(storage_error)?)
            }
            ScheduleSelection::Ended => conditions
                .push(Condition::is_not_null::<CronRow>("ended_at").map_err(storage_error)?),
            ScheduleSelection::All => {}
        }
        if let Some(name) = &query.name {
            conditions.push(
                Condition::new::<CronRow>(
                    "name",
                    FilterOperator::Eq,
                    vec![StorageValue::Text(name.as_str().to_owned())],
                )
                .map_err(storage_error)?,
            );
        }
        let filter = Filter::new(conditions).map_err(storage_error)?;
        let order = Order::new::<CronRow>("id", false).map_err(storage_error)?;
        let limit = NonZeroU32::new(query.limit + 1)
            .ok_or_else(|| CronError::InvalidSpec("invalid query limit".into()))?;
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
            .map_err(storage_error)?;
        let mut rows = *result.downcast::<Vec<CronRow>>().map_err(|_| {
            StoreError::new(StoreErrorKind::Other, "transaction result type mismatch")
        })?;
        let more = rows.len() > query.limit as usize;
        if more {
            rows.pop();
        }
        let items: Vec<_> = rows
            .into_iter()
            .map(CronRow::decode_schedule)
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
