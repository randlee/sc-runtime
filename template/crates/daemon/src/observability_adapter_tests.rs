use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use super::LoggerAdapter;
use sc_command::observability::CanonicalLog;
use sc_observability::v2::{LogSink, Logger, LoggerConfig, SinkRegistration};
use sc_observability_types::{
    ActionName, CorrelationId, Level, LogEvent, ProcessIdentity, SchemaVersion, ServiceName,
    SinkHealth, SinkHealthState, SinkName, TargetCategory, Timestamp,
    constants::OBSERVATION_ENVELOPE_VERSION, v2::LogSinkError,
};

const WAIT: Duration = HANG_GUARD;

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
    let root = tempfile::tempdir().expect("temp root");
    let sink = Arc::new(RecordingSink(Mutex::new(Vec::new())));
    let logger = logger(root.path(), sink.clone(), 8);
    let adapter = LoggerAdapter {
        logger: Arc::clone(&logger),
    };
    assert_eq!(adapter.service_name(), logger.service_name());
    let original = event(adapter.service_name().clone());
    adapter.emit(original.clone()).expect("admitted");
    logger.flush().expect("owner flush");
    let events = sink.0.lock().expect("recording lock");
    assert_eq!(events.len(), 1);
    assert_eq!(
        serde_json::to_value(&events[0]).expect("wire"),
        serde_json::to_value(original).expect("wire")
    );
    drop(events);
    logger.shutdown().expect("owner shutdown");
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

struct BlockingSink {
    entered: mpsc::Sender<()>,
    release: Mutex<mpsc::Receiver<()>>,
}
impl LogSink for BlockingSink {
    fn write(&self, _event: &LogEvent) -> Result<(), LogSinkError> {
        let _ = self.entered.send(());
        let _ = self.release.lock().expect("release lock").recv();
        Ok(())
    }
    fn health(&self) -> SinkHealth {
        health()
    }
}

// A failure-only guard for a fixture that never returns.
const HANG_GUARD: Duration = Duration::from_secs(1800);
const READY: &[u8] = b"SC_ADAPTER_CHILD_READY";

fn kill_fixture(pid: u32) -> Result<std::process::Child, String> {
    // On the failure path, wait() may reap just after the guard fires and
    // before this numeric PID is signalled; PID reuse in that interval is not
    // ruled out by std::process. The owner accepts this limitation.
    let mut command = if cfg!(windows) {
        let mut command = Command::new("taskkill");
        command.args(["/PID", &pid.to_string(), "/T", "/F"]);
        command
    } else {
        let mut command = Command::new("kill");
        command.args(["-KILL", &pid.to_string()]);
        command
    };
    command
        .spawn()
        .map_err(|error| format!("fixture kill failed: {error}"))
}

fn reap_fixture(
    finished: &mpsc::Receiver<std::io::Result<std::process::ExitStatus>>,
    waiter: std::thread::JoinHandle<()>,
    reader: Option<std::thread::JoinHandle<()>>,
    kill: impl FnOnce() -> Result<std::process::Child, String>,
) -> Result<(std::process::ExitStatus, String), String> {
    let (status, action, kill_report) = match finished.try_recv() {
        Ok(status) => (status, "child already exited; reaped", None),
        Err(mpsc::TryRecvError::Empty) => {
            let killer = kill();
            let completion = finished.recv_timeout(HANG_GUARD);
            // A single nonblocking check reports the signal utility's state;
            // target completion above is the physical-reap witness.
            let kill_report = killer.map(|mut child| {
                format!("kill command pid {}: {:?}", child.id(), child.try_wait())
            });
            let status = completion.map_err(|error| {
                format!("fixture completion failed: {error}; kill result: {kill_report:?}")
            })?;
            (status, "kill requested; child reaped", Some(kill_report))
        }
        Err(error) => return Err(format!("fixture completion failed: {error}")),
    };
    let status = status.map_err(|error| format!("fixture wait failed: {error}"))?;
    waiter
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
    if let Some(reader) = reader {
        reader
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
    }
    let report = match kill_report {
        Some(report) => format!("{action}; kill result: {}", report?),
        None => action.into(),
    };
    Ok((status, report))
}

