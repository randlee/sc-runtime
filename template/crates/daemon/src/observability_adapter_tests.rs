use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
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

const WAIT: Duration = Duration::from_secs(10);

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

// EOF is an exit event: every fixture owns only threads in its own process,
// and both output handles stay open until that process exits.
const BACKSTOP: Duration = WAIT;
// macOS can otherwise inherit another concurrent fixture's pipe descriptors.
// Hold this only across pipe creation and spawn, never while waiting for a child.
static FIXTURE_SPAWN: Mutex<()> = Mutex::new(());
const READY: &[u8] = b"SC_ADAPTER_CHILD_READY";

#[derive(Debug)]
enum FixtureEvent {
    Ready,
    Eof,
    ReadFailed,
}

#[derive(Debug, PartialEq, Eq)]
enum Completion {
    Eof,
    Expired,
    EarlyEof,
    Backstop,
    ReadFailed,
    Disconnected,
}

trait FixtureProcess {
    fn exited(&mut self) -> std::io::Result<bool>;
    fn terminate(&mut self) -> std::io::Result<()>;
    fn reap(&mut self, join_reader: bool) -> std::io::Result<()>;
}

// Failures from inspection or kill remain failures even when EOF follows.
fn stop_fixture(process: &mut impl FixtureProcess, join_reader: bool) -> Result<(), String> {
    let mut failure = None;
    match process.exited() {
        Ok(true) => {
            return process
                .reap(join_reader)
                .map_err(|_| "fixture cleanup: status inspection failed".into());
        }
        Ok(false) => {}
        Err(_) => failure = Some("fixture cleanup: status inspection failed"),
    }
    if process.terminate().is_err() {
        failure.get_or_insert("fixture cleanup: child kill failed");
        return Err(failure.expect("kill failure").into());
    }
    if process.reap(join_reader).is_err() {
        failure.get_or_insert("fixture cleanup: status inspection failed");
    }
    failure.map_or(Ok(()), |message| Err(message.into()))
}

fn failed_fixture(process: &mut impl FixtureProcess, completion: Completion) -> String {
    let join_reader = matches!(
        completion,
        Completion::ReadFailed | Completion::Disconnected
    );
    match stop_fixture(process, join_reader) {
        Ok(()) if matches!(completion, Completion::Expired) => {
            "fixture timed out; child killed and reaped".into()
        }
        Ok(()) => format!("fixture {completion:?}; child killed and reaped"),
        Err(error) => error,
    }
}

struct FixtureChild {
    child: Child,
    events: mpsc::Receiver<FixtureEvent>,
    output: Arc<Mutex<Vec<u8>>>,
    reader: Option<std::thread::JoinHandle<()>>,
    reaped: bool,
}

impl FixtureChild {
    fn output(&self) -> String {
        String::from_utf8_lossy(&self.output.lock().expect("fixture output lock")).into_owned()
    }
}

impl FixtureProcess for FixtureChild {
    fn exited(&mut self) -> std::io::Result<bool> {
        let exited = self.child.try_wait()?.is_some();
        self.reaped = exited;
        Ok(exited)
    }

    fn terminate(&mut self) -> std::io::Result<()> {
        self.child.kill()
    }

    fn reap(&mut self, join_reader: bool) -> std::io::Result<()> {
        self.child.wait()?;
        self.reaped = true;
        if join_reader && let Some(reader) = self.reader.take() {
            reader
                .join()
                .map_err(|_| std::io::Error::other("fixture output reader panicked"))?;
        }
        Ok(())
    }
}

impl Drop for FixtureChild {
    fn drop(&mut self) {
        if !self.reaped {
            // Failure-only recovery, including panics or a failed cleanup attempt.
            if let Err(error) = self.child.kill() {
                eprintln!(
                    "fixture cleanup: child kill failed: {error}; output: {}",
                    self.output()
                );
                if matches!(self.child.try_wait(), Ok(Some(_))) {
                    self.reaped = true;
                }
            } else {
                if let Err(error) = self.reap(false) {
                    eprintln!(
                        "fixture cleanup: status inspection failed: {error}; output: {}",
                        self.output()
                    );
                }
            }
        }
    }
}

