//! Blocking schedule storage over an application-owned storage adapter.
use crate::storage::{
    Change,
    create::{Mode, admission_result, new_row},
};
use crate::storage::{
    adapter::{storage_error, unbox},
    scan::{ScanRow, decode_rows},
};
use crate::{
    CronError, CronRow, Generation, NewSchedule, RunOutcome, Schedule, ScheduleId, ScheduleLimits,
    ScheduleName, SchedulePage, ScheduleQuery, ScheduleStore, StoreError, StoreErrorKind,
    StoreOperationContext, Timestamp, store_core,
};
use sc_storage::{
    StorageError, StorageValue, TransactionMode, TransactionSpec,
    blocking::{BlockingAtomicStorage, BlockingStorageQuery, BlockingTransaction},
};
use std::{
    any::Any,
    num::NonZeroU32,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

type Value = Box<dyn Any + Send>;
type Producer<'a> = dyn FnMut(&mut BlockingTransaction<'_>) -> Result<Value, StorageError> + 'a;

fn merge_outcome(
    mut aggregate: crate::TransactionOutcome,
    error: &StoreError,
) -> crate::TransactionOutcome {
    use crate::PersistenceOutcome::{Committed, Indeterminate, NoMutationAttempted, RolledBack};
    if let Some(observed) = error.transaction_outcome().copied() {
        let rank = |value| match value {
            NoMutationAttempted => 0,
            RolledBack => 1,
            Committed => 2,
            Indeterminate => 3,
        };
        let late = aggregate.completed_after_cutoff || observed.completed_after_cutoff;
        if rank(observed.persistence) > rank(aggregate.persistence) {
            aggregate = observed;
        }
        aggregate.completed_after_cutoff = late;
    }
    if error.kind() == StoreErrorKind::Indeterminate {
        aggregate.persistence = Indeterminate;
    }
    aggregate
}
trait Adapter: Send + Sync {
    fn transaction(
        &self,
        spec: TransactionSpec,
        producer: &mut Producer<'_>,
    ) -> Result<Value, StorageError>;
}
impl<A: BlockingAtomicStorage> Adapter for A {
    fn transaction(
        &self,
        spec: TransactionSpec,
        producer: &mut Producer<'_>,
    ) -> Result<Value, StorageError> {
        BlockingAtomicStorage::transaction(self, spec, producer)
    }
}

/// Blocking schedule store backed by an application-owned storage adapter.
#[derive(Clone)]
pub struct BlockingCronStorage {
    adapter: Arc<dyn Adapter>,
    limits: ScheduleLimits,
    context: Option<StoreOperationContext>,
    scope_outcome: Option<Arc<Mutex<crate::TransactionOutcome>>>,
    warned: Arc<Mutex<std::collections::HashSet<i64>>>,
    quarantined: Arc<AtomicBool>,
}
impl BlockingCronStorage {
    /// Wraps an adapter and the application's schedule row limit.
    pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self
    where
        A: BlockingStorageQuery<CronRow> + BlockingAtomicStorage + Send + Sync + 'static,
    {
        Self {
            adapter: Arc::new(adapter),
            limits,
            context: None,
            scope_outcome: None,
            warned: Arc::default(),
            quarantined: Arc::default(),
        }
    }
    fn read<T: Send + 'static>(
        &self,
        name: &'static str,
        mut f: impl FnMut(&mut BlockingTransaction<'_>) -> Result<T, StorageError>,
    ) -> Result<T, CronError> {
        crate::storage::adapter::check_ready(&self.quarantined, self.context.as_ref())?;
        let result = self
            .adapter
            .transaction(
                TransactionSpec::new(name, TransactionMode::ReadOnly),
                &mut |tx| f(tx).map(|v| Box::new(v) as Value),
            )
            .map_err(storage_error);
        unbox(crate::storage::adapter::finish_read(
            self.context.as_ref(),
            result,
        )?)
    }
}
impl BlockingCronStorage {
    fn get_row(&self, id: ScheduleId) -> Result<Option<Schedule>, CronError> {
        let Ok(id) = i64::try_from(id.get()) else {
            return Ok(None);
        };
        let row: Option<CronRow> =
            self.read("cron read", |tx| tx.read(&[StorageValue::Integer(id)]))?;
        row.map(store_core::schedule_from_row).transpose()
    }
    fn active_rows(&self) -> Result<Vec<Schedule>, CronError> {
        let rows: Vec<ScanRow> = self.read("cron list active", |tx| {
            tx.read_where(
                &store_core::active_filter()?,
                &store_core::created_order()?,
                NonZeroU32::MAX,
            )
        })?;
        Ok(decode_rows(rows, &self.warned, crate::noop_logger))
    }

