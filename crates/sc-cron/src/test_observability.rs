#![cfg(test)]
use sc_command::observability::RecordingCanonicalLog;
use sc_observability_types::{Level, LogEvent, ServiceName};
use std::sync::Arc;

pub(crate) fn recorder() -> Arc<RecordingCanonicalLog> {
    Arc::new(RecordingCanonicalLog::new(
        ServiceName::new("component-test").unwrap(),
    ))
}

pub(crate) fn row(
    event: &LogEvent,
    target: &str,
    action: &str,
    level: Level,
    outcome: &str,
    code: &str,
) {
    assert_eq!(event.target.as_str(), target);
    assert_eq!(event.action.as_str(), action);
    assert_eq!(event.level, level);
    assert_eq!(event.outcome.as_ref().unwrap().as_str(), outcome);
    let diagnostic = event.diagnostic.as_ref().unwrap();
    assert_eq!(diagnostic.code.as_str(), code);
    assert_eq!(diagnostic.timestamp, event.timestamp);
    assert!(!event.fields.contains_key("code"));
    assert_eq!(event.service.as_str(), "component-test");
    assert!(event.trace.is_none() && event.state_transition.is_none());
}
