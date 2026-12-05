//! Canonical event construction and best-effort emission.

use sc_command::observability::SharedCanonicalLog;
use sc_observability_types::{CorrelationId, Level, LogEvent, ServiceName};

use crate::Schedule;

pub(crate) type EventRow = (
    &'static str,
    &'static str,
    Level,
    Option<&'static str>,
    Option<&'static str>,
);

#[cfg(feature = "async")]
/// Fixed event origins: application prose is never used to choose a diagnostic.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Event(pub(crate) EventRow);

#[cfg(feature = "async")]
impl Event {
    pub(crate) const fn new(row: EventRow) -> Self {
        Self(row)
    }
}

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

pub(crate) fn event_row(
    service: ServiceName,
    row: EventRow,
    schedule: Option<&Schedule>,
    fields: serde_json::Value,
    recovery: &'static str,
) -> Option<LogEvent> {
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
