//! Atomic admission of new and restarted schedules.
use super::CronRow;
use super::adapter::{CronStorage, Value, storage_error};
use crate::{
    CronError, NewSchedule, Schedule, ScheduleName, StoreError, StoreErrorKind,
    StoreOperationContext, Timestamp,
};
use sc_storage::{
    Condition, Filter, FilterOperator, Order, StorageError, StorageErrorKind, StorageValue,
    Transaction, TransactionMode, TransactionSpec,
};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::{
    Arc,
    atomic::{AtomicI64, Ordering},
};

enum Admission {
    Written(Box<CronRow>),
    Active,
    Limit(u64, usize),
    GenerationExhausted,
    IdExhausted,
    Refused(CronError),
    Missing,
}
#[derive(Clone, Copy)]
enum Mode {
    Create,
    Replace(bool),
}

fn name_filter(name: &str) -> Result<Filter, StorageError> {
    Filter::new(vec![Condition::new::<CronRow>(
        "name",
        FilterOperator::Eq,
        vec![StorageValue::Text(name.into())],
    )?])
}
fn active_filter() -> Result<Filter, StorageError> {
    Filter::new(vec![Condition::is_null::<CronRow>("ended_at")?])
}
fn invalid_result() -> CronError {
    StoreError::new(StoreErrorKind::Other, "transaction result type mismatch").into()
}
fn new_row(
    schedule: &NewSchedule,
    created_at: Timestamp,
    mode: Mode,
) -> Result<CronRow, CronError> {
    schedule.spec.validate_environment()?;
    let (kind, module, source) = schedule.spec.hook.stored();
    Ok(CronRow {
        id: 0,
        generation: 1,
        name: schedule.spec.name.as_str().to_owned(),
        expr: schedule.spec.expr.as_str().to_owned(),
        timeout_ms: i64::try_from(schedule.spec.timeout.get().as_millis())
            .map_err(|_| CronError::InvalidSpec("timeout is too large to store".into()))?,
        jitter_ms: i64::try_from(schedule.jitter.as_millis())
            .map_err(|_| CronError::InvalidSpec("jitter is too large to store".into()))?,
        payload: crate::limits::encode_payload(&schedule.spec.payload)?,
        created_at: created_at.to_string(),
        next_run_at: Some(schedule.next_run_at.to_string()),
        last_run_at: None,
        last_outcome: None,
        ended_at: None,
        stop_reason: None,
        enabled: i64::from(match mode {
            Mode::Create => true,
            Mode::Replace(enabled) => enabled,
        }),
        hook_kind: kind.into(),
        hook_module: module.into(),
        hook_source: source.into(),
        hook_environment: schedule.spec.environment.encode()?,
    })
}