    fn query_rows(&self, query: &ScheduleQuery) -> Result<SchedulePage, CronError> {
        let limit = store_core::query_limit(query)?;
        let after = store_core::query_cursor(query)?;
        let filter = store_core::query_filter(query, after).map_err(storage_error)?;
        let order = store_core::id_order(false).map_err(storage_error)?;
        let rows = self.read("cron query", |tx| tx.read_where(&filter, &order, limit))?;
        crate::storage::scan::page(rows, query)
    }
}

fn load_flags(
    tx: &mut BlockingTransaction<'_>,
    flags: &[(ScheduleName, bool)],
) -> Result<Option<Vec<CronRow>>, StorageError> {
    let mut rows = Vec::with_capacity(flags.len());
    let order = store_core::id_order(false)?;
    for (name, enabled) in flags {
        let Some(mut row) = tx
            .read_where::<CronRow>(
                &store_core::active_name_filter(name)?,
                &order,
                NonZeroU32::MIN,
            )?
            .pop()
        else {
            return Ok(None);
        };
        row.enabled = i64::from(*enabled);
        rows.push(row);
    }
    Ok(Some(rows))
}
fn change_row(
    tx: &mut BlockingTransaction<'_>,
    id: i64,
    generation: Generation,
    change: &Change,
    mutated: &AtomicBool,
) -> Result<bool, StorageError> {
    let Some(mut row) = tx.read::<CronRow>(&[StorageValue::Integer(id)])? else {
        return Ok(false);
    };
    if !store_core::generation_is_current(&row, generation) {
        return Ok(false);
    }
    if !crate::storage::apply_change(&mut row, change) {
        return Ok(false);
    }
    mutated.store(true, Ordering::Release);
    tx.write(&row)?;
    Ok(true)
}

impl BlockingCronStorage {
    fn mutate<T: Send + 'static>(
        &self,
        name: &'static str,
        mut f: impl FnMut(&mut BlockingTransaction<'_>, &AtomicBool) -> Result<T, StorageError>,
    ) -> Result<T, CronError> {
        crate::storage::adapter::check_mutation_ready(&self.quarantined, self.context.as_ref())?;
        let mutated = AtomicBool::new(false);
        let mut refusal = None;
        let mut admitted = false;
        let result = self.adapter.transaction(
            TransactionSpec::new(name, TransactionMode::ReadWrite),
            &mut |tx| {
                mutated.store(false, Ordering::Release);
                refusal = None;
                admitted = false;
                let value = f(tx, &mutated)?;
                if let Some(context) = &self.context
                    && let Err(error) = context.admit_write()
                {
                    refusal = Some(error.clone());
                    return Err(StorageError::new(
                        sc_storage::StorageErrorKind::Other,
                        "CRON.REFUSED",
                        "cron admission refused",
                        false,
                        "Do not replay.",
                    )
                    .with_source(error));
                }
                admitted = true;
                Ok(Box::new(value) as Value)
            },
        );
        let changed = mutated.load(Ordering::Acquire);
        let late = self
            .context
            .as_ref()
            .and_then(StoreOperationContext::deadline)
            .is_some_and(|cutoff| std::time::Instant::now() >= cutoff);
        let admission = if admitted {
            crate::CommitAdmission::Admitted
        } else {
            crate::CommitAdmission::NotAttempted
        };
        let finished = crate::storage::adapter::finish_mutation(
            &self.quarantined,
            result,
            refusal,
            self.context.clone(),
            changed,
            late,
            admission,
        );
        self.record_scope(&finished, changed, late, admission);
        let value = finished?;
        unbox(value)
    }

