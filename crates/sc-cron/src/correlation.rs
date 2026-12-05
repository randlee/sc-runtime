//! Run identity shared by hook and process reporting.

use chrono::{DateTime, Utc};

use crate::Schedule;

pub(crate) type RunCorrelation = Option<sc_observability_types::CorrelationId>;

/// Logical occurrence identity within this scheduler/store domain.
pub(crate) fn run_correlation(schedule: &Schedule, due: Option<DateTime<Utc>>) -> RunCorrelation {
    let due = due?;
    sc_observability_types::CorrelationId::new(format!(
        "cron-s{}-g{}-t{}-n{}",
        schedule.id,
        schedule.generation,
        due.timestamp(),
        due.timestamp_subsec_nanos()
    ))
    .ok()
}