#[derive(Clone)]
struct Attempt {
    row: CronRow,
    mode: Mode,
    max: Option<NonZeroUsize>,
    flags: Vec<(ScheduleName, bool)>,
    context: Option<StoreOperationContext>,
    assigned: Arc<AtomicI64>,
    #[cfg(feature = "test-utils")]
    hook: Option<super::adapter::InsertHook>,
    #[cfg(feature = "test-utils")]
    hook_used: Arc<std::sync::atomic::AtomicBool>,
}
impl Attempt {
    async fn run(self, tx: &mut Transaction<'_>) -> Result<Admission, StorageError> {
        if let Some(error) = self.refusal() {
            return Ok(Admission::Refused(error));
        }
        let Some(flag_rows) = load_flags(tx, &self.flags).await? else {
            return Ok(Admission::Missing);
        };
        let order = Order::new::<CronRow>("id", false)?;
        let existing = tx
            .read_where::<CronRow>(&name_filter(&self.row.name)?, &order, NonZeroU32::MIN)
            .await?
            .pop();
        let active = existing.as_ref().is_some_and(|old| old.ended_at.is_none());
        if active && matches!(self.mode, Mode::Create) {
            return Ok(Admission::Active);
        }
        if !active && let Some(limit) = self.max {
            let count = tx.count::<CronRow>(&active_filter()?).await?;
            if u128::from(count) >= limit.get() as u128 {
                return Ok(Admission::Limit(count, limit.get()));
            }
        }
        let mut row = self.row.clone();
        if let Some(old) = existing {
            row.id = old.id;
            let Some(generation) = old
                .generation
                .checked_add(1)
                .filter(|g| *g <= i64::from(u32::MAX))
            else {
                return Ok(Admission::GenerationExhausted);
            };
            row.generation = generation;
            if let Some(error) = self.refusal() {
                return Ok(Admission::Refused(error));
            }
            tx.write(&row).await?;
        } else {
            let Some(id) = next_id(tx).await? else {
                return Ok(Admission::IdExhausted);
            };
            row.id = id;
            self.assigned.store(id, Ordering::Relaxed);
            #[cfg(feature = "test-utils")]
            if let Some(hook) = &self.hook
                && !self.hook_used.swap(true, Ordering::AcqRel)
            {
                hook().await;
            }
            if let Some(error) = self.refusal() {
                return Ok(Admission::Refused(error));
            }
            tx.insert(&row).await?;
        }
        for row in flag_rows {
            tx.write(&row).await?;
        }
        Ok(Admission::Written(Box::new(row)))
    }
    fn refusal(&self) -> Option<CronError> {
        self.context
            .as_ref()
            .and_then(|context| context.admit_write().err())
    }
}
async fn load_flags(
    tx: &mut Transaction<'_>,
    flags: &[(ScheduleName, bool)],
) -> Result<Option<Vec<CronRow>>, StorageError> {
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
            return Ok(None);
        };
        row.enabled = i64::from(*enabled);
        rows.push(row);
    }
    Ok(Some(rows))
}
async fn next_id(tx: &mut Transaction<'_>) -> Result<Option<i64>, StorageError> {
    let all = Filter::new(vec![])?;
    let reverse = Order::new::<CronRow>("id", true)?;
    let greatest = tx
        .read_where::<CronRow>(&all, &reverse, NonZeroU32::MIN)
        .await?
        .pop()
        .map_or(0, |old| old.id);
    Ok(greatest.checked_add(1))
}