    fn record_scope(
        &self,
        finished: &Result<Value, CronError>,
        changed: bool,
        late: bool,
        admission: crate::CommitAdmission,
    ) {
        if let Some(scope) = &self.scope_outcome {
            let observed = match finished {
                Err(CronError::Store(error)) => error.transaction_outcome().copied(),
                _ => None,
            }
            .unwrap_or(crate::TransactionOutcome {
                admission,
                persistence: if changed {
                    crate::PersistenceOutcome::Committed
                } else {
                    crate::PersistenceOutcome::NoMutationAttempted
                },
                completed_after_cutoff: late,
            });
            let mut previous = scope
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if observed.persistence == crate::PersistenceOutcome::Indeterminate
                || (previous.persistence != crate::PersistenceOutcome::Indeterminate
                    && (observed.persistence == crate::PersistenceOutcome::Committed
                        || previous.persistence == crate::PersistenceOutcome::NoMutationAttempted))
            {
                *previous = observed;
            }
        }
    }

    fn admit(
        &self,
        schedule: &NewSchedule,
        at: Timestamp,
        mode: Mode,
        flags: &[(ScheduleName, bool)],
    ) -> Result<Option<Schedule>, CronError> {
        if matches!(mode, Mode::Replace(_))
            && store_core::replace_flags_include_schedule(&schedule.spec.name, flags)
        {
            return Err(CronError::InvalidSpec(
                "flags include the replaced schedule".into(),
            ));
        }
        let row = new_row(schedule, at, mode)?;
        let result = self.mutate("cron create", |tx, mutated| {
            macro_rules! wait {
                ($operation:expr) => {
                    $operation
                };
            }
            crate::storage::create::admit_attempt!(
                tx,
                row,
                mode,
                self.limits.max_schedule_rows,
                load_flags(tx, flags),
                mutated,
                wait
            )
        })?;
        admission_result(result, &schedule.spec.name)
    }
    fn change(
        &self,
        id: ScheduleId,
        generation: Generation,
        change: Change,
    ) -> Result<bool, CronError> {
        let Ok(id) = i64::try_from(id.get()) else {
            return Ok(false);
        };
        self.mutate("cron fenced update", |tx, mutated| {
            change_row(tx, id, generation, &change, mutated)
        })
    }
}
impl ScheduleStore for BlockingCronStorage {
    fn operation_support(&self) -> crate::StoreOperationSupport {
        crate::StoreOperationSupport::Cooperative
    }
    fn with_operation_context<T>(
        &self,
        context: &StoreOperationContext,
        operation: impl FnOnce(&Self) -> Result<T, CronError>,
    ) -> Result<T, CronError> {
        context.check()?;
        if self.context.is_some() {
            return Err(crate::consumer_contract::unavailable(
                crate::error::StoreErrorReason::ContextNested,
            ));
        }
        let mut scoped = self.clone();
        scoped.context = Some(context.clone());
        let outcome = Arc::new(Mutex::new(crate::TransactionOutcome::NOT_ATTEMPTED));
        scoped.scope_outcome = Some(Arc::clone(&outcome));
        let result = operation(&scoped);
        let check = context.check();
        let mut outcome = *outcome
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Err(CronError::Store(error)) = &result {
            outcome = merge_outcome(outcome, error);
        }
        outcome.completed_after_cutoff |= context
            .deadline()
            .is_some_and(|cutoff| std::time::Instant::now() >= cutoff);
        if context.cleanup {
            context.state.record_cleanup(outcome);
        }
        if let Err(CronError::Store(error)) = check {
            if let Err(CronError::Store(previous)) = &result
                && previous.kind() == StoreErrorKind::Indeterminate
            {
                return Err(previous.clone().with_transaction_outcome(outcome).into());
            }
            let error = if outcome.persistence == crate::PersistenceOutcome::Indeterminate {
                StoreError::new(
                    StoreErrorKind::Indeterminate,
                    "operation_persistence_indeterminate",
                )
            } else if outcome.completed_after_cutoff
                && outcome.persistence == crate::PersistenceOutcome::Committed
            {
                StoreError::new(
                    StoreErrorKind::DeadlineExceeded,
                    "operation_deadline_exceeded",
                )
            } else {
                error
            }
            .with_transaction_outcome(outcome);
            return Err(match result {
                Err(source) => error.with_source(source).into(),
                Ok(_) => error.into(),
            });
        }
        if outcome.persistence == crate::PersistenceOutcome::Indeterminate {
            let error = StoreError::new(
                StoreErrorKind::Indeterminate,
                "operation_persistence_indeterminate",
            )
            .with_transaction_outcome(outcome);
            return Err(match result {
                Err(CronError::Store(previous))
                    if previous.kind() == StoreErrorKind::Indeterminate =>
                {
                    previous.with_transaction_outcome(outcome).into()
                }
                Err(source) => error.with_source(source).into(),
                Ok(_) => error.into(),
            });
        }
        match result {
            Err(CronError::Store(error)) => Err(error.with_transaction_outcome(outcome).into()),
            other => other,
        }
    }
    fn limits(&self) -> ScheduleLimits {
        self.limits
    }
    fn create(&self, schedule: &NewSchedule, at: Timestamp) -> Result<Schedule, CronError> {
        self.admit(schedule, at, Mode::Create, &[])?.ok_or_else(|| {
            StoreError::new(StoreErrorKind::Other, "transaction result type mismatch").into()
        })
    }
    fn get(&self, id: ScheduleId) -> Result<Option<Schedule>, CronError> {
        self.get_row(id)
    }
    fn list_active(&self) -> Result<Vec<Schedule>, CronError> {
        self.active_rows()
    }
    fn query(&self, query: &ScheduleQuery) -> Result<SchedulePage, CronError> {
        self.query_rows(query)
    }
    fn record_run(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        outcome: &RunOutcome,
    ) -> Result<bool, CronError> {
        self.change(id, generation, Change::Record(at, outcome.clone()))
    }
    fn set_next(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
    ) -> Result<bool, CronError> {
        self.change(id, generation, Change::Next(at))
    }
    fn stop(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        self.change(id, generation, Change::Stop(at, reason.to_owned()))
    }
    fn disable(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        self.change(id, generation, Change::Disable(at, reason.to_owned()))
    }
    fn set_enabled(&self, name: &ScheduleName, enabled: bool) -> Result<bool, CronError> {
        self.set_enabled_many(&[(name.clone(), enabled)])
    }
    fn set_enabled_many(&self, flags: &[(ScheduleName, bool)]) -> Result<bool, CronError> {
        self.mutate("cron set enabled", |tx, mutated| {
            let Some(rows) = load_flags(tx, flags)? else {
                return Ok(false);
            };
            for row in rows {
                mutated.store(true, Ordering::Release);
                tx.write(&row)?;
            }
            Ok(true)
        })
    }
    fn replace_and_set_enabled(
        &self,
        schedule: &NewSchedule,
        enabled: bool,
        at: Timestamp,
        flags: &[(ScheduleName, bool)],
    ) -> Result<Option<Schedule>, CronError> {
        self.admit(schedule, at, Mode::Replace(enabled), flags)
    }
}
