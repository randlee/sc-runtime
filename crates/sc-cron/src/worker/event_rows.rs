//! Canonical event construction and best-effort emission.
use super::{Event, EventRow, event_record, terminal_event};
use crate::{CronError, RunOutcome, Schedule};
use sc_command::observability::SharedCanonicalLog;
use sc_observability_types::{CorrelationId, LogEvent};

pub(crate) fn emit(
    logger: &SharedCanonicalLog,
    event: Option<LogEvent>,
    correlation: Option<&CorrelationId>,
) {
    if let Some(mut event) = event {
        event.correlation_id = correlation.cloned();
        let _ = logger.emit(event);
    }
}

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

pub(crate) fn event_row(
    service: sc_observability_types::ServiceName,
    row: EventRow,
    schedule: Option<&Schedule>,
    fields: serde_json::Value,
    recovery: &'static str,
) -> Option<sc_observability_types::LogEvent> {
    let (target, action, level, outcome, code) = row;
    let mut event = sc_command::observability::event(
        service,
        target,
        action,
        level,
        outcome,
        code.map(|code| (code, action, recovery)),
    )?;
    event.fields = fields.as_object().cloned().unwrap_or_default();
    if let Some(schedule) = schedule {
        event
            .fields
            .insert("schedule".into(), schedule.id.to_string().into());
    }
    Some(event)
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