impl CronStorage {
    /// Creates a schedule or restarts an ended schedule with the same name.
    ///
    /// # Errors
    /// Returns the existing active-name, row-limit, encoding or storage failure.
    pub async fn create(
        &self,
        schedule: &NewSchedule,
        created_at: Timestamp,
    ) -> Result<Schedule, CronError> {
        self.create_scoped(schedule, created_at, None).await
    }
    pub(crate) async fn create_scoped(
        &self,
        schedule: &NewSchedule,
        created_at: Timestamp,
        context: Option<StoreOperationContext>,
    ) -> Result<Schedule, CronError> {
        self.admit(schedule, created_at, Mode::Create, &[], context)
            .await?
            .ok_or_else(invalid_result)
    }
    /// Replaces one schedule and changes the other flags in the same transaction.
    ///
    /// # Errors
    /// Returns an invalid specification or storage failure.
    pub async fn replace_and_set_enabled(
        &self,
        schedule: &NewSchedule,
        enabled: bool,
        created_at: Timestamp,
        flags: &[(ScheduleName, bool)],
    ) -> Result<Option<Schedule>, CronError> {
        if flags.iter().any(|(name, _)| *name == schedule.spec.name) {
            return Err(CronError::InvalidSpec(
                "flags include the replaced schedule".into(),
            ));
        }
        self.admit(schedule, created_at, Mode::Replace(enabled), flags, None)
            .await
    }
    async fn admit(
        &self,
        schedule: &NewSchedule,
        created_at: Timestamp,
        mode: Mode,
        flags: &[(ScheduleName, bool)],
        context: Option<StoreOperationContext>,
    ) -> Result<Option<Schedule>, CronError> {
        let row = new_row(schedule, created_at, mode)?;
        let name = schedule.spec.name.clone();
        let spec = TransactionSpec::new("cron create", TransactionMode::ReadWrite);
        #[cfg(feature = "test-utils")]
        let hook_used = Arc::new(std::sync::atomic::AtomicBool::new(false));
        for attempt in 0..=3 {
            let assigned = Arc::new(AtomicI64::new(0));
            let input = Attempt {
                row: row.clone(),
                mode,
                max: self.limits.max_schedule_rows,
                flags: flags.to_vec(),
                context: context.clone(),
                assigned: Arc::clone(&assigned),
                #[cfg(feature = "test-utils")]
                hook: self.insert_hook.clone(),
                #[cfg(feature = "test-utils")]
                hook_used: Arc::clone(&hook_used),
            };
            let result = self
                .adapter
                .transaction(&spec, &mut |tx| {
                    let input = input.clone();
                    Box::pin(
                        async move { input.run(tx).await.map(|result| Box::new(result) as Value) },
                    )
                })
                .await;
            match result {
                Ok(value) => {
                    return admission_result(
                        *value
                            .downcast::<Admission>()
                            .map_err(|_| invalid_result())?,
                        &name,
                    );
                }
                Err(error) if error.kind() == StorageErrorKind::Constraint => {
                    let (active, occupied) = self
                        .resolve_constraint(&name, assigned.load(Ordering::Relaxed))
                        .await?;
                    if active && matches!(mode, Mode::Create) {
                        return Err(CronError::AlreadyActive(name));
                    }
                    if (!occupied && !active) || attempt == 3 {
                        return Err(storage_error(error));
                    }
                }
                Err(error) => return Err(storage_error(error)),
            }
        }
        Err(StoreError::new(
            StoreErrorKind::Other,
            "schedule insertion retries exhausted",
        )
        .into())
    }
    async fn resolve_constraint(
        &self,
        name: &ScheduleName,
        id: i64,
    ) -> Result<(bool, bool), CronError> {
        let spec = TransactionSpec::new("cron resolve constraint", TransactionMode::ReadOnly);
        let value = self
            .adapter
            .transaction(&spec, &mut |tx| {
                let name = name.as_str().to_owned();
                Box::pin(async move {
                    let order = Order::new::<CronRow>("id", false)?;
                    let matching = tx
                        .read_where::<CronRow>(&name_filter(&name)?, &order, NonZeroU32::MIN)
                        .await?
                        .pop();
                    let active = matching.is_some_and(|row| row.ended_at.is_none());
                    let occupied = if id > 0 {
                        tx.read::<CronRow>(&[StorageValue::Integer(id)])
                            .await?
                            .is_some()
                    } else {
                        false
                    };
                    Ok(Box::new((active, occupied)) as Value)
                })
            })
            .await
            .map_err(storage_error)?;
        value
            .downcast::<(bool, bool)>()
            .map(|value| *value)
            .map_err(|_| invalid_result())
    }
}
fn admission_result(result: Admission, name: &ScheduleName) -> Result<Option<Schedule>, CronError> {
    match result {
        Admission::Written(row) => (*row).decode_schedule().map(Some),
        Admission::Active => Err(CronError::AlreadyActive(name.clone())),
        Admission::Limit(count, limit) => Err(CronError::InvalidSpec(format!(
            "schedule row limit is {limit}; current row count is {count}"
        ))),
        Admission::GenerationExhausted => {
            Err(StoreError::new(StoreErrorKind::Other, "schedule generation exhausted").into())
        }
        Admission::IdExhausted => {
            Err(StoreError::new(StoreErrorKind::Other, "schedule id exhausted").into())
        }
        Admission::Refused(error) => Err(error),
        Admission::Missing => Ok(None),
    }
}