fn wait_fixture_child(
    name: &str,
    stop_on_ready: bool,
) -> Result<(std::process::ExitStatus, String), String> {
    let marker =
        tempfile::tempdir().map_err(|error| format!("fixture marker directory: {error}"))?;
    let done = marker.path().join("completed");
    let mut command = Command::new(std::env::current_exe().map_err(|error| error.to_string())?);
    command
        .args(["--exact", name, "--nocapture"])
        .env("SC_ADAPTER_FIXTURE", name)
        .env("SC_ADAPTER_FIXTURE_DONE", &done)
        .stdin(Stdio::piped());
    if stop_on_ready {
        command.stdout(Stdio::piped());
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("fixture start failed: {error}"))?;
    let pid = child.id();
    let _stdin = child.stdin.take();
    let ready = child.stdout.take().map(|mut stdout| {
        let (sender, receiver) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut seen = Vec::new();
            let mut chunk = [0; 256];
            while let Ok(size) = stdout.read(&mut chunk) {
                if size == 0 {
                    break;
                }
                seen.extend_from_slice(&chunk[..size]);
                if seen.windows(READY.len()).any(|window| window == READY) {
                    let _ = sender.send(());
                    return;
                }
            }
        });
        (receiver, reader)
    });
    let (sender, finished) = mpsc::channel();
    let waiter = std::thread::spawn(move || {
        let _ = sender.send(child.wait());
    });
    let forced = if let Some((ready, reader)) = ready {
        if let Err(error) = ready.recv_timeout(HANG_GUARD) {
            let cleanup = reap_fixture(&finished, waiter, Some(reader), || kill_fixture(pid));
            return Err(format!(
                "fixture readiness failed for pid {pid}: {error}; {}",
                cleanup
                    .map(|(_, report)| report)
                    .unwrap_or_else(|error| error)
            ));
        }
        reader
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
        true
    } else {
        false
    };
    let result = if forced {
        Err(mpsc::RecvTimeoutError::Timeout)
    } else {
        finished.recv_timeout(HANG_GUARD)
    };
    let status = match result {
        Ok(status) => status.map_err(|error| format!("fixture wait failed: {error}"))?,
        Err(error) => {
            let cleanup = reap_fixture(&finished, waiter, None, || kill_fixture(pid));
            if forced {
                return cleanup;
            }
            return Err(format!(
                "fixture guard expired for pid {pid}: {error}; {}",
                cleanup
                    .map(|(_, report)| report)
                    .unwrap_or_else(|error| error)
            ));
        }
    };
    waiter
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
    if !status.success() {
        return Err(format!("fixture child failed: {status}"));
    }
    if std::fs::read(&done).ok().as_deref() != Some(b"completed") {
        return Err("fixture did not execute its exact test".into());
    }
    Ok((status, "child completed".into()))
}

fn bounded_fixture(name: &str, scenario: fn()) {
    if std::env::var("SC_ADAPTER_FIXTURE").ok().as_deref() == Some(name) {
        scenario();
        let done = std::env::var_os("SC_ADAPTER_FIXTURE_DONE").expect("completion marker");
        std::fs::write(done, b"completed").expect("fixture completion");
    } else {
        wait_fixture_child(name, false).expect("bounded real logger fixture");
    }
}

#[test]
fn fixture_guard_kills_and_reaps_ready_child() {
    const NAME: &str = "observability::adapter_tests::fixture_guard_kills_and_reaps_ready_child";
    if std::env::var("SC_ADAPTER_FIXTURE").ok().as_deref() == Some(NAME) {
        std::io::stdout().write_all(READY).expect("ready signal");
        std::io::stdout().flush().expect("flush ready signal");
        let mut byte = [0];
        let _ = std::io::stdin().read(&mut byte);
        panic!("fixture stdin closed before termination");
    }
    let (status, report) = wait_fixture_child(NAME, true).expect("guard cleanup");
    assert!(report.contains("kill requested; child reaped"), "{report}");
    assert!(
        !status.success(),
        "guarded child succeeded: {status}; {report}"
    );
}

