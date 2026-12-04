//! Generation-fenced schedule updates.
use sc_storage::{StorageValue, TransactionMode, TransactionSpec};

use super::CronRow;
use super::adapter::{CronStorage, Value, storage_error};
use crate::{
    CronError, Generation, RunOutcome, ScheduleId, StoreError, StoreErrorKind,
    StoreOperationContext, Timestamp,
};

#[derive(Clone)]
pub(crate) enum Change {
    Record(Timestamp, RunOutcome),
    Next(Timestamp),
    Stop(Timestamp, String),
    Disable(Timestamp, String),
}
enum Outcome {
    Applied(bool),
    Refused(CronError),
}

impl CronStorage {
    pub(crate) async fn change(
        &self,
        id: ScheduleId,
        generation: Generation,
        change: Change,
        context: Option<StoreOperationContext>,
    ) -> Result<bool, CronError> {
        #[cfg(feature = "test-utils")]
        let observed = change.clone();
        let result = self.change_inner(id, generation, change, context).await;
        #[cfg(feature = "test-utils")]
        {
            use super::{
                TestStorageEvent, TestStorageOperation as Op, TestStorageOutcome as Outcome,
            };
            let operation = match observed {
                Change::Record(_, outcome) => Op::Run(outcome),
                Change::Next(_) => Op::Next,
                Change::Stop(_, reason) => Op::Stop(reason),
                Change::Disable(_, reason) => Op::Disable(reason),
            };
            let outcome = result
                .as_ref()
                .map_or(Outcome::Failed, |changed| Outcome::Applied(*changed));
            self.observe(TestStorageEvent {
                operation,
                id: Some(id),
                outcome,
            });
        }
        result
    }

    async fn change_inner(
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
        let value = self
            .adapter
            .transaction(&spec, &mut |tx| {
                let change = change.clone();
                let context = context.clone();
                Box::pin(async move {
                    if let Some(context) = &context
                        && let Err(error) = context.admit_write()
                    {
                        return Ok(Box::new(Outcome::Refused(error)) as Value);
                    }
                    let Some(mut row) = tx.read::<CronRow>(&[StorageValue::Integer(id)]).await?
                    else {
                        return Ok(Box::new(Outcome::Applied(false)) as Value);
                    };
                    if row.generation != i64::from(generation.get()) || row.ended_at.is_some() {
                        return Ok(Box::new(Outcome::Applied(false)) as Value);
                    }
                    match change {
                        Change::Record(at, outcome) => {
                            row.last_run_at = Some(at.to_string());
                            row.last_outcome = Some(outcome.to_string());
                        }
                        Change::Next(_) if row.enabled == 0 => {
                            return Ok(Box::new(Outcome::Applied(false)) as Value);
                        }
                        Change::Next(at) => row.next_run_at = Some(at.to_string()),
                        Change::Stop(at, reason) => {
                            row.ended_at = Some(at.to_string());
                            row.stop_reason = Some(reason);
                            row.next_run_at = None;
                        }
                        Change::Disable(at, reason) => {
                            row.enabled = 0;
                            row.last_run_at = Some(at.to_string());
                            row.last_outcome = Some(RunOutcome::Refused(reason).to_string());
                        }
                    }
                    if let Some(context) = &context
                        && let Err(error) = context.admit_write()
                    {
                        return Ok(Box::new(Outcome::Refused(error)) as Value);
                    }
                    tx.write(&row).await?;
                    Ok(Box::new(Outcome::Applied(true)) as Value)
                })
            })
            .await
            .map_err(storage_error)?;
        match *value.downcast::<Outcome>().map_err(|_| {
            StoreError::new(StoreErrorKind::Other, "transaction result type mismatch")
        })? {
            Outcome::Applied(applied) => Ok(applied),
            Outcome::Refused(error) => Err(error),
        }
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
        outcome: &RunOutcome,
    ) -> Result<bool, CronError> {
        self.change(id, generation, Change::Record(at, outcome.clone()), None)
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
        self.change(id, generation, Change::Disable(at, reason.to_owned()), None)
            .await
    }
}
