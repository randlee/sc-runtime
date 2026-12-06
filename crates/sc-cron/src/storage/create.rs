//! Atomic admission of new and restarted schedules.
use super::CronRow;
use super::adapter::{CronStorage, Value, unbox};
use crate::{
    CronError, NewSchedule, Schedule, ScheduleName, StoreError, StoreErrorKind,
    StoreOperationContext, Timestamp, store_core,
};
use sc_storage::{
    StorageError, StorageRow, StorageValue, Transaction, TransactionMode, TransactionSpec,
};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::{Arc, atomic::AtomicBool};

pub(crate) enum Admission {
    Written(Box<CronRow>),
    Active,
    Limit(u64, usize),
    GenerationExhausted,
    IdExhausted,
    Missing,
}
#[derive(Clone, Copy)]
pub(crate) enum Mode {
    Create,
    Replace(bool),
}

fn invalid_result() -> CronError {
    StoreError::new(StoreErrorKind::Other, "transaction result type mismatch").into()
}
pub(crate) fn new_row(
    schedule: &NewSchedule,
    created_at: Timestamp,
    mode: Mode,
    flags: &[(ScheduleName, bool)],
) -> Result<CronRow, CronError> {
    if matches!(mode, Mode::Replace(_))
        && store_core::replace_flags_include_schedule(&schedule.spec.name, flags)
    {
        return Err(CronError::InvalidSpec(
            "flags include the replaced schedule".into(),
        ));
    }
    schedule.spec.validate_environment()?;
    let (kind, module, source) = schedule.spec.hook.stored();
    let row = CronRow {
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
        last_occurrence_at: None,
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
    };
    store_core::schedule_from_row(row.clone())
        .map_err(|_| CronError::InvalidSpec("schedule cannot be represented in storage".into()))?;
    Ok(row)
}

// The two storage ports perform the same atomic admission sequence; only
// waiting for each storage operation differs.
macro_rules! admit_attempt {
    ($tx:ident, $template:expr, $mode:expr, $max:expr, $load:expr, $mutated:expr, $wait:ident) => {{
        use crate::storage::create::{Admission, Mode, Sequence};
        use crate::{CronRow, store_core};
        use sc_storage::{Filter, StorageValue};
        use std::num::NonZeroU32;
        let Some(flags) = $wait!($load)? else {
            return Ok(Admission::Missing);
        };
        let existing = $wait!($tx.read_where::<CronRow>(
            &store_core::name_filter(&$template.name)?,
            &store_core::id_order(false)?,
            NonZeroU32::MIN
        ))?
        .pop();
        let active = store_core::row_is_active(existing.as_ref());
        if active && matches!($mode, Mode::Create) {
            return Ok(Admission::Active);
        }
        if !active && let Some(limit) = $max {
            let count = $wait!($tx.count::<CronRow>(&store_core::active_filter()?))?;
            if store_core::row_limit_reached(count, limit) {
                return Ok(Admission::Limit(count, limit.get()));
            }
        }
        let mut row = $template.clone();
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
            $mutated.store(true, std::sync::atomic::Ordering::Release);
            $wait!($tx.write(&row))?;
        } else {
            let sequence =
                $wait!($tx.read::<Sequence>(&[StorageValue::Integer(1)]))?.map(|row| row.last_id);
            let greatest = $wait!($tx.read_where::<CronRow>(
                &Filter::new(vec![])?,
                &store_core::id_order(true)?,
                NonZeroU32::MIN
            ))?
            .pop()
            .map(|row| row.id);
            let Some(id) = greatest.max(sequence).unwrap_or(0).checked_add(1) else {
                return Ok(Admission::IdExhausted);
            };
            row.id = id;
            $mutated.store(true, std::sync::atomic::Ordering::Release);
            $wait!($tx.write(&Sequence { last_id: id }))?;
            $wait!($tx.insert(&row))?;
        }
        for row in flags {
            $wait!($tx.write(&row))?;
        }
        Ok(Admission::Written(Box::new(row)))
    }};
}
#[cfg(feature = "blocking")]
pub(crate) use admit_attempt;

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
        macro_rules! wait {
            ($operation:expr) => {
                $operation.await
            };
        }
        admit_attempt!(
            tx,
            self.row,
            self.mode,
            self.max,
            load_flags(tx, &self.flags),
            self.mutated,
            wait
        )
    }
}
pub(super) async fn load_flags(
    tx: &mut Transaction<'_>,
    flags: &[(ScheduleName, bool)],
) -> Result<Option<Vec<CronRow>>, StorageError> {
    let mut rows = Vec::with_capacity(flags.len());
    let order = store_core::id_order(false)?;
    for (name, enabled) in flags {
        let filter = store_core::active_name_filter(name)?;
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

pub(crate) struct Sequence {
    pub(crate) last_id: i64,
}
impl StorageRow for Sequence {
    const TABLE: &'static str = "sc_cron_sequence";
    const COLUMNS: &'static [&'static str] = &["id", "last_id"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![
            StorageValue::Integer(1),
            StorageValue::Integer(self.last_id),
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match values.as_slice() {
            [StorageValue::Integer(1), StorageValue::Integer(last_id)] if *last_id >= 0 => {
                Ok(Self { last_id: *last_id })
            }
            _ => Err(StorageError::new(
                sc_storage::StorageErrorKind::SchemaMismatch,
                "CRON.SEQUENCE",
                "invalid schedule sequence",
                false,
                "Repair the schedule sequence.",
            )),
        }
    }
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
        let row = new_row(schedule, created_at, mode, flags)?;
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
        admission_result(unbox(value)?, &name)
    }
}
pub(crate) fn admission_result(
    result: Admission,
    name: &ScheduleName,
) -> Result<Option<Schedule>, CronError> {
    match result {
        Admission::Written(row) => store_core::schedule_from_row(*row).map(Some),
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
    use crate::store_core::row_limit_reached;
    #[test]
    fn a_finite_cap_above_i64_max_is_compared() {
        let above = u64::try_from(i64::MAX).unwrap() + 1;
        let Some(cap) = usize::try_from(above).ok().and_then(NonZeroUsize::new) else {
            let cap = NonZeroUsize::new(1).unwrap();
            assert!(row_limit_reached(u64::try_from(i64::MAX).unwrap(), cap));
            assert!(row_limit_reached(u64::MAX, cap));
            return;
        };
        assert!(!row_limit_reached(u64::try_from(i64::MAX).unwrap(), cap));
        assert!(row_limit_reached(u64::MAX, cap));
        let ten = NonZeroUsize::new(10).unwrap();
        assert!(row_limit_reached(10, ten));
        assert!(!row_limit_reached(9, ten));
    }
}