#[test]
fn fixture_already_exited_does_not_claim_a_kill() {
    let (sender, finished) = mpsc::channel();
    sender
        .send(Ok(std::process::ExitStatus::default()))
        .unwrap();
    let waiter = std::thread::spawn(|| {});
    let (status, action) = reap_fixture(&finished, waiter, None, || {
        panic!("must not kill an exited child")
    })
    .expect("completed child");
    assert!(status.success());
    assert_eq!(action, "child already exited; reaped");
    assert!(!action.contains("kill"));
}

#[test]
fn fixture_completion_failure_retains_the_kill_error() {
    let (sender, finished) = mpsc::channel();
    let waiter = std::thread::spawn(|| {});
    let error = reap_fixture(&finished, waiter, None, || {
        drop(sender);
        Err("controlled kill failure".into())
    })
    .unwrap_err();
    assert!(error.contains("completion failed"), "{error}");
    assert!(error.contains("controlled kill failure"), "{error}");
}

#[test]
fn fixture_kill_spawn_failure_is_reported_after_target_completion() {
    let (sender, finished) = mpsc::channel();
    let waiter = std::thread::spawn(|| {});
    let error = reap_fixture(&finished, waiter, None, || {
        sender
            .send(Ok(std::process::ExitStatus::default()))
            .unwrap();
        Err("controlled kill spawn failure".into())
    })
    .unwrap_err();
    assert_eq!(error, "controlled kill spawn failure");
}

#[test]
fn fixture_join_preserves_the_original_panic_payload() {
    for waiter_panics in [true, false] {
        let (sender, finished) = mpsc::channel();
        sender
            .send(Ok(std::process::ExitStatus::default()))
            .unwrap();
        let waiter = std::thread::spawn(move || {
            if waiter_panics {
                panic!("original fixture panic");
            }
        });
        let reader =
            (!waiter_panics).then(|| std::thread::spawn(|| panic!("original fixture panic")));
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            reap_fixture(&finished, waiter, reader, || panic!("already exited"))
        }))
        .expect_err("join must propagate the fixture panic");
        assert_eq!(
            panic.downcast_ref::<&str>(),
            Some(&"original fixture panic")
        );
    }
}

#[test]
fn saturated_real_queue_rejects_without_waiting_for_sink() {
    bounded_fixture(
        "observability::adapter_tests::saturated_real_queue_rejects_without_waiting_for_sink",
        saturation_scenario,
    );
}

fn saturation_scenario() {
    let root = tempfile::tempdir().expect("temp root");
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let sink = Arc::new(BlockingSink {
        entered: entered_tx,
        release: Mutex::new(release_rx),
    });
    let logger = logger(root.path(), sink, 1);
    let adapter = Arc::new(LoggerAdapter {
        logger: Arc::clone(&logger),
    });
    adapter
        .emit(event(adapter.service_name().clone()))
        .expect("initial admission");
    entered_rx.recv_timeout(WAIT).expect("writer entered sink");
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
    drop(release_tx);
    logger.shutdown().expect("owner shutdown");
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
    bounded_fixture(
        "observability::adapter_tests::disconnected_writer_preserves_native_error_context_and_classification",
        disconnected_scenario,
    );
}

fn disconnected_scenario() {
    let root = tempfile::tempdir().expect("temp root");
    let (entered_tx, entered_rx) = mpsc::channel();
    let logger = logger(root.path(), Arc::new(PanickingSink(entered_tx)), 8);
    let adapter = LoggerAdapter {
        logger: Arc::clone(&logger),
    };
    adapter
        .emit(event(adapter.service_name().clone()))
        .expect("initial admission");
    entered_rx
        .recv_timeout(WAIT)
        .expect("writer entered panicking sink");
    // This real failed flush synchronizes with receiver disconnection after unwind.
    let flush = logger
        .flush_with_timeout(WAIT)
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
        .shutdown_with_timeout(WAIT)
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
    logger.shutdown().expect("owner shutdown");
}
