//! Atomic admission of new and restarted schedules.
use super::CronRow;
use super::adapter::{CronStorage, Value};
use crate::{
    CronError, NewSchedule, Schedule, ScheduleName, StoreError, StoreErrorKind,
    StoreOperationContext, Timestamp,
};
use sc_storage::{
    Condition, Filter, FilterOperator, Order, StorageError, StorageValue, Transaction,
    TransactionMode, TransactionSpec,
};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

enum Admission {
    Written(Box<CronRow>),
    Active,
    Limit(u64, usize),
    GenerationExhausted,
    IdExhausted,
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
    mutated: Arc<AtomicBool>,
}
impl Attempt {
    async fn run(self, tx: &mut Transaction<'_>) -> Result<Admission, StorageError> {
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
            if row_count_reached(count, limit) {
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
            self.mutated.store(true, Ordering::Release);
            tx.write(&row).await?;
        } else {
            let Some(id) = next_id(tx).await? else {
                return Ok(Admission::IdExhausted);
            };
            row.id = id;

            self.mutated.store(true, Ordering::Release);
            tx.insert(&row).await?;
        }
        for row in flag_rows {
            tx.write(&row).await?;
        }
        Ok(Admission::Written(Box::new(row)))
    }
}
fn row_count_reached(count: u64, limit: NonZeroUsize) -> bool {
    u128::from(count) >= limit.get() as u128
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
        self.replace_scoped(schedule, enabled, created_at, flags, None)
            .await
    }
    pub(crate) async fn replace_scoped(
        &self,
        schedule: &NewSchedule,
        enabled: bool,
        created_at: Timestamp,
        flags: &[(ScheduleName, bool)],
        context: Option<StoreOperationContext>,
    ) -> Result<Option<Schedule>, CronError> {
        if flags.iter().any(|(name, _)| name == &schedule.spec.name) {
            return Err(CronError::InvalidSpec(
                "flags include the replaced schedule".into(),
            ));
        }
        self.admit(schedule, created_at, Mode::Replace(enabled), flags, context)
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
        let mutated = Arc::new(AtomicBool::new(false));
        let input = Attempt {
            row,
            mode,
            max: self.limits.max_schedule_rows,
            flags: flags.to_vec(),
            mutated: Arc::clone(&mutated),
        };
        let value = self
            .mutate(&spec, context, mutated, &mut |tx| {
                let input = input.clone();
                Box::pin(async move { input.run(tx).await.map(|result| Box::new(result) as Value) })
            })
            .await?;
        admission_result(
            *value
                .downcast::<Admission>()
                .map_err(|_| invalid_result())?,
            &name,
        )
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
        Admission::Missing => Ok(None),
    }
}

#[cfg(test)]
mod count_tests {
    use super::*;
    #[test]
    fn a_finite_cap_above_i64_max_is_compared() {
        let above = u64::try_from(i64::MAX).unwrap() + 1;
        let Some(cap) = usize::try_from(above).ok().and_then(NonZeroUsize::new) else {
            let cap = NonZeroUsize::new(1).unwrap();
            assert!(row_count_reached(u64::try_from(i64::MAX).unwrap(), cap));
            assert!(row_count_reached(u64::MAX, cap));
            return;
        };
        assert!(!row_count_reached(u64::try_from(i64::MAX).unwrap(), cap));
        assert!(row_count_reached(u64::MAX, cap));
        let ten = NonZeroUsize::new(10).unwrap();
        assert!(row_count_reached(10, ten));
        assert!(!row_count_reached(9, ten));
    }
}
