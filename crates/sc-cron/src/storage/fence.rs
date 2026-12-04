//! Generation-fenced schedule updates.
use sc_storage::{StorageValue, TransactionMode, TransactionSpec};

use super::CronRow;
use super::adapter::{CronStorage, Value};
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
}

impl CronStorage {
    pub(crate) async fn change(
        &self,
        id: ScheduleId,
        generation: Generation,
        change: Change,
        context: Option<StoreOperationContext>,
    ) -> Result<bool, CronError> {
        self.change_inner(id, generation, change, context).await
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
                        mutated.store(true, std::sync::atomic::Ordering::Release);
                        tx.write(&row).await?;
                        Ok(Box::new(Outcome::Applied(true)) as Value)
                    })
                },
            )
            .await?;
        match *value.downcast::<Outcome>().map_err(|_| {
            StoreError::new(StoreErrorKind::Other, "transaction result type mismatch")
        })? {
            Outcome::Applied(applied) => Ok(applied),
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
