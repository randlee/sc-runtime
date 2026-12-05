//! Private object-safe boundary over the generic transaction port.
use std::any::Any;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use super::CronRow;
use crate::{CronError, Schedule, ScheduleId, ScheduleLimits, StoreError, StoreErrorKind};
use sc_storage::{
    AtomicStorage, Storage, StorageError, StorageValue, Transaction, TransactionFuture,
    TransactionMode, TransactionSpec,
};

pub(super) type Value = Box<dyn Any + Send>;
pub(super) type Producer<'p> =
    dyn for<'t> FnMut(&'t mut Transaction<'_>) -> TransactionFuture<'t, Value> + Send + 'p;
pub(super) trait Adapter: Send + Sync {
    fn transaction<'a>(
        &'a self,
        spec: &'a TransactionSpec,
        producer: &'a mut Producer<'_>,
    ) -> TransactionFuture<'a, Value>;
}
struct Backend<A>(A);
struct QuarantineOnDrop<'a>(Option<&'a AtomicBool>, &'a AtomicBool);
impl Drop for QuarantineOnDrop<'_> {
    fn drop(&mut self) {
        if let Some(flag) = self.0.filter(|_| self.1.load(Ordering::Acquire)) {
            flag.store(true, std::sync::atomic::Ordering::Release);
        }
    }
}
impl<A: AtomicStorage + Send + Sync> Adapter for Backend<A> {
    fn transaction<'a>(
        &'a self,
        spec: &'a TransactionSpec,
        producer: &'a mut Producer<'_>,
    ) -> TransactionFuture<'a, Value> {
        Box::pin(async move { self.0.transaction(spec, |tx| producer(tx)).await })
    }
}

/// Schedule storage on an application-owned storage adapter.
#[derive(Clone)]
pub struct CronStorage {
    pub(super) adapter: Arc<dyn Adapter>,
    pub(super) limits: ScheduleLimits,
    pub(super) logger: Arc<std::sync::Mutex<sc_command::observability::SharedCanonicalLog>>,
    pub(super) warned: Arc<std::sync::Mutex<std::collections::HashSet<i64>>>,
    pub(crate) quarantined: Arc<std::sync::atomic::AtomicBool>,
}
impl std::fmt::Debug for CronStorage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let logger = self
            .logger
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f.debug_struct("CronStorage")
            .field("limits", &self.limits)
            .field("service", logger.service_name())
            .finish_non_exhaustive()
    }
}
impl CronStorage {
    pub(crate) fn attach_logger(&self, logger: sc_command::observability::SharedCanonicalLog) {
        *self
            .logger
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = logger;
    }
    /// Wraps an adapter and the application's schedule row limit.
    pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self
    where
        A: Storage<CronRow> + AtomicStorage + Send + Sync + 'static,
    {
        Self {
            adapter: Arc::new(Backend(adapter)),
            limits,
            logger: Arc::new(std::sync::Mutex::new(crate::noop_logger())),
            warned: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
            quarantined: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }
    /// The schedule row limit supplied by the application.
    pub fn limits(&self) -> ScheduleLimits {
        self.limits
    }

    /// Runs one scoped mutation. Adapter failures never prove rollback.
    pub(super) async fn mutate(
        &self,
        spec: &TransactionSpec,
        context: Option<crate::StoreOperationContext>,
        mutated: Arc<std::sync::atomic::AtomicBool>,
        producer: &mut Producer<'_>,
    ) -> Result<Value, CronError> {
        if let Err(error) = self.check_ready(context.as_ref()) {
            if let Some(context) = context.as_ref().filter(|context| context.cleanup) {
                context.state.record_cleanup(crate::TransactionOutcome {
                    completed_after_cutoff: context
                        .deadline()
                        .is_some_and(|cutoff| std::time::Instant::now() >= cutoff),
                    ..crate::TransactionOutcome::NOT_ATTEMPTED
                });
            }
            return Err(error);
        }
        let refused = Arc::new(std::sync::Mutex::new(None::<CronError>));
        let admitted = Arc::new(AtomicBool::new(false));
        let mut pending = QuarantineOnDrop(Some(&self.quarantined), &mutated);
        let result = self
            .adapter
            .transaction(spec, &mut |tx| {
                *refused
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                admitted.store(false, Ordering::Release);
                mutated.store(false, Ordering::Release);
                let future = producer(tx);
                let context = context.clone();
                let refused = Arc::clone(&refused);
                let admitted = Arc::clone(&admitted);
                Box::pin(async move {
                    let value = future.await?;
                    if let Some(context) = context
                        && let Err(error) = context.admit_write()
                    {
                        *refused
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) =
                            Some(error.clone());
                        return Err(StorageError::new(
                            sc_storage::StorageErrorKind::Other,
                            "CRON.REFUSED",
                            "cron admission refused",
                            false,
                            "Do not replay.",
                        )
                        .with_source(error));
                    }
                    admitted.store(true, Ordering::Release);
                    Ok(value)
                })
            })
            .await;
        pending.0 = None;
        let refusal = refused
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let changed = mutated.load(Ordering::Acquire);
        let late = context
            .as_ref()
            .and_then(crate::StoreOperationContext::deadline)
            .is_some_and(|cutoff| std::time::Instant::now() >= cutoff);
        let admission = if admitted.load(Ordering::Acquire) {
            crate::CommitAdmission::Admitted
        } else {
            crate::CommitAdmission::NotAttempted
        };
        self.finish_mutation(result, refusal, context, changed, late, admission)
    }

