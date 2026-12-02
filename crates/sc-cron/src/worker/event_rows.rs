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
    use sc_observability_types::{
        ActionName, ErrorCode, ErrorContext, LogEvent, OBSERVATION_SCHEMA_VERSION, OutcomeLabel,
        ProcessIdentity, Remediation, TargetCategory, Timestamp,
    };
    let (target, action, level, outcome, code) = row;
    let (Ok(target), Ok(action)) = (TargetCategory::new(target), ActionName::new(action)) else {
        return None;
    };
    let mut fields = fields.as_object().cloned().unwrap_or_default();
    if let Some(schedule) = schedule {
        fields.insert("schedule".into(), schedule.id.to_string().into());
    }
    let timestamp = Timestamp::now_utc();
    let diagnostic = code.map(|code| {
        let context = ErrorContext::new(
            ErrorCode::new_static(code),
            action.as_str(),
            Remediation::recoverable(recovery, [] as [&str; 0]),
        );
        let mut diagnostic = context.diagnostic().clone();
        diagnostic.timestamp = timestamp;
        diagnostic
    });
    Some(LogEvent {
        version: (*OBSERVATION_SCHEMA_VERSION).clone(),
        timestamp,
        level,
        service,
        target,
        action,
        message: None,
        identity: ProcessIdentity::default(),
        trace: None,
        request_id: None,
        correlation_id: None,
        outcome: outcome.and_then(|label| OutcomeLabel::new(label).ok()),
        diagnostic,
        state_transition: None,
        fields,
    })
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