// The injected wait result is the only difference in the timeout regression:
// production waits for output EOF; the regression waits for readiness then expires.
fn wait_fixture_child(
    name: &str,
    completion: impl FnOnce(&mpsc::Receiver<FixtureEvent>) -> Completion,
) -> Result<(), String> {
    let marker = tempfile::tempdir().map_err(|_| "fixture marker directory failed")?;
    let done = marker.path().join("completed");
    let spawn_guard = FIXTURE_SPAWN
        .lock()
        .map_err(|_| "fixture spawn lock poisoned")?;
    let (mut reader, writer) = std::io::pipe().map_err(|_| "fixture output pipe failed")?;
    let stderr = writer
        .try_clone()
        .map_err(|_| "fixture output pipe failed")?;
    let child = Command::new(std::env::current_exe().map_err(|_| "test executable unavailable")?)
        .args(["--exact", name, "--nocapture"])
        .env("SC_ADAPTER_FIXTURE", name)
        .env("SC_ADAPTER_FIXTURE_DONE", &done)
        .stdin(Stdio::piped())
        .stdout(Stdio::from(writer))
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(|_| "fixture child could not start")?;
    drop(spawn_guard);
    let (sender, events) = mpsc::channel();
    let output = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&output);
    // Install the guard before creating the reader thread, so a spawn panic
    // cannot leave the child unowned.
    let mut child = FixtureChild {
        child,
        events,
        output,
        reader: None,
        reaped: false,
    };
    child.reader = Some(std::thread::spawn(move || {
        let mut buf = [0; 4096];
        let mut ready = false;
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let mut output = captured.lock().expect("fixture output lock");
                    output.extend_from_slice(&buf[..n]);
                    if !ready && output.windows(READY.len()).any(|window| window == READY) {
                        ready = true;
                        let _ = sender.send(FixtureEvent::Ready);
                    }
                }
                Err(error) => {
                    captured
                        .lock()
                        .expect("fixture output lock")
                        .extend_from_slice(error.to_string().as_bytes());
                    let _ = sender.send(FixtureEvent::ReadFailed);
                    return;
                }
            }
        }
        let _ = sender.send(FixtureEvent::Eof);
    }));
    let completion = completion(&child.events);
    if matches!(completion, Completion::EarlyEof) {
        child.reap(true).map_err(|error| {
            format!(
                "fixture status inspection failed: {error}; output: {}",
                child.output()
            )
        })?;
        return Err(format!(
            "fixture exited before readiness; output: {}",
            child.output()
        ));
    }
    if !matches!(completion, Completion::Eof) {
        let message = failed_fixture(&mut child, completion);
        return Err(format!("{message}; output: {}", child.output()));
    }
    let status = child
        .child
        .wait()
        .map_err(|_| "fixture status inspection failed")?;
    child.reaped = true;
    if let Some(reader) = child.reader.take() {
        reader.join().map_err(|_| "fixture output reader failed")?;
    }
    if !status.success() {
        return Err(format!("fixture child failed; output: {}", child.output()));
    }
    if std::fs::read(&done).ok().as_deref() != Some(b"completed") {
        return Err(format!(
            "fixture did not execute its exact test; output: {}",
            child.output()
        ));
    }
    Ok(())
}

fn run_fixture_child(name: &str) -> Result<(), String> {
    wait_fixture_child(name, |events| fixture_completion(events, false))
}

fn fixture_completion(events: &mpsc::Receiver<FixtureEvent>, readiness: bool) -> Completion {
    loop {
        match events.recv_timeout(BACKSTOP) {
            Ok(FixtureEvent::Ready) if readiness => return Completion::Expired,
            Ok(FixtureEvent::Ready) => continue,
            Ok(FixtureEvent::Eof) if readiness => return Completion::EarlyEof,
            Ok(FixtureEvent::Eof) => return Completion::Eof,
            Ok(FixtureEvent::ReadFailed) => return Completion::ReadFailed,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Completion::Disconnected,
            Err(mpsc::RecvTimeoutError::Timeout) => return Completion::Backstop,
        }
    }
}