    fn finish_mutation(
        &self,
        result: Result<Value, StorageError>,
        refusal: Option<CronError>,
        context: Option<crate::StoreOperationContext>,
        changed: bool,
        late: bool,
        admission: crate::CommitAdmission,
    ) -> Result<Value, CronError> {
        let outcome = crate::TransactionOutcome {
            admission,
            persistence: match changed {
                true => crate::PersistenceOutcome::Committed,
                false => crate::PersistenceOutcome::NoMutationAttempted,
            },
            completed_after_cutoff: late,
        };
        match result {
            Ok(value) => self.finish_success(value, context, outcome),
            Err(error) => {
                let error = self.finish_error(error, refusal, outcome);
                let recorded = match &error {
                    CronError::Store(error) => {
                        error.transaction_outcome().copied().unwrap_or(outcome)
                    }
                    _ => outcome,
                };
                if let Some(context) = context.as_ref().filter(|context| context.cleanup) {
                    context.state.record_cleanup(recorded);
                }
                Err(error)
            }
        }
    }

    fn finish_success(
        &self,
        value: Value,
        context: Option<crate::StoreOperationContext>,
        outcome: crate::TransactionOutcome,
    ) -> Result<Value, CronError> {
        if let Some(context) = context.as_ref().filter(|context| context.cleanup) {
            context.state.record_cleanup(outcome);
        }
        if let Some(context) = context
            && let Err(error) = context.check()
        {
            return Err(with_outcome(
                if outcome.persistence == crate::PersistenceOutcome::Committed
                    && outcome.completed_after_cutoff
                {
                    crate::error::deadline_exceeded()
                } else {
                    error
                },
                outcome,
            ));
        }
        Ok(value)
    }

    fn finish_error(
        &self,
        error: StorageError,
        refusal: Option<CronError>,
        outcome: crate::TransactionOutcome,
    ) -> CronError {
        if let Some(refusal) = refusal {
            let persistence = match outcome.persistence {
                crate::PersistenceOutcome::Committed => crate::PersistenceOutcome::RolledBack,
                _ => crate::PersistenceOutcome::NoMutationAttempted,
            };
            return with_outcome(
                refusal,
                crate::TransactionOutcome {
                    admission: crate::CommitAdmission::Vetoed,
                    persistence,
                    ..outcome
                },
            );
        }
        if outcome.persistence == crate::PersistenceOutcome::NoMutationAttempted {
            return storage_error(error);
        }
        self.quarantined.store(true, Ordering::Release);
        StoreError::new(
            StoreErrorKind::Indeterminate,
            "operation_persistence_indeterminate",
        )
        .with_source(error)
        .with_transaction_outcome(crate::TransactionOutcome {
            persistence: crate::PersistenceOutcome::Indeterminate,
            ..outcome
        })
        .into()
    }

    pub(super) fn check_ready(
        &self,
        context: Option<&crate::StoreOperationContext>,
    ) -> Result<(), CronError> {
        if self.quarantined.load(std::sync::atomic::Ordering::Acquire) {
            return Err(StoreError::new(
                StoreErrorKind::Indeterminate,
                "operation_store_quarantined",
            )
            .into());
        }
        context.map_or(Ok(()), crate::StoreOperationContext::check)
    }

    /// Reads a schedule by its stable id.
    ///
    /// # Errors
    /// Returns a store failure if the read or row decoding fails.
    pub async fn get(&self, id: ScheduleId) -> Result<Option<Schedule>, CronError> {
        self.get_scoped(id, None).await
    }

