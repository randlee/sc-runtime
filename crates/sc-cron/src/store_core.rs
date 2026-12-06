//! Decisions and mappings shared by the cron storage implementations.
use crate::{
    CronError, CronExpr, CronRow, Generation, HookTarget, RunOutcome, RunTimeout, Schedule,
    ScheduleId, ScheduleName, ScheduleQuery, ScheduleSelection, ScheduleSpec, StoreError,
    StoreErrorKind, Timestamp,
};
use sc_storage::{Condition, Filter, FilterOperator, Order, StorageError, StorageValue};
use std::num::{NonZeroU32, NonZeroUsize};

pub(crate) fn warn_corrupt(
    warned: &std::sync::Mutex<std::collections::HashSet<i64>>,
    logger: impl FnOnce() -> sc_command::observability::SharedCanonicalLog,
    id: Option<i64>,
    name: Option<&str>,
    error: &CronError,
) {
    if let Some(id) = id
        && !warned
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id)
    {
        return;
    }
    let logger = logger();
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
    crate::events::emit(&logger, event, None);
}

pub(crate) fn row_is_active(found: Option<&CronRow>) -> bool {
    found.is_some_and(|row| row.ended_at.is_none())
}

pub(crate) fn row_limit_reached(count: u64, limit: NonZeroUsize) -> bool {
    u128::from(count) >= limit.get() as u128
}

pub(crate) fn generation_is_current(row: &CronRow, generation: Generation) -> bool {
    row.ended_at.is_none() && row.generation == i64::from(generation.get())
}

pub(crate) fn replace_flags_include_schedule(
    schedule: &ScheduleName,
    flags: &[(ScheduleName, bool)],
) -> bool {
    flags.iter().any(|(name, _)| name == schedule)
}

pub(crate) fn id_order(descending: bool) -> Result<Order, StorageError> {
    Order::new::<CronRow>("id", descending)
}

pub(crate) fn created_order() -> Result<Order, StorageError> {
    Order::new::<CronRow>("created_at", false)
}

pub(crate) fn name_filter(name: &str) -> Result<Filter, StorageError> {
    Filter::new(vec![Condition::new::<CronRow>(
        "name",
        FilterOperator::Eq,
        vec![StorageValue::Text(name.into())],
    )?])
}

pub(crate) fn active_filter() -> Result<Filter, StorageError> {
    Filter::new(vec![Condition::is_null::<CronRow>("ended_at")?])
}

pub(crate) fn active_name_filter(name: &ScheduleName) -> Result<Filter, StorageError> {
    Filter::new(vec![
        Condition::new::<CronRow>(
            "name",
            FilterOperator::Eq,
            vec![StorageValue::Text(name.as_str().into())],
        )?,
        Condition::is_null::<CronRow>("ended_at")?,
    ])
}

pub(crate) fn schedule_page(items: Vec<Schedule>, more: bool) -> crate::SchedulePage {
    let next_after_id = if more {
        items.last().map(|row| row.id)
    } else {
        None
    };
    crate::SchedulePage {
        items,
        next_after_id,
    }
}

pub(crate) fn query_cursor(query: &ScheduleQuery) -> Result<i64, CronError> {
    match query.after_id {
        Some(id) => i64::try_from(id.get())
            .ok()
            .filter(|id| *id > 0)
            .ok_or_else(|| CronError::InvalidSpec("invalid query cursor".into())),
        None => Ok(0),
    }
}

pub(crate) fn query_limit(query: &ScheduleQuery) -> Result<NonZeroU32, CronError> {
    if !(1..=crate::constants::MAX_QUERY_LIMIT).contains(&query.limit) {
        return Err(CronError::InvalidSpec(format!(
            "query limit must be 1..={}",
            crate::constants::MAX_QUERY_LIMIT
        )));
    }
    NonZeroU32::new(query.limit + 1)
        .ok_or_else(|| CronError::InvalidSpec("invalid query limit".into()))
}

