use std::sync::{Arc, Mutex, mpsc};

use super::LoggerAdapter;
use hexide_testing::{GatePass, HANG_GUARD, HangGuard, gate, recv_guarded};
use sc_command::observability::CanonicalLog;
use sc_observability::v2::{LogSink, Logger, LoggerConfig, SinkRegistration};
use sc_observability_types::{
    ActionName, CorrelationId, Level, LogEvent, ProcessIdentity, SchemaVersion, ServiceName,
    SinkHealth, SinkHealthState, SinkName, TargetCategory, Timestamp,
    constants::OBSERVATION_ENVELOPE_VERSION, v2::LogSinkError,
};

fn event(service: ServiceName) -> LogEvent {
    LogEvent {
        version: SchemaVersion::new(OBSERVATION_ENVELOPE_VERSION).expect("version"),
        timestamp: Timestamp::UNIX_EPOCH,
        level: Level::Info,
        service,
        target: TargetCategory::new("http.server").expect("target"),
        action: ActionName::new("request.start").expect("action"),
        message: None,
        identity: ProcessIdentity::default(),
        trace: None,
        request_id: Some(CorrelationId::new("request-123").expect("id")),
        correlation_id: None,
        outcome: None,
        diagnostic: None,
        state_transition: None,
        fields: serde_json::Map::new(),
    }
}

fn health() -> SinkHealth {
    SinkHealth {
        name: SinkName::new("adapter-test").expect("sink name"),
        state: SinkHealthState::Healthy,
        last_error: None,
    }
}

struct RecordingSink(Mutex<Vec<LogEvent>>);
impl LogSink for RecordingSink {
    fn write(&self, event: &LogEvent) -> Result<(), LogSinkError> {
        self.0.lock().expect("recording lock").push(event.clone());
        Ok(())
    }
    fn health(&self) -> SinkHealth {
        health()
    }
}

fn logger(root: &std::path::Path, sink: Arc<dyn LogSink>, capacity: usize) -> Arc<Logger> {
    let name = ServiceName::new("adapter-service").expect("service");
    let mut config = LoggerConfig::default_for(name, root.to_path_buf());
    config.enable_file_sink = false;
    config.enable_console_sink = false;
    config.queue_capacity = capacity;
    let mut builder = Logger::builder(config).expect("builder");
    builder.register_sink(SinkRegistration::typed(sink));
    Arc::new(builder.build().expect("logger"))
}

#[test]
#[allow(
    deprecated,
    reason = "the pinned 1.5.0 shutdown diagnostic is the contract under test"
)]
fn forwards_real_events_and_native_shutdown_error() {
    let _guard = HangGuard::new();
    let root = tempfile::tempdir().expect("temp root");
    let sink = Arc::new(RecordingSink(Mutex::new(Vec::new())));
    let logger = logger(root.path(), sink.clone(), 8);
    let adapter = LoggerAdapter {
        logger: Arc::clone(&logger),
    };
    assert_eq!(adapter.service_name(), logger.service_name());
    let original = event(adapter.service_name().clone());
    adapter.emit(original.clone()).expect("admitted");
    logger.flush_with_timeout(HANG_GUARD).expect("owner flush");
    let events = sink.0.lock().expect("recording lock");
    assert_eq!(events.len(), 1);
    assert_eq!(
        serde_json::to_value(&events[0]).expect("wire"),
        serde_json::to_value(original).expect("wire")
    );
    drop(events);
    logger
        .shutdown_with_timeout(HANG_GUARD)
        .expect("owner shutdown");
    let emitted = adapter
        .emit(event(adapter.service_name().clone()))
        .expect_err("closed");
    let direct = logger
        .try_log(event(logger.service_name().clone()))
        .expect_err("closed");
    assert_eq!(emitted.diagnostic().code, direct.diagnostic().code);
    assert_eq!(
        emitted.diagnostic().code,
        sc_observability::error_codes::LOGGER_SHUTDOWN
    );
}

struct BlockingSink(GatePass);
impl LogSink for BlockingSink {
    fn write(&self, _event: &LogEvent) -> Result<(), LogSinkError> {
        self.0.pass();
        Ok(())
    }
    fn health(&self) -> SinkHealth {
        health()
    }
}

#[test]
fn saturated_real_queue_rejects_without_waiting_for_sink() {
    let _guard = HangGuard::new();
    let root = tempfile::tempdir().expect("temp root");
    let (pass, control) = gate();
    let sink = Arc::new(BlockingSink(pass));
    let logger = logger(root.path(), sink, 1);
    // Drop the control before Logger on failure so its writer cannot remain blocked.
    let blocked_writer = control;
    let adapter = Arc::new(LoggerAdapter {
        logger: Arc::clone(&logger),
    });
    adapter
        .emit(event(adapter.service_name().clone()))
        .expect("initial admission");
    blocked_writer.wait_entered(&"writer entered sink");
    adapter
        .emit(event(adapter.service_name().clone()))
        .expect("queue slot");
    // Sink remains blocked while this real capacity-one queue rejects admission.
    let error = adapter
        .emit(event(adapter.service_name().clone()))
        .expect_err("queue full");
    assert_eq!(
        error.diagnostic().code,
        sc_observability::error_codes::LOGGER_QUEUE_FULL
    );
    // Both admitted events must pass the sink before shutdown joins the writer.
    blocked_writer.release();
    blocked_writer.release();
    logger
        .shutdown_with_timeout(HANG_GUARD)
        .expect("owner shutdown");
}