    pub(crate) async fn get_scoped(
        &self,
        id: ScheduleId,
        context: Option<&crate::StoreOperationContext>,
    ) -> Result<Option<Schedule>, CronError> {
        self.check_ready(context)?;
        let Ok(id) = i64::try_from(id.get()) else {
            return Ok(None);
        };
        let spec = TransactionSpec::new("cron read", TransactionMode::ReadOnly);
        let result = self
            .adapter
            .transaction(&spec, &mut |tx| {
                Box::pin(async move {
                    tx.read::<CronRow>(&[StorageValue::Integer(id)])
                        .await
                        .map(|row| Box::new(row) as Value)
                })
            })
            .await
            .map_err(storage_error);
        let value = finish_read(context, result)?;
        let row: Option<CronRow> = unbox(value)?;
        row.map(crate::store_core::schedule_from_row).transpose()
    }
}

pub(super) fn unbox<T: Send + 'static>(value: Value) -> Result<T, CronError> {
    value.downcast::<T>().map(|value| *value).map_err(|_| {
        StoreError::new(StoreErrorKind::Other, "transaction result type mismatch").into()
    })
}

pub(super) fn finish_read<T>(
    context: Option<&crate::StoreOperationContext>,
    result: Result<T, CronError>,
) -> Result<T, CronError> {
    match context.map_or(Ok(()), crate::StoreOperationContext::check) {
        Ok(()) => result,
        Err(CronError::Store(error)) => Err(match result {
            Err(source) => error.with_source(source).into(),
            Ok(_) => error.into(),
        }),
        Err(error) => Err(error),
    }
}

pub(super) fn storage_error(error: StorageError) -> CronError {
    let kind = match error.kind() {
        sc_storage::StorageErrorKind::Timeout => StoreErrorKind::Busy,
        sc_storage::StorageErrorKind::Closed | sc_storage::StorageErrorKind::Unavailable => {
            StoreErrorKind::Unavailable
        }
        sc_storage::StorageErrorKind::SchemaMismatch => StoreErrorKind::SchemaMismatch,
        _ => StoreErrorKind::Other,
    };
    StoreError::new(kind, "schedule storage operation failed")
        .with_source(error)
        .into()
}

fn with_outcome(error: CronError, outcome: crate::TransactionOutcome) -> CronError {
    match error {
        CronError::Store(error) => error.with_transaction_outcome(outcome).into(),
        other => other,
    }
}

#[cfg(test)]
mod mapping_tests {
    use super::*;
    use sc_storage::StorageErrorKind as K;

    #[cfg(feature = "blocking")]
    #[test]
    fn failed_cleanup_without_mutation_is_recorded_without_erasing_prior_veto() {
        let store = CronStorage::new(
            crate::test_adapter::TestAdapter::default(),
            ScheduleLimits::default(),
        );
        let controller = Arc::new(crate::operation::Controller::new());
        let context = crate::StoreOperationContext::root(Arc::clone(&controller)).terminal();
        let failure = || {
            StorageError::new(
                K::Unavailable,
                "TEST.FAILURE",
                "failed before write",
                true,
                "Retry.",
            )
        };
        let finish = || {
            store.finish_mutation(
                Err(failure()),
                None,
                Some(context.clone()),
                false,
                false,
                crate::CommitAdmission::NotAttempted,
            )
        };
        assert!(finish().is_err());
        assert_eq!(
            controller.cleanup_outcome(),
            Some(crate::TransactionOutcome::NOT_ATTEMPTED)
        );
        let veto = crate::TransactionOutcome {
            admission: crate::CommitAdmission::Vetoed,
            ..crate::TransactionOutcome::NOT_ATTEMPTED
        };
        controller.record_cleanup(veto);
        assert!(finish().is_err());
        assert_eq!(controller.cleanup_outcome(), Some(veto));
    }
    fn error(kind: K) -> CronError {
        storage_error(StorageError::new(
            kind,
            "TEST.SOURCE",
            "test source",
            false,
            "inspect",
        ))
    }
    #[test]
    fn storage_errors_are_classified_so_busy_is_distinguishable() {
        for (input, expected) in [
            (K::Timeout, StoreErrorKind::Busy),
            (K::Closed, StoreErrorKind::Unavailable),
            (K::Unavailable, StoreErrorKind::Unavailable),
            (K::SchemaMismatch, StoreErrorKind::SchemaMismatch),
            (K::Constraint, StoreErrorKind::Other),
            (K::Conflict, StoreErrorKind::Other),
            (K::Other, StoreErrorKind::Other),
        ] {
            assert!(matches!(error(input), CronError::Store(e) if e.kind() == expected));
        }
    }
    #[test]
    fn a_store_error_keeps_the_storage_error_as_its_source() {
        use std::error::Error;
        let error = error(K::Other);
        let store = error.source().expect("store error");
        let source = store.source().expect("storage error");
        assert_eq!(
            source.downcast_ref::<StorageError>().unwrap().code(),
            "TEST.SOURCE"
        );
    }
}
