//! Generation-fenced schedule updates.
use sc_storage::{StorageValue, TransactionMode, TransactionSpec};

use super::CronRow;
use super::adapter::{CronStorage, Value, unbox};
use crate::{CronError, Generation, RunOutcome, ScheduleId, StoreOperationContext, Timestamp};

#[derive(Clone)]
pub(crate) enum Change {
    Record(Timestamp, Timestamp, RunOutcome),
    Next(Timestamp),
    RestoreNext(Timestamp, Timestamp),
    Stop(Timestamp, String),
    Disable(Timestamp, Option<Timestamp>, String),
}

pub(crate) fn apply_change(row: &mut CronRow, change: &Change) -> bool {
    match change {
        Change::Record(at, occurrence, outcome) => {
            row.last_occurrence_at = Some(occurrence.to_string());
            row.last_run_at = Some(at.to_string());
            row.last_outcome = Some(outcome.to_string());
        }
        Change::Next(_) if row.enabled == 0 => return false,
        Change::Next(at) => row.next_run_at = Some(at.to_string()),
        Change::RestoreNext(expected, previous) => {
            if row.enabled == 0 || row.next_run_at.as_deref() != Some(expected.to_string().as_str())
            {
                return false;
            }
            row.next_run_at = Some(previous.to_string());
        }
        Change::Stop(at, reason) => {
            row.ended_at = Some(at.to_string());
            row.stop_reason = Some(reason.clone());
            row.next_run_at = None;
        }
        Change::Disable(at, occurrence, reason) => {
            if let Some(occurrence) = occurrence {
                row.last_occurrence_at = Some(occurrence.to_string());
            }
            row.enabled = 0;
            row.last_run_at = Some(at.to_string());
            row.last_outcome = Some(RunOutcome::Refused(reason.clone()).to_string());
        }
    }
    true
}

pub(crate) fn prepare_change(row: &mut CronRow, generation: Generation, change: &Change) -> bool {
    crate::store_core::generation_is_current(row, generation) && apply_change(row, change)
}

impl CronStorage {
    pub(crate) async fn change(
        &self,
        id: ScheduleId,
        generation: Generation,
        change: Change,
        context: Option<StoreOperationContext>,
    ) -> Result<bool, CronError> {
        let Ok(id) = i64::try_from(id.get()) else {
            return Ok(false);
        };
        let spec = TransactionSpec::new("cron fenced update", TransactionMode::ReadWrite);
        let mutated = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let value = self
            .mutate(
                &spec,
                context.clone(),
                std::sync::Arc::clone(&mutated),
                &mut |tx| {
                    let change = change.clone();
                    let mutated = std::sync::Arc::clone(&mutated);
                    Box::pin(async move {
                        let Some(mut row) =
                            tx.read::<CronRow>(&[StorageValue::Integer(id)]).await?
                        else {
                            return Ok(Box::new(false) as Value);
                        };
                        if !prepare_change(&mut row, generation, &change) {
                            return Ok(Box::new(false) as Value);
                        }
                        mutated.store(true, std::sync::atomic::Ordering::Release);
                        tx.write(&row).await?;
                        Ok(Box::new(true) as Value)
                    })
                },
            )
            .await?;
        unbox(value)
    }

    /// Ends the named active generation.
    ///
    /// # Errors
    /// Returns a storage failure.
    pub async fn stop(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        self.change(id, generation, Change::Stop(at, reason.to_owned()), None)
            .await
    }

    /// Records the outcome of an active generation.
    ///
    /// # Errors
    /// Returns a storage failure.
    pub async fn record_run(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        occurrence: Timestamp,
        outcome: &RunOutcome,
    ) -> Result<bool, CronError> {
        self.change(
            id,
            generation,
            Change::Record(at, occurrence, outcome.clone()),
            None,
        )
        .await
    }

    /// Updates the next occurrence of an enabled active generation.
    ///
    /// # Errors
    /// Returns a storage failure.
    pub async fn set_next(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
    ) -> Result<bool, CronError> {
        self.change(id, generation, Change::Next(at), None).await
    }

    /// Disables an active generation and records its refusal.
    ///
    /// # Errors
    /// Returns a storage failure.
    pub async fn disable(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        self.change(
            id,
            generation,
            Change::Disable(at, None, reason.to_owned()),
            None,
        )
        .await
    }
}