struct PanickingSink(mpsc::Sender<()>);

impl LogSink for PanickingSink {
    fn write(&self, _event: &LogEvent) -> Result<(), LogSinkError> {
        let _ = self.0.send(());
        panic!("test-only sink panic terminates the actual writer");
    }
    fn health(&self) -> SinkHealth {
        health()
    }
}

#[test]
fn disconnected_writer_preserves_native_error_context_and_classification() {
    let _guard = HangGuard::new();
    let root = tempfile::tempdir().expect("temp root");
    let (entered_tx, entered_rx) = mpsc::channel();
    let logger = logger(root.path(), Arc::new(PanickingSink(entered_tx)), 8);
    let adapter = LoggerAdapter {
        logger: Arc::clone(&logger),
    };
    adapter
        .emit(event(adapter.service_name().clone()))
        .expect("initial admission");
    recv_guarded(&entered_rx, &"writer entered panicking sink");
    // This real failed flush synchronizes with receiver disconnection after unwind.
    let flush = logger
        .flush_with_timeout(HANG_GUARD)
        .expect_err("writer receiver is disconnected");
    assert_eq!(
        flush.diagnostic().code,
        sc_observability::error_codes::LOGGER_WRITER_DEGRADED
    );
    let direct = logger
        .try_log(event(logger.service_name().clone()))
        .expect_err("native disconnect");
    let forwarded = adapter
        .emit(event(adapter.service_name().clone()))
        .expect_err("forwarded disconnect");
    assert!(matches!(
        forwarded,
        sc_observability_types::v2::EventError::Routing { .. }
    ));
    assert_eq!(
        forwarded.diagnostic().code,
        sc_observability::error_codes::LOGGER_WRITER_DEGRADED
    );
    assert_eq!(
        forwarded.failure_classification(),
        direct.failure_classification()
    );
    let mut expected = serde_json::to_value(direct.diagnostic()).expect("native diagnostic");
    let mut actual = serde_json::to_value(forwarded.diagnostic()).expect("forwarded diagnostic");
    // Native admissions create separate timestamps; all native context is unchanged.
    expected.as_object_mut().unwrap().remove("timestamp");
    actual.as_object_mut().unwrap().remove("timestamp");
    assert_eq!(actual, expected);
    assert_eq!(
        forwarded.diagnostic().message,
        "writer thread disconnected while admitting non-blocking log work"
    );
    drop(adapter);
    logger
        .shutdown_with_timeout(HANG_GUARD)
        .expect("shutdown after writer disconnect");
}

#[test]
fn panic_mapping_is_fixed_and_value_free() {
    let error = super::admission_panicked();
    assert!(matches!(
        error,
        sc_observability_types::v2::EventError::Routing { .. }
    ));
    assert_eq!(
        error.diagnostic().code.as_str(),
        "DAEMON.OBSERVABILITY_ADMISSION_PANIC"
    );
    assert_eq!(error.diagnostic().message, "Logging admission panicked.");
}

struct PanickingRedactor;

impl sc_observability::Redactor for PanickingRedactor {
    fn redact(&self, _key: &str, _value: &mut serde_json::Value) {
        panic!("test-only secret panic payload");
    }
}

#[test]
fn real_try_log_unwind_becomes_fixed_error_without_payload() {
    let root = tempfile::tempdir().expect("temp root");
    let service = ServiceName::new("adapter-service").expect("service");
    let mut config = LoggerConfig::default_for(service, root.path().to_path_buf());
    config.enable_file_sink = true;
    config.enable_console_sink = false;
    config
        .redaction
        .custom_redactors
        .push(Box::new(PanickingRedactor));
    let logger = Arc::new(
        Logger::builder(config)
            .expect("builder")
            .build()
            .expect("logger"),
    );
    let adapter = LoggerAdapter {
        logger: Arc::clone(&logger),
    };
    let mut event = event(adapter.service_name().clone());
    event
        .fields
        .insert("secret-field".into(), serde_json::json!("secret value"));
    let error = adapter.emit(event).expect_err("unwind must be contained");
    assert_eq!(
        error.diagnostic().code.as_str(),
        "DAEMON.OBSERVABILITY_ADMISSION_PANIC"
    );
    assert_eq!(error.diagnostic().message, "Logging admission panicked.");
    let wire = serde_json::to_string(&error.diagnostic()).expect("diagnostic");
    for secret in [
        "secret-field",
        "secret value",
        "test-only secret panic payload",
    ] {
        assert!(
            !wire.contains(secret),
            "returned diagnostic must be value-free"
        );
    }
    drop(adapter);
    logger
        .shutdown_with_timeout(HANG_GUARD)
        .expect("owner shutdown");
}