fn bounded_fixture(name: &str, scenario: fn()) {
    if std::env::var("SC_ADAPTER_FIXTURE").ok().as_deref() == Some(name) {
        scenario();
        let done = std::env::var_os("SC_ADAPTER_FIXTURE_DONE").expect("completion marker");
        std::fs::write(done, b"completed").expect("fixture completion");
    } else {
        run_fixture_child(name).expect("bounded real logger fixture");
    }
}

#[test]
fn fixture_timeout_kills_and_reaps_child() {
    const NAME: &str = "observability::adapter_tests::fixture_timeout_kills_and_reaps_child";
    if std::env::var("SC_ADAPTER_FIXTURE").ok().as_deref() == Some(NAME) {
        std::io::stdout().write_all(READY).expect("ready signal");
        std::io::stdout().flush().expect("flush ready signal");
        let mut byte = [0];
        let _ = std::io::stdin().read(&mut byte);
        panic!("fixture stdin closed before termination");
    }
    let error = wait_fixture_child(NAME, |events| fixture_completion(events, true)).unwrap_err();
    assert!(
        error.contains("fixture timed out; child killed and reaped"),
        "{error}"
    );
    assert!(error.contains("SC_ADAPTER_CHILD_READY"), "{error}");
}

#[test]
fn cleanup_preserves_inspection_and_kill_failure_after_observed_exit() {
    struct FaultProcess {
        initial: Option<std::io::Result<bool>>,
        kill_failed: bool,
        terminated: bool,
        reaped: bool,
    }
    impl FixtureProcess for FaultProcess {
        fn exited(&mut self) -> std::io::Result<bool> {
            self.initial.take().expect("initial observation")
        }
        fn terminate(&mut self) -> std::io::Result<()> {
            self.terminated = true;
            if self.kill_failed {
                Err(std::io::Error::other("injected kill failure"))
            } else {
                Ok(())
            }
        }
        fn reap(&mut self, _join_reader: bool) -> std::io::Result<()> {
            self.reaped = true;
            Ok(())
        }
    }
    for (initial, kill_failed, expected) in [
        (
            Err(std::io::Error::other("injected status failure")),
            false,
            "fixture cleanup: status inspection failed",
        ),
        (Ok(false), true, "fixture cleanup: child kill failed"),
    ] {
        let mut process = FaultProcess {
            initial: Some(initial),
            kill_failed,
            terminated: false,
            reaped: false,
        };
        assert_eq!(stop_fixture(&mut process, false).unwrap_err(), expected);
        assert!(process.terminated);
        assert_eq!(process.reaped, !kill_failed);
    }
}

#[test]
fn channel_reports_read_failure_and_disconnection() {
    #[derive(Default)]
    struct ChildState {
        killed: bool,
        reaped: bool,
        reader_joined: bool,
    }
    impl FixtureProcess for ChildState {
        fn exited(&mut self) -> std::io::Result<bool> {
            Ok(false)
        }
        fn terminate(&mut self) -> std::io::Result<()> {
            self.killed = true;
            Ok(())
        }
        fn reap(&mut self, join_reader: bool) -> std::io::Result<()> {
            self.reaped = true;
            self.reader_joined = join_reader;
            Ok(())
        }
    }
    let (sender, receiver) = mpsc::channel();
    sender
        .send(FixtureEvent::ReadFailed)
        .expect("send injected failure");
    let mut child = ChildState::default();
    let message = failed_fixture(&mut child, fixture_completion(&receiver, false));
    assert_eq!(message, "fixture ReadFailed; child killed and reaped");
    assert!(child.killed && child.reaped && child.reader_joined);
    drop(sender);
    let mut child = ChildState::default();
    let message = failed_fixture(&mut child, fixture_completion(&receiver, false));
    assert_eq!(message, "fixture Disconnected; child killed and reaped");
    assert!(child.killed && child.reaped && child.reader_joined);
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
    let error = logger
        .flush_with_timeout(WAIT)
        .expect_err("writer receiver is disconnected");
    let detail = format!("{error:?}");
    assert!(
        detail.contains("writer thread is not available for flush")
            || detail.contains("writer thread disconnected during flush"),
        "unexpected flush failure: {error:?}"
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