pub(crate) fn query_filter(query: &ScheduleQuery, after: i64) -> Result<Filter, StorageError> {
    let mut conditions = vec![Condition::new::<CronRow>(
        "id",
        FilterOperator::Gt,
        vec![StorageValue::Integer(after)],
    )?];
    match query.selection {
        ScheduleSelection::Active => conditions.push(Condition::is_null::<CronRow>("ended_at")?),
        ScheduleSelection::Ended => conditions.push(Condition::is_not_null::<CronRow>("ended_at")?),
        ScheduleSelection::All => {}
    }
    if let Some(name) = &query.name {
        conditions.push(Condition::new::<CronRow>(
            "name",
            FilterOperator::Eq,
            vec![StorageValue::Text(name.as_str().to_owned())],
        )?);
    }
    Filter::new(conditions)
}

pub(crate) fn schedule_from_row(row: CronRow) -> Result<Schedule, CronError> {
    let id = row.id;
    let corrupt = |what: String| -> CronError {
        StoreError::new(
            StoreErrorKind::Corrupt,
            format!("sc_cron_schedule id {id}: {what}"),
        )
        .into()
    };
    let field = |name: &str, error: CronError| corrupt(format!("{name}: {error}"));
    let stamp = |name: &str, text: &str| -> Result<Timestamp, CronError> {
        text.parse().map_err(|error| field(name, error))
    };
    let optional_stamp = |name: &str, text: Option<&str>| -> Result<Option<Timestamp>, CronError> {
        text.map(|text| stamp(name, text)).transpose()
    };
    let duration = |value: i64, name: &str| {
        u64::try_from(value)
            .map(std::time::Duration::from_millis)
            .map_err(|_negative| corrupt(format!("{name} is negative")))
    };
    let payload = serde_json::from_str(&row.payload)
        .map_err(|error| corrupt(format!("payload is not JSON: {error}")))?;
    let last_outcome = row
        .last_outcome
        .as_deref()
        .map(|text| {
            RunOutcome::from_stored(text)
                .ok_or_else(|| corrupt(format!("unknown outcome {text:?}")))
        })
        .transpose()?;
    let timeout = duration(row.timeout_ms, "timeout_ms")?;
    let schedule = Schedule {
        id: ScheduleId::new(
            u64::try_from(id).map_err(|_negative| corrupt("id is negative".into()))?,
        ),
        generation: u32::try_from(row.generation)
            .ok()
            .and_then(Generation::new)
            .ok_or_else(|| corrupt("generation is out of range".into()))?,
        spec: ScheduleSpec {
            name: ScheduleName::new(row.name).map_err(|error| field("name", error))?,
            expr: CronExpr::parse(&row.expr).map_err(|error| field("expr", error))?,
            timeout: RunTimeout::new(timeout).map_err(|error| field("timeout_ms", error))?,
            payload,
            environment: crate::HookEnvironment::decode(&row.hook_environment)
                .map_err(|_| corrupt("invalid hook environment".into()))?,
            hook: HookTarget::from_stored(&row.hook_kind, &row.hook_module, &row.hook_source)
                .map_err(|error| corrupt(format!("hook: {error}")))?,
        },
        jitter: duration(row.jitter_ms, "jitter_ms")?,
        created_at: stamp("created_at", &row.created_at)?,
        next_run_at: optional_stamp("next_run_at", row.next_run_at.as_deref())?,
        last_run_at: optional_stamp("last_run_at", row.last_run_at.as_deref())?,
        last_occurrence_at: optional_stamp(
            "last_occurrence_at",
            row.last_occurrence_at.as_deref(),
        )?,
        last_outcome,
        ended_at: optional_stamp("ended_at", row.ended_at.as_deref())?,
        stop_reason: row.stop_reason,
        enabled: match row.enabled {
            0 => false,
            1 => true,
            other => return Err(corrupt(format!("enabled is {other}, not 0 or 1"))),
        },
    };
    schedule
        .spec
        .validate_environment()
        .map_err(|_| corrupt("invalid hook environment pairing".into()))?;
    Ok(schedule)
}
