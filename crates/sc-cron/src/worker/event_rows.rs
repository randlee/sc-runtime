//! Canonical event construction and best-effort emission.
use super::{event_record, terminal_event};
use crate::events::Event;
pub(crate) use crate::events::emit;
use crate::{CronError, RunOutcome, Schedule};
use sc_command::observability::SharedCanonicalLog;
use sc_observability_types::{CorrelationId, LogEvent};

pub(crate) fn log(
    logger: &SharedCanonicalLog,
    event: Event,
    schedule: Option<&Schedule>,
    fields: serde_json::Value,
    correlation: Option<&CorrelationId>,
) {
    emit(
        logger,
        event_record(logger.service_name().clone(), event, schedule, fields),
        correlation,
    );
}

/// Shared completion classification; persistence and retry ownership stay with the caller.
pub(crate) fn recording_event(
    service: sc_observability_types::ServiceName,
    schedule: &Schedule,
    outcome: &RunOutcome,
    result: Result<bool, CronError>,
    events: [Event; 3],
    operation: &str,
) -> Option<LogEvent> {
    let [finished, fenced, failed] = events;
    match result {
        Ok(true) => terminal_event(service, finished, schedule, outcome),
        Ok(false) => event_record(
            service,
            fenced,
            Some(schedule),
            serde_json::json!({"operation": operation}),
        ),
        Err(error) => event_record(
            service,
            failed,
            Some(schedule),
            serde_json::json!({"error": error.to_string()}),
        ),
    }
}
