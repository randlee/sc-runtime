#![cfg(test)]
use super::*;
use sc_invoke::{EnvSource, Invoker, Invokers, JobEnv, JobKind};
#[path = "tests/memory.rs"]
mod memory;
use memory::MemoryStorage;
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::sync::{Notify, mpsc};
use tokio_util::sync::CancellationToken;

#[test]
fn public_timestamp_is_jiff_timestamp() {
    fn takes_cron(value: crate::Timestamp) -> jiff::Timestamp {
        value
    }
    fn takes_jiff(value: jiff::Timestamp) -> crate::Timestamp {
        value
    }
    let value = jiff::Timestamp::UNIX_EPOCH;
    assert_eq!(takes_jiff(takes_cron(value)), value);
}

#[test]
fn log_levels_deserialize_from_lowercase_config() {
    assert!(matches!(
        serde_json::from_str::<LogLevel>("\"all\""),
        Ok(LogLevel::All)
    ));
    assert!(matches!(
        serde_json::from_str::<LogLevel>("\"errors\""),
        Ok(LogLevel::Errors)
    ));
    assert!(matches!(
        serde_json::from_str::<LogLevel>("\"off\""),
        Ok(LogLevel::Off)
    ));
    assert!(serde_json::from_str::<LogLevel>("\"ALL\"").is_err());
}

struct ManualClock {
    origin: std::time::Instant,
    read: hexide_testing::Now,
    advance_by: hexide_testing::Wait,
    changed: Notify,
    waiting: mpsc::UnboundedSender<(Timestamp, Timestamp)>,
}
impl ManualClock {
    fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<(Timestamp, Timestamp)>) {
        let (waiting, rx) = mpsc::unbounded_channel();
        let (read, advance_by) = hexide_testing::virtual_time();
        (
            Arc::new(Self {
                origin: read(),
                read,
                advance_by,
                changed: Notify::new(),
                waiting,
            }),
            rx,
        )
    }
    fn advance(&self, seconds: i64) {
        (self.advance_by)(Duration::from_secs(seconds.try_into().unwrap())).unwrap();
        self.changed.notify_waiters();
    }
}
#[async_trait::async_trait]
impl Clock for ManualClock {
    fn now(&self) -> Timestamp {
        let elapsed = (self.read)().duration_since(self.origin).as_secs();
        Timestamp::from_second(1_700_000_000 / 60 * 60 + i64::try_from(elapsed).unwrap()).unwrap()
    }
    async fn sleep_until(&self, t: Timestamp) {
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            self.waiting.send((self.now(), t)).unwrap();
            if self.now() >= t {
                return;
            }
            changed.await;
        }
    }
}
struct App {
    results: mpsc::UnboundedSender<(i64, Result<Output, Error>)>,
}
#[async_trait::async_trait]
impl CronApp for App {
    async fn on_result(&self, row: &Schedule, result: &Result<Output, Error>) {
        self.results.send((row.id.0, result.clone())).unwrap();
    }
}
struct TestEnvSource {
    values: Env,
    fail: Arc<AtomicBool>,
}
impl EnvSource for TestEnvSource {
    fn name(&self) -> &str {
        "test-source"
    }
    fn source(&self, _cwd: &Path) -> Result<Env, Error> {
        if self.fail.load(Ordering::SeqCst) {
            Err(sc_invoke::codes::invalid_spec("env denied"))
        } else {
            Ok(self.values.clone())
        }
    }
}
struct TestInvoker {
    started: mpsc::UnboundedSender<Env>,
    cancelled: mpsc::UnboundedSender<()>,
    finish: CancellationToken,
}
#[async_trait::async_trait]
impl Invoker for TestInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("test").unwrap()
    }
    fn validate(&self, spec: &serde_json::Value) -> Result<(), Error> {
        if spec.get("mode").and_then(serde_json::Value::as_str) == Some("invalid") {
            Err(sc_invoke::codes::invalid_spec("bad spec"))
        } else {
            Ok(())
        }
    }
    async fn invoke(
        &self,
        job: &Job,
        input: &serde_json::Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, Error> {
        self.started.send(env.clone()).unwrap();
        if job.spec.get("mode").and_then(serde_json::Value::as_str) == Some("panic") {
            panic!("controlled invoker panic");
        }
        if job.spec.get("mode").and_then(serde_json::Value::as_str) == Some("held") {
            cancel.cancelled().await;
            self.cancelled.send(()).unwrap();
            self.finish.cancelled().await;
            return Err(sc_invoke::codes::cancelled("cancelled"));
        }
        if job.spec.get("mode").and_then(serde_json::Value::as_str) == Some("release") {
            self.finish.cancelled().await;
        }
        if job.spec.get("mode").and_then(serde_json::Value::as_str) == Some("long-error") {
            return Err(sc_invoke::codes::exited(
                3,
                format!("a{}", "é".repeat(4000)),
            ));
        }
        if job.spec.get("mode").and_then(serde_json::Value::as_str) == Some("deep-error") {
            // Exceed serde_json's default nesting limit with a valid sc-error detail.
            let detail = (0..130).fold(sc_error::Field::Null, |field, _| {
                sc_error::Field::List(vec![field])
            });
            return Err(sc_invoke::codes::exited(3, "failed").with_field("nested", detail));
        }
        if job.spec.get("mode").and_then(serde_json::Value::as_str) == Some("fail") {
            return Err(sc_invoke::codes::exited(3, "failed"));
        }
        if job.spec.get("mode").and_then(serde_json::Value::as_str) == Some("two-lines") {
            return Ok(vec![
                serde_json::json!({"hook_line": "first"}),
                serde_json::json!({"hook_line": "second"}),
            ]);
        }
        Ok(vec![input.clone()])
    }
}
struct Rig {
    registry: Arc<Invokers>,
    app: Arc<App>,
    clock: Arc<ManualClock>,
    waits: mpsc::UnboundedReceiver<(Timestamp, Timestamp)>,
    results: mpsc::UnboundedReceiver<(i64, Result<Output, Error>)>,
    started: mpsc::UnboundedReceiver<Env>,
    started_tx: mpsc::UnboundedSender<Env>,
    cancelled: mpsc::UnboundedReceiver<()>,
    cancelled_tx: mpsc::UnboundedSender<()>,
    finish: CancellationToken,
    fail_source: Arc<AtomicBool>,
}
fn rig() -> Rig {
    let (started, rx) = mpsc::unbounded_channel();
    let (cancelled, crx) = mpsc::unbounded_channel();
    let finish = CancellationToken::new();
    let fail_source = Arc::new(AtomicBool::new(false));
    let mut registry = Invokers::new();
    registry
        .register(Box::new(TestInvoker {
            started: started.clone(),
            cancelled: cancelled.clone(),
            finish: finish.clone(),
        }))
        .unwrap();
    registry
        .env_sources_mut()
        .register(Box::new(TestEnvSource {
            values: Env::from([
                ("FROM_SOURCE".into(), "source".into()),
                ("OVERRIDE".into(), "source".into()),
                ("PATH".into(), "source-path".into()),
            ]),
            fail: fail_source.clone(),
        }))
        .unwrap();
    registry
        .env_sources_mut()
        .set_default(
            JobKind::new("test").unwrap(),
            sc_invoke::EnvSourceName::new("test-source").unwrap(),
        )
        .unwrap();
    let (tx, results) = mpsc::unbounded_channel();
    let (clock, waits) = ManualClock::new();
    Rig {
        registry: Arc::new(registry),
        app: Arc::new(App { results: tx }),
        clock,
        waits,
        results,
        started: rx,
        started_tx: started,
        cancelled: crx,
        cancelled_tx: cancelled,
        finish,
        fail_source,
    }
}
fn new(name: &str, spec: &str) -> NewSchedule {
    NewSchedule {
        name: name.into(),
        cron: "0 * * * * *".into(),
        job: Job {
            kind: JobKind::new("test").unwrap(),
            spec: serde_json::json!({"mode": spec}),
            timeout: Duration::from_secs(10),
        },
        input: serde_json::json!({"ok": true}),
        env: JobEnv::default(),
        env_source: None,
        env_passthrough: Vec::new(),
    }
}
fn memory(r: &Rig) -> Cron<MemoryStorage> {
    Cron::new(MemoryStorage::default(), r.registry.clone(), r.app.clone())
        .with_clock(r.clock.clone())
}
async fn roundtrip<S: sc_storage::Writer<Schedule> + sc_storage::Transactional + 'static>(
    cron: &Cron<S>,
) {
    let id = cron.add(new("b", "ok")).await.unwrap();
    cron.add(new("a", "ok")).await.unwrap();
    let rows = cron.list().await.unwrap();
    assert_eq!(
        rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(rows[1].id, id);
    assert_eq!(rows[1].input, serde_json::json!({"ok": true}));
    cron.set_enabled(&id, false).await.unwrap();
    assert!(!cron.list().await.unwrap()[1].enabled);
    cron.remove(&id).await.unwrap();
    assert!(matches!(
        cron.remove(&id).await,
        Err(error) if error.code() == codes::SCHEDULE_NOT_FOUND
    ));
    assert!(matches!(
        cron.set_enabled(&id, true).await,
        Err(error) if error.code() == codes::SCHEDULE_NOT_FOUND
    ));
    assert!(matches!(
        cron.trigger(&id).await,
        Err(error) if error.code() == codes::SCHEDULE_NOT_FOUND
    ));
}
#[tokio::test]
async fn row_commands_memory() {
    guard(async {
        let r = rig();
        roundtrip(&memory(&r)).await;
    })
    .await;
}

#[tokio::test]
async fn removing_missing_schedule_returns_http_404() {
    use axum::response::IntoResponse;

    let rig = rig();
    let error = memory(&rig)
        .remove(&ScheduleId::from(123))
        .await
        .unwrap_err();
    assert_eq!(error.code(), codes::SCHEDULE_NOT_FOUND);
    assert_eq!(error.class().name(), "NOT_FOUND");
    let response = sc_command::Envelope::<()>::from(Err(error)).into_response();
    assert_eq!(response.status(), axum::http::StatusCode::NOT_FOUND);
}
#[tokio::test]
async fn validation_is_before_write_and_concurrent_add_is_atomic() {
    guard(async {
        let r = rig();
        let c = memory(&r);
        for valid in [
            "0 */5 * * * *",
            "0 0 0 1 1 * 2030",
            "@hourly",
            "@daily",
            "@weekly",
            "@monthly",
            "@yearly",
        ] {
            assert!(CronExpr::parse(valid).is_ok());
        }
        let mut bad = new("bad", "ok");
        bad.cron = "*/5 * * * *".into();
        assert!(matches!(c.add(bad).await, Err(error) if error.code() == codes::INVALID_CRON));
        let mut unknown = new("missing", "ok");
        unknown.job.kind = JobKind::new("missing").unwrap();
        assert!(matches!(
            c.add(unknown).await,
            Err(error) if error.code() == sc_invoke::codes::UNKNOWN_KIND
        ));
        assert!(c.add(new("bad", "invalid")).await.is_err());
        assert!(c.list().await.unwrap().is_empty());
        let storage = MemoryStorage::default();
        let _guard = hexide_testing::HangGuard::new();
        let gate = storage.hold_commit();
        let concurrent = Cron::new(storage, r.registry.clone(), r.app.clone());
        let first = {
            let c = concurrent.clone();
            std::thread::spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(c.add(new("first", "ok")))
            })
        };
        // The first producer has read its snapshot and is held before commit.
        // Commit a competing add, then force the first adapter transaction to retry.
        gate.wait_entered(&"waiting for producer commit");
        let second = concurrent.add(new("second", "ok")).await.unwrap();
        gate.release();
        let first = hexide_testing::join_guarded(first, &"first producer after release").unwrap();
        assert_ne!(first, second);
        assert_eq!(concurrent.list().await.unwrap().len(), 2);
    })
    .await;
}
// REQ-CRON-0125 §2: the saved cwd determines source scope, even for a remote trigger.
#[tokio::test]
async fn remote_trigger_resolves_dotenv_and_config_in_the_saved_work_tree() {
    use axum::{Extension, Json, Router, body::Body, http::Request, routing::post};
    use std::net::SocketAddr;
    use tower::ServiceExt;

    if ran_in_fixture() {
        return;
    }
    // Exercise the EnvSource port with distinct, directory-local inputs.
    struct RepoSource(&'static str);
    impl EnvSource for RepoSource {
        fn name(&self) -> &str {
            self.0
        }
        fn source(&self, cwd: &Path) -> Result<Env, Error> {
            if self.0 == "dotenv" {
                let contents = std::fs::read_to_string(cwd.join(".env")).unwrap();
                let (key, value) = contents.trim().split_once('=').unwrap();
                Ok(Env::from([(key.into(), value.into())]))
            } else {
                let contents = std::fs::read(cwd.join("config.json")).unwrap();
                let mut config: serde_json::Value = serde_json::from_slice(&contents).unwrap();
                Ok(serde_json::from_value(config["env"].take()).unwrap())
            }
        }
    }

    let repo = temp_repo();
    let cwd = repo.path().join("jobs");
    std::fs::create_dir(&cwd).unwrap();
    std::fs::write(cwd.join(".env"), "ORIGIN=from-dotenv").unwrap();
    std::fs::write(
        cwd.join("config.json"),
        r#"{"env":{"ORIGIN":"from-config"}}"#,
    )
    .unwrap();
    let mut r = rig();
    let sources = Arc::get_mut(&mut r.registry).unwrap().env_sources_mut();
    for name in ["dotenv", "config"] {
        sources.register(Box::new(RepoSource(name))).unwrap();
    }
    let cron = memory(&r);
    // The HTTP caller supplies only the id. Cron::trigger has no caller scope.
    #[derive(Deserialize)]
    struct Trigger {
        id: ScheduleId,
    }
    let router = Router::new().route(
        "/ops/cron.trigger",
        post({
            let scheduler = cron.clone();
            move |Extension(peer): Extension<SocketAddr>, Json(request): Json<Trigger>| async move {
                assert!(!peer.ip().is_loopback());
                Json(scheduler.trigger(&request.id).await.unwrap())
            }
        }),
    );
    for (name, expected) in [("dotenv", "from-dotenv"), ("config", "from-config")] {
        let mut job = new(name, "ok");
        job.job.spec["cwd"] = serde_json::json!(cwd);
        job.env_source = Some(name.into());
        let id = cron.add(job).await.unwrap();
        let request = Request::post("/ops/cron.trigger")
            .extension(SocketAddr::from(([192, 0, 2, 10], 50000)))
            .header("content-type", "application/json")
            .body(Body::from(serde_json::json!({"id": id}).to_string()))
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        assert!(response.status().is_success());
        assert_eq!(
            r.started.try_recv().unwrap(),
            Env::from([("ORIGIN".into(), expected.into())])
        );
    }
}

#[tokio::test]
async fn trigger_delivers_output_errors_environment_and_logging() {
    if ran_in_fixture() {
        return;
    }
    guard(async {
        let mut r = rig();
        let log = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
            sc_observability_types::ServiceName::new("scratch-cron").unwrap(),
        ));
        let c = memory(&r).with_log(log.clone(), LogLevel::All);
        let repo = temp_repo();
        let mut alpha = new("alpha", "ok");
        alpha.env = JobEnv::new(Env::from([
            ("TOKEN".into(), "private-alpha".into()),
            ("OVERRIDE".into(), "job".into()),
        ]));
        alpha.env_source = Some("test-source".into());
        alpha.env_passthrough = vec!["PATH".into()];
        alpha.job.spec["cwd"] = serde_json::json!(repo.path());
        let passthrough_path = std::env::var("PATH").unwrap();
        alpha.job.spec["env"] = serde_json::json!(alpha.env);
        alpha.job.spec["env_source"] = serde_json::json!(alpha.env_source);
        alpha.job.spec["env_passthrough"] = serde_json::json!(alpha.env_passthrough);
        let id = c.add(alpha).await.unwrap();
        assert_eq!(
            c.trigger(&id).await.unwrap(),
            vec![serde_json::json!({"ok": true})]
        );
        let alpha_env = r.started.recv().await.unwrap();
        assert_eq!(alpha_env["FROM_SOURCE"], "source");
        assert_eq!(alpha_env["TOKEN"], "private-alpha");
        assert_eq!(alpha_env["OVERRIDE"], "job");
        assert_eq!(alpha_env["PATH"], passthrough_path);
        assert!(r.results.recv().await.unwrap().1.is_ok());
        let stored = c.list().await.unwrap().remove(0);
        assert_eq!(stored.last_run_at, Some(r.clock.now()));
        assert!(stored.last_error.is_none());
        let rendered = serde_json::to_string(&stored).unwrap();
        assert!(rendered.contains("TOKEN"));
        assert!(!rendered.contains("private-alpha"));
        assert_eq!(stored.env_names, ["OVERRIDE", "TOKEN"]);
        assert!(!rendered.contains("<redacted>"));
        assert!(serde_json::to_value(&stored).unwrap().get("env").is_none());
        use sc_storage::Reader;
        let row = c
            .storage
            .get(&[StorageValue::Integer(id.get())])
            .await
            .unwrap()
            .unwrap();
        for key in ["env", "env_source", "env_passthrough"] {
            assert!(row.job.spec.get(key).is_none());
        }
        let debug = format!("{row:?}");
        assert!(debug.contains("TOKEN"));
        assert!(!debug.contains("private-alpha"));
        let json = serde_json::to_value(&row).unwrap();
        assert_eq!(json["env"]["TOKEN"], "private-alpha");
        let restored: Schedule = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(restored.env.expose(), row.env.expose());
        let encoded = row.encode().unwrap();
        let decoded = Schedule::decode(encoded).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), json);
        assert_eq!(decoded.env.expose()["TOKEN"], "private-alpha");
        let mut beta = new("beta", "fail");
        beta.env_source = Some("test-source".into());
        beta.job.spec["cwd"] = serde_json::json!(repo.path());
        let failed = c.add(beta).await.unwrap();
        assert!(c.trigger(&failed).await.is_err());
        assert_eq!(r.started.recv().await.unwrap()["FROM_SOURCE"], "source");
        assert!(r.results.recv().await.unwrap().1.is_err());
        assert_eq!(
            c.list().await.unwrap()[1].last_error.as_ref().unwrap()["code"],
            "INVOKE.EXITED"
        );
        assert_eq!(
            c.list().await.unwrap()[1].last_error.as_ref().unwrap()["details"]["code"],
            3
        );
        let events = log.events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].fields["schedule_id"], serde_json::json!(id.0));
        assert!(
            events
                .iter()
                .all(|e| !format!("{e:?}").contains("SCHEDULE"))
        );
        for (level, expected) in [(LogLevel::Errors, 0), (LogLevel::Off, 0)] {
            let c = c.clone().with_log(log.clone(), level);
            log.clear();
            c.trigger(&id).await.unwrap();
            assert_eq!(log.events().len(), expected);
        }
    })
    .await;
}
#[tokio::test]
async fn schedules_without_a_source_bypass_the_kind_default() {
    guard(async {
        let mut r = rig();
        let c = memory(&r);
        let id = c.add(new("global", "ok")).await.unwrap();
        c.trigger(&id).await.unwrap();
        let env = r.started.recv().await.unwrap();
        assert!(!env.contains_key("FROM_SOURCE"));
        assert!(r.results.recv().await.unwrap().1.is_ok());
    })
    .await;
}
#[tokio::test]
async fn readding_a_listed_schedule_cannot_store_redaction_placeholders() {
    let r = rig();
    let cron = memory(&r);
    let mut original = new("original", "ok");
    original.env = JobEnv::new(Env::from([("TOKEN".into(), "private-token".into())]));
    cron.add(original).await.unwrap();
    // A legacy job spec may still carry a second copy.
    let mut legacy = cron.rows().await.unwrap().remove(0);
    legacy.job.spec["env"] = serde_json::json!(legacy.env);
    cron.storage.upsert(&legacy).await.unwrap();
    let view = cron.list().await.unwrap().remove(0);
    assert!(view.job.spec.get("env").is_none());
    assert_eq!(view.env_names, ["TOKEN"]);
    let mut copy: NewSchedule =
        serde_json::from_value(serde_json::to_value(view).unwrap()).unwrap();
    copy.name = "copy".into();
    let id = cron.add(copy).await.unwrap();
    let rows = cron.rows().await.unwrap();
    assert_eq!(rows[0].id, id);
    assert!(rows[0].env.expose().is_empty());
    assert_eq!(rows[1].env.expose()["TOKEN"], "private-token");
}

#[tokio::test]
async fn conflicting_nested_environment_is_rejected_before_storage() {
    let cron = memory(&rig());
    for (key, value) in [
        ("env", serde_json::json!({"TOKEN": "private"})),
        ("env_source", serde_json::json!("map")),
        ("env_passthrough", serde_json::json!(["PATH"])),
    ] {
        let mut job = new(key, "ok");
        job.job.spec[key] = value;
        let error = cron.add(job).await.unwrap_err();
        assert_eq!(error.code(), sc_invoke::codes::INVALID_SPEC);
        assert!(!error.to_string().contains("private"));
    }
    assert!(cron.list().await.unwrap().is_empty());
}

#[tokio::test]
async fn map_schedules_validate_any_supplied_directory() {
    if ran_in_fixture() {
        return;
    }
    let root = fixture_dir();
    init_git(root.path(), true);
    let file = root.path().join("file");
    std::fs::write(&file, "").unwrap();
    for source in [None, Some(String::from("map"))] {
        let cron = memory(&rig());
        let mut job = new("map", "ok");
        job.env_source = source;
        for path in [
            Path::new("relative").to_owned(),
            root.path().join("missing"),
            file.clone(),
        ] {
            job.job.spec["cwd"] = serde_json::json!(path);
            assert_eq!(
                cron.add(job.clone()).await.unwrap_err().code(),
                sc_invoke::codes::INVALID_SPEC
            );
        }
        assert!(cron.list().await.unwrap().is_empty());
        job.job.spec["cwd"] = serde_json::json!(root.path());
        cron.add(job).await.unwrap();
    }
}

#[tokio::test]
async fn add_rejects_unknown_or_non_repo_sources_without_writing() {
    if ran_in_fixture() {
        return;
    }
    guard(async {
        let r = rig();
        let cron = memory(&r);
        let repo = temp_repo();
        let bare = fixture_dir();
        init_git(bare.path(), true);
        let mut unknown = new("unknown-source", "ok");
        unknown.env_source = Some("not-registered".into());
        unknown.job.spec["cwd"] = serde_json::json!(repo.path());
        assert!(matches!(
            cron.add(unknown).await,
            Err(error) if error.code() == sc_invoke::codes::INVALID_SPEC
        ));
        for cwd in [
            None,
            Some(serde_json::json!("relative/path")),
            Some(serde_json::json!(bare.path())),
        ] {
            let mut invalid = new("invalid-cwd", "ok");
            invalid.env_source = Some("test-source".into());
            if let Some(cwd) = cwd {
                invalid.job.spec["cwd"] = cwd;
            }
            assert!(matches!(
                cron.add(invalid).await,
                Err(error) if error.code() == sc_invoke::codes::INVALID_SPEC
            ));
        }
        assert!(cron.list().await.unwrap().is_empty());
    })
    .await;
}
#[tokio::test]
async fn source_removal_and_removed_cwd_are_run_errors_delivered_to_on_result() {
    if ran_in_fixture() {
        return;
    }
    guard(async {
        let mut r = rig();
        let storage = MemoryStorage::default();
        let cron = Cron::new(storage.clone(), r.registry.clone(), r.app.clone())
            .with_clock(r.clock.clone());
        let repo = temp_repo();

        let mut unregistered = new("removed-source", "ok");
        unregistered.env_source = Some("test-source".into());
        unregistered.job.spec["cwd"] = serde_json::json!(repo.path());
        let unregistered_id = cron.add(unregistered).await.unwrap();

        let mut registry_without_source = Invokers::new();
        registry_without_source
            .register(Box::new(TestInvoker {
                started: r.started_tx.clone(),
                cancelled: r.cancelled_tx.clone(),
                finish: r.finish.clone(),
            }))
            .unwrap();
        let missing_source = Cron::new(
            storage.clone(),
            Arc::new(registry_without_source),
            r.app.clone(),
        )
        .with_clock(r.clock.clone());
        let error = missing_source.trigger(&unregistered_id).await.unwrap_err();
        assert_eq!(error.code(), sc_invoke::codes::UNKNOWN_ENV_SOURCE);
        let (seen, result) = r.results.recv().await.unwrap();
        assert_eq!(seen, unregistered_id.get());
        assert_eq!(
            result.unwrap_err().code(),
            sc_invoke::codes::UNKNOWN_ENV_SOURCE
        );
        assert!(r.started.try_recv().is_err());

        let mut removed_cwd = new("removed-cwd", "ok");
        removed_cwd.env_source = Some("test-source".into());
        removed_cwd.job.spec["cwd"] = serde_json::json!(repo.path());
        let removed_id = cron.add(removed_cwd).await.unwrap();
        repo.close().unwrap();
        let error = cron.trigger(&removed_id).await.unwrap_err();
        assert_eq!(error.code(), sc_invoke::codes::INVALID_SPEC);
        let (seen, result) = r.results.recv().await.unwrap();
        assert_eq!(seen, removed_id.get());
        assert_eq!(result.unwrap_err().code(), sc_invoke::codes::INVALID_SPEC);
        assert!(r.started.try_recv().is_err());
    })
    .await;
}
fn fixture_dir() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::current_exe().unwrap().parent().unwrap()).unwrap()
}

// Run the real Git probes and passthrough lookups with a controlled parent.
fn ran_in_fixture() -> bool {
    let thread = std::thread::current();
    let name = thread.name().unwrap();
    if std::env::var("SC_CRON_FIXTURE").as_deref() == Ok(name) {
        return false;
    }
    let home = fixture_dir();
    let mut env = hexide_testing::declared_env(&["SYSTEMROOT"]);
    let git_dir = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .find(|dir| {
            dir.is_absolute()
                && dir
                    .join(format!("git{}", std::env::consts::EXE_SUFFIX))
                    .is_file()
        })
        .unwrap();
    env.insert("PATH".into(), git_dir.to_str().unwrap().into());
    env.insert("HOME".into(), home.path().to_str().unwrap().into());
    env.insert("GIT_CONFIG_NOSYSTEM".into(), "1".into());
    env.insert("SC_CRON_FIXTURE".into(), name.into());
    env.insert("SC_CRON_DOCTOR_PRESENT".into(), "private-value".into());
    let exe = std::env::current_exe().unwrap();
    let mut command = hexide_testing::child(exe.to_str().unwrap(), &env);
    command.args(["--exact", name, "--nocapture"]);
    let output = hexide_testing::output_guarded(command, &name);
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{output:?}"
    );
    true
}

fn init_git(path: &Path, bare: bool) {
    let env = hexide_testing::declared_env(&["PATH", "HOME", "SYSTEMROOT", "GIT_CONFIG_NOSYSTEM"]);
    let git = Path::new(&env["PATH"]).join(format!("git{}", std::env::consts::EXE_SUFFIX));
    let mut command = hexide_testing::child(git.to_str().unwrap(), &env);
    command.current_dir(path).args(["init", "--quiet"]);
    if bare {
        command.arg("--bare");
    }
    let output = hexide_testing::output_guarded(command, &"git init");
    assert!(output.status.success(), "{output:?}");
}

fn temp_repo() -> tempfile::TempDir {
    let dir = fixture_dir();
    init_git(dir.path(), false);
    dir
}
#[tokio::test]
async fn new_schedule_and_legacy_schedule_default_environment_fields() {
    let mut new_json = serde_json::to_value(new("legacy", "ok")).unwrap();
    new_json.as_object_mut().unwrap().remove("env");
    new_json.as_object_mut().unwrap().remove("env_source");
    new_json.as_object_mut().unwrap().remove("env_passthrough");
    let new_schedule = serde_json::from_value::<NewSchedule>(new_json).unwrap();
    assert!(new_schedule.env_source.is_none());
    assert!(new_schedule.env.expose().is_empty());
    assert!(new_schedule.env_passthrough.is_empty());

    let r = rig();
    let cron = memory(&r);
    let id = cron.add(new_schedule).await.unwrap();
    let row = cron.rows().await.unwrap().remove(0);
    let mut public_json = serde_json::to_value(&row).unwrap();
    public_json.as_object_mut().unwrap().remove("env");
    public_json.as_object_mut().unwrap().remove("env_source");
    public_json
        .as_object_mut()
        .unwrap()
        .remove("env_passthrough");
    let public_legacy = serde_json::from_value::<Schedule>(public_json).unwrap();
    assert!(public_legacy.env.expose().is_empty());
    assert!(public_legacy.env_source.is_none());
    assert!(public_legacy.env_passthrough.is_empty());
    let values = row.encode().unwrap();
    let StorageValue::Text(body) = &values[2] else {
        panic!("schedule body is text")
    };
    let mut body: serde_json::Value = serde_json::from_slice(body.as_bytes()).unwrap();
    body.as_object_mut().unwrap().remove("env");
    body.as_object_mut().unwrap().remove("env_source");
    body.as_object_mut().unwrap().remove("env_passthrough");
    let mut values = row.values().unwrap();
    values[2] = StorageValue::Text(serde_json::to_string(&body).unwrap());
    let decoded = Schedule::decode(values).unwrap();
    assert_eq!(decoded.id, id);
    assert!(decoded.env.expose().is_empty());
    assert!(decoded.env_source.is_none());
    assert!(decoded.env_passthrough.is_empty());
}
#[tokio::test]
async fn manual_clock_drives_due_catchup_disabled_and_shutdown_join() {
    guard(async {
    let mut r = rig();
    let c = memory(&r);
    let id = c.add(new("held", "held")).await.unwrap();
    c.add(new("held-two", "held")).await.unwrap();
    let disabled = c.add(new("disabled", "ok")).await.unwrap();
    c.set_enabled(&disabled, false).await.unwrap();
    let cancel = CancellationToken::new();
    let runner = c.run(cancel.clone());
    tokio::pin!(runner);
    settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
    r.clock.advance(600);
    tokio::select! { _ = &mut runner => panic!("early return"), _ = r.started.recv() => {} }
    tokio::select! { _ = &mut runner => panic!("early return"), _ = r.started.recv() => {} }
        // A second clock jump is consumed while both invokes are physically held.
    settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
    r.clock.advance(180);
    settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
    assert!(r.started.try_recv().is_err());
    cancel.cancel();
    tokio::select! { _ = &mut runner => panic!("must join held task"), _ = r.cancelled.recv() => {} }
    tokio::select! { _ = &mut runner => panic!("must join both held tasks"), _ = r.cancelled.recv() => {} }
    assert!(futures_util::poll!(&mut runner).is_pending());
    r.finish.cancel();
    runner.await.unwrap();
    assert!(matches!(
        r.results.recv().await.unwrap().1,
        Err(error) if error.code() == sc_invoke::codes::CANCELLED
    ));
    assert!(matches!(r.results.recv().await.unwrap().1, Err(error) if error.code() == sc_invoke::codes::CANCELLED));
    assert!(
        c.list()
            .await
            .unwrap()
            .iter()
            .find(|x| x.id == id)
            .unwrap()
            .last_error
            .is_some()
    );
    assert!(r.started.try_recv().is_err());

    }).await;
}

async fn settled<F: std::future::Future<Output = Result<(), Error>>>(
    mut runner: std::pin::Pin<&mut F>,
    waits: &mut mpsc::UnboundedReceiver<(Timestamp, Timestamp)>,
    now: Timestamp,
) {
    loop {
        tokio::select! {
            _ = &mut runner => panic!("scheduler returned before cancellation"),
            sample = waits.recv() => { let (observed, target) = sample.unwrap(); if observed == now && target > now { return; } }
        }
    }
}

#[tokio::test]
async fn repeated_minutes_and_trigger_preserve_due_cursor() {
    guard(async {
        let mut r = rig(); let c = memory(&r); let id = c.add(new("minutes", "ok")).await.unwrap();
        let cancel = CancellationToken::new(); let runner = c.run(cancel.clone()); tokio::pin!(runner);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        r.clock.advance(30); c.trigger(&id).await.unwrap(); assert!(r.results.recv().await.unwrap().1.is_ok()); r.started.recv().await.unwrap();
        for advance in [30, 60, 60] {
            r.clock.advance(advance);
            tokio::select! { _ = &mut runner => panic!("early exit"), result = r.results.recv() => { assert!(result.unwrap().1.is_ok()); } }
            r.started.recv().await.unwrap();
            settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        }
        cancel.cancel(); runner.await.unwrap(); assert!(r.started.try_recv().is_err());
    }).await;
}
#[tokio::test]
async fn stored_completion_catches_up_once_and_ids_are_not_reused() {
    guard(async {
        let mut r = rig(); let c = memory(&r); let id = c.add(new("restart", "ok")).await.unwrap();
        c.trigger(&id).await.unwrap(); assert!(r.results.recv().await.unwrap().1.is_ok()); r.started.recv().await.unwrap();
        r.clock.advance(600);
        let cancel = CancellationToken::new(); let runner = c.run(cancel.clone()); tokio::pin!(runner);
        tokio::select! { _ = &mut runner => panic!("early exit"), result = r.results.recv() => { assert!(result.unwrap().1.is_ok()); } }
        r.started.recv().await.unwrap(); settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        assert!(r.started.try_recv().is_err()); cancel.cancel(); runner.await.unwrap();
        c.remove(&id).await.unwrap(); assert!(c.add(new("replacement", "ok")).await.unwrap().0 > id.0);
    }).await;
}
async fn guard(future: impl std::future::Future<Output = ()>) {
    let test = std::any::type_name_of_val(&future);
    hexide_testing::await_guarded(future, &test).await;
}

#[tokio::test]
async fn manual_trigger_blocks_scheduled_overlap() {
    guard(async {
        let mut r = rig();
        let c = memory(&r);
        let id = c.add(new("manual-held", "release")).await.unwrap();
        let manual = {
            let c = c.clone();
            tokio::spawn(async move { c.trigger(&id).await })
        };
        r.started.recv().await.unwrap();
        let cancel = CancellationToken::new();
        let runner = c.run(cancel.clone());
        tokio::pin!(runner);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        r.clock.advance(60);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        assert!(r.started.try_recv().is_err());
        r.finish.cancel();
        manual.await.unwrap().unwrap();
        assert!(r.results.recv().await.unwrap().1.is_ok());
        cancel.cancel();
        runner.await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn persisted_cursor_covers_never_run_restart_reenable_and_long_completion() {
    guard(async {
        let mut r = rig(); let store = MemoryStorage::default();
        r.clock.advance(30);
        let c = Cron::new(store.clone(), r.registry.clone(), r.app.clone()).with_clock(r.clock.clone());
        let id = c.add(new("never-ran", "release")).await.unwrap();
        let first_due = c.list().await.unwrap()[0].next_due_at;
        assert_eq!(first_due, r.clock.now() + jiff::SignedDuration::from_secs(30));
        assert_eq!(ScheduleId::from(id.get()), id);
        r.clock.advance(600);
        // An entirely new Cron sees only persisted state, not an old local cursor.
        let resumed = Cron::new(store.clone(), r.registry.clone(), r.app.clone()).with_clock(r.clock.clone());
        let cancel = CancellationToken::new(); let runner = resumed.run(cancel.clone()); tokio::pin!(runner);
        tokio::select! { _ = &mut runner => panic!("early return"), _ = r.started.recv() => {} }
        let next = c.list().await.unwrap()[0].next_due_at;
        assert!(next > r.clock.now());
        assert_ne!(first_due, next);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        r.clock.advance(180);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        let after_skips = c.list().await.unwrap()[0].next_due_at;
        assert!(after_skips > r.clock.now());
        assert!(r.started.try_recv().is_err());
        // Finish the old occurrence late; completion must not overwrite its cursor.
        r.finish.cancel();
        tokio::select! { _ = &mut runner => panic!("early return"), result = r.results.recv() => assert!(result.unwrap().1.is_ok()) }
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        let row = c.list().await.unwrap().remove(0);
        assert_eq!(row.next_due_at, after_skips); assert_eq!(row.last_run_at, Some(r.clock.now()));
        cancel.cancel(); runner.await.unwrap();
        c.set_enabled(&id, true).await.unwrap(); assert_eq!(c.list().await.unwrap()[0].next_due_at, after_skips);
        c.set_enabled(&id, false).await.unwrap(); r.clock.advance(600);
        c.set_enabled(&id, true).await.unwrap(); let reset = c.list().await.unwrap()[0].next_due_at;
        assert!(reset > r.clock.now()); assert!(reset > after_skips);
        c.trigger(&id).await.unwrap(); assert_eq!(c.list().await.unwrap()[0].next_due_at, reset);
    }).await;
}

#[tokio::test]
async fn row_limit_is_transactional_counts_disabled_and_delete_frees_capacity() {
    guard(async {
        let r = rig();
        let storage = MemoryStorage::default();
        let limited = Cron::new(storage.clone(), r.registry.clone(), r.app.clone())
            .with_max_schedules(std::num::NonZeroU64::new(1).unwrap());
        let _guard = hexide_testing::HangGuard::new();
        let gate = storage.hold_commit();
        let first = {
            let c = limited.clone();
            std::thread::spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(c.add(new("first", "ok")))
            })
        };
        gate.wait_entered(&"waiting for producer commit");
        let id = limited.add(new("winner", "ok")).await.unwrap();
        gate.release();
        let first = hexide_testing::join_guarded(first, &"first producer after release");
        assert!(matches!(first, Err(error) if CronError::of(&error) == Some(CronError::LimitReached { limit: 1 })));
        limited.set_enabled(&id, false).await.unwrap();
        assert!(matches!(
            limited.add(new("disabled-counts", "ok")).await,
            Err(error) if CronError::of(&error) == Some(CronError::LimitReached { limit: 1 })
        ));
        limited.remove(&id).await.unwrap();
        limited.add(new("capacity-freed", "ok")).await.unwrap();
        assert_eq!(limited.list().await.unwrap().len(), 1);
        let unlimited = memory(&r);
        for _ in 0..11 {
            unlimited.add(new("unlimited-library", "ok")).await.unwrap();
        }
        assert_eq!(unlimited.list().await.unwrap().len(), 11);
        let lowered = unlimited.with_max_schedules(std::num::NonZeroU64::new(2).unwrap());
        assert!(matches!(
            lowered.add(new("no-new-row", "ok")).await,
            Err(error) if CronError::of(&error) == Some(CronError::LimitReached { limit: 2 })
        ));
        assert_eq!(lowered.list().await.unwrap().len(), 11);
    })
    .await;
}
#[path = "result_write_tests.rs"]
mod result_write_tests;

#[tokio::test]
async fn schedule_without_future_occurrence_is_never_due() {
    guard(async {
        let mut r = rig();
        let c = memory(&r);
        let mut expired = new("expired", "ok");
        expired.cron = "0 0 0 1 1 * 2020".into();
        let id = c.add(expired).await.unwrap();
        assert_eq!(c.list().await.unwrap()[0].next_due_at, Timestamp::MAX);
        let cancel = CancellationToken::new();
        let runner = c.run(cancel.clone());
        tokio::pin!(runner);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        assert!(r.started.try_recv().is_err());
        cancel.cancel();
        runner.await.unwrap();
        c.trigger(&id).await.unwrap();
        assert!(r.results.recv().await.unwrap().1.is_ok());
    })
    .await;
}

#[tokio::test]
async fn storage_error_is_logged_and_the_next_tick_retries() {
    guard(async {
        let mut r = rig();
        let log = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
            sc_observability_types::ServiceName::new("cron-test").unwrap(),
        ));
        let storage = MemoryStorage::default();
        let c = Cron::new(storage.clone(), r.registry.clone(), r.app.clone())
            .with_clock(r.clock.clone())
            .with_log(log.clone(), LogLevel::Errors);
        c.add(new("retried", "ok")).await.unwrap();
        storage.fail_next_select();
        let cancel = CancellationToken::new();
        let runner = c.run(cancel.clone());
        tokio::pin!(runner);
        // The failed scan leaves the loop waiting for its next tick, not returned.
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        let events = log.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].level, sc_observability_types::Level::Error);
        assert!(events[0].fields["error"].as_str().unwrap().contains("controlled select failure"));
        assert!(r.started.try_recv().is_err());
        r.clock.advance(60);
        tokio::select! { _ = &mut runner => panic!("early exit"), result = r.results.recv() => { assert!(result.unwrap().1.is_ok()); } }
        cancel.cancel();
        runner.await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn advance_failure_is_logged_and_retried_a_minute_later() {
    guard(async {
        let mut r = rig();
        let log = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
            sc_observability_types::ServiceName::new("cron-test").unwrap(),
        ));
        let storage = MemoryStorage::default();
        let c = Cron::new(storage.clone(), r.registry.clone(), r.app.clone())
            .with_clock(r.clock.clone())
            .with_log(log.clone(), LogLevel::Errors);
        let mut hourly = new("hourly", "ok");
        hourly.cron = "0 0 * * * *".into();
        c.add(hourly).await.unwrap();
        let cancel = CancellationToken::new();
        let runner = c.run(cancel.clone());
        tokio::pin!(runner);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        // Bring the hourly row due, then fail its advance transaction once.
        let due = c.list().await.unwrap()[0].next_due_at;
        storage.fail_next_transaction();
        r.clock.advance((due - r.clock.now()).as_secs());
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        let events = log.events();
        assert_eq!(events.len(), 1);
        assert!(events[0].fields["error"].as_str().unwrap().contains("controlled transaction failure"));
        assert!(r.started.try_recv().is_err());
        // The retry wakes one minute later, well before the next hourly occurrence.
        r.clock.advance(60);
        tokio::select! { _ = &mut runner => panic!("early exit"), result = r.results.recv() => { assert!(result.unwrap().1.is_ok()); } }
        cancel.cancel();
        runner.await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn healthy_idle_loop_keeps_its_one_day_wake() {
    guard(async {
        let mut r = rig();
        let c = memory(&r);
        let cancel = CancellationToken::new();
        let runner = c.run(cancel.clone());
        tokio::pin!(runner);
        let now = r.clock.now();
        let (_, target) = tokio::select! { _ = &mut runner => panic!("early exit"), sample = r.waits.recv() => sample.unwrap() };
        assert_eq!(target, now + jiff::SignedDuration::from_hours(24));
        cancel.cancel();
        runner.await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn stored_error_text_is_bounded_on_a_char_boundary() {
    guard(async {
        let mut r = rig();
        let c = memory(&r);
        let id = c.add(new("long", "long-error")).await.unwrap();
        assert!(c.trigger(&id).await.is_err());
        r.started.recv().await.unwrap();
        let stored = c.list().await.unwrap().remove(0).last_error.unwrap()["message"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(stored, format!("a{}", "é".repeat(2047)));
    })
    .await;
}

#[tokio::test]
async fn add_at_half_minute_uses_next_full_minute() {
    guard(async {
        let r = rig();
        let added = "2030-01-01T12:00:30Z".parse::<Timestamp>().unwrap();
        r.clock.advance((added - r.clock.now()).as_secs());
        let cron = memory(&r);
        cron.add(new("half-minute", "ok")).await.unwrap();
        let expected = "2030-01-01T12:01:00Z".parse::<Timestamp>().unwrap();
        assert_eq!(cron.list().await.unwrap()[0].next_due_at, expected);
    })
    .await;
}
#[tokio::test]
async fn log_levels_emit_each_run_output_and_original_error_without_persisting_lines() {
    guard(async {
        let mut r = rig();
        let log = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
            sc_observability_types::ServiceName::new("cron-test").unwrap(),
        ));
        let cron = memory(&r).with_log(log.clone(), LogLevel::All);
        let id = cron.add(new("logged", "two-lines")).await.unwrap();
        let expected = serde_json::json!([{"hook_line": "first"},{"hook_line": "second"}]);
        for _ in 0..2 {
            let output = cron.trigger(&id).await.unwrap();
            assert_eq!(serde_json::to_value(output).unwrap(), expected);
            r.started.recv().await.unwrap();
            assert!(r.results.recv().await.unwrap().1.is_ok());
        }
        let events = log.events();
        assert_eq!(events.len(), 2);
        for event in events {
            assert_eq!(event.level, sc_observability_types::Level::Info);
            assert_eq!(event.fields["schedule_id"], serde_json::json!(id.get()));
            assert_eq!(event.fields["outcome_kind"], "Ok");
            assert!(event.fields["duration_ns"].is_u64());
            assert_eq!(event.fields["output"], expected);
            assert!(!serde_json::to_string(&event).unwrap().contains("SCHEDULE"));
        }
        let row = cron.rows().await.unwrap().remove(0);
        assert!(!format!("{:?}", row.encode().unwrap()).contains("hook_line"));
        log.clear();
        let errors = cron.clone().with_log(log.clone(), LogLevel::Errors);
        errors.trigger(&id).await.unwrap();
        let failed = errors.add(new("failed", "fail")).await.unwrap();
        let Err(error) = errors.trigger(&failed).await else {
            panic!("expected invocation failure");
        };
        let events = log.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].level, sc_observability_types::Level::Error);
        assert_eq!(events[0].fields["outcome_kind"], "INVOKE.EXITED");
        assert_eq!(
            events[0].fields["error"],
            serde_json::from_str::<serde_json::Value>(&error.to_json()).unwrap()
        );
        log.clear();
        let off = cron.with_log(log.clone(), LogLevel::Off);
        assert!(off.trigger(&failed).await.is_err());
        assert!(log.events().is_empty());
    })
    .await;
}

#[tokio::test]
async fn add_rejects_unrunnable_timeouts_before_writing() {
    guard(async {
        let mut r = rig();
        let mut registry = Invokers::new();
        registry
            .register(Box::new(sc_invoke::ProcessInvoker))
            .unwrap();
        let cron = Cron::new(MemoryStorage::default(), Arc::new(registry), r.app.clone())
            .with_clock(r.clock.clone());
        for timeout in [Duration::ZERO, Duration::from_secs(86_401)] {
            let mut schedule = new("invoke-timeout", "unused");
            schedule.job = Job {
                kind: JobKind::new("process").unwrap(),
                spec: serde_json::json!({"argv": ["unused-timeout-command"]}),
                timeout,
            };
            let Err(error) = cron.add(schedule).await else {
                panic!("expected add-time validation error");
            };
            assert_eq!(error.code(), sc_invoke::codes::INVALID_SPEC);
            assert_eq!(
                error.message(),
                "invalid job spec: Timeout must be 1 ms through 24 h"
            );
            assert!(cron.list().await.unwrap().is_empty());
            assert!(r.results.try_recv().is_err());
        }
    })
    .await;
}

#[tokio::test]
async fn clone_builders_keep_configuration_local_and_share_storage() {
    fn requires_clone<T: Clone>() {}
    requires_clone::<Cron<std::sync::Mutex<()>>>();
    guard(async {
        let r = rig();
        let log = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
            sc_observability_types::ServiceName::new("clone-test").unwrap(),
        ));
        let original = memory(&r).with_log(log.clone(), LogLevel::All);
        let (other_clock, _waits) = ManualClock::new();
        other_clock.advance(120);
        let fork = original
            .clone()
            .with_clock(other_clock.clone())
            .with_log(log.clone(), LogLevel::Off)
            .with_max_schedules(std::num::NonZeroU64::new(1).unwrap());
        let id = fork.add(new("fork", "ok")).await.unwrap();
        original.add(new("original", "ok")).await.unwrap();
        assert!(matches!(
            fork.add(new("limited", "ok")).await,
            Err(error) if CronError::of(&error) == Some(CronError::LimitReached { limit: 1 })
        ));
        assert_eq!(original.list().await.unwrap().len(), 2);
        original.trigger(&id).await.unwrap();
        assert_eq!(log.events().len(), 1);
        assert_eq!(
            fork.list().await.unwrap()[0].last_run_at,
            Some(r.clock.now())
        );
        fork.trigger(&id).await.unwrap();
        assert_eq!(log.events().len(), 1);
        assert_eq!(
            original.list().await.unwrap()[0].last_run_at,
            Some(other_clock.now())
        );
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn shutdown_stops_waiting_for_a_job_that_ignores_cancel_after_the_grace() {
    let _guard = hexide_testing::HangGuard::new();
    let mut r = rig();
    let c = memory(&r);
    c.add(new("ignores-cancel", "release")).await.unwrap();
    let cancel = CancellationToken::new();
    let runner = c.run(cancel.clone());
    tokio::pin!(runner);
    settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
    r.clock.advance(60);
    tokio::select! { _ = &mut runner => panic!("early return"), _ = r.started.recv() => {} }
    cancel.cancel();
    assert!(futures_util::poll!(&mut runner).is_pending());
    tokio::time::advance(DRAIN_GRACE - Duration::from_millis(1)).await;
    assert!(futures_util::poll!(&mut runner).is_pending());
    tokio::time::advance(Duration::from_millis(1)).await;
    runner.await.unwrap();
    // The job never finished: its result was not reported and `finish` was never released.
    assert!(r.results.try_recv().is_err());
    assert!(!r.finish.is_cancelled());
}

#[path = "tests/parser_grammar.rs"]
mod parser_grammar;

#[test]
fn cron_error_codes_round_trip_declared_fields() {
    let invalid = codes::invalid_cron("* *");
    assert_eq!(invalid.to_string(), "invalid cron expression `* *`");
    assert_eq!(
        CronError::of(&invalid),
        Some(CronError::InvalidCron { expression: "* *" })
    );
    let missing = codes::schedule_not_found(7);
    assert_eq!(missing.to_string(), "schedule 7 not found");
    assert_eq!(
        CronError::of(&missing),
        Some(CronError::ScheduleNotFound { id: 7 })
    );
    let limit = codes::limit_reached(3);
    assert_eq!(limit.to_string(), "schedule limit 3 reached");
    assert_eq!(
        CronError::of(&limit),
        Some(CronError::LimitReached { limit: 3 })
    );
}

#[tokio::test]
async fn doctor_operation_lists_removed_source_and_deleted_directory_together() {
    if ran_in_fixture() {
        return;
    }
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use sc_command::{Doctors, Ops};
    use tower::ServiceExt;

    let mut r = rig();
    let cron = memory(&r);
    let repo = temp_repo();
    let subdir = repo.path().join("deleted");
    std::fs::create_dir(&subdir).unwrap();
    let mut named = new("no-source", "ok");
    named.env_source = Some("test-source".into());
    named.job.spec["cwd"] = serde_json::json!(repo.path());
    named.env = JobEnv::new(Env::from([("TOKEN".into(), "secret-value".into())]));
    let id = cron.add(named).await.unwrap();
    cron.set_enabled(&id, false).await.unwrap();
    let mut local = new("no-directory", "ok");
    local.job.spec["cwd"] = serde_json::json!(subdir);
    cron.add(local).await.unwrap();
    cron.add(new("unaffected", "ok")).await.unwrap();
    std::fs::remove_dir(&subdir).unwrap();

    let mut restarted = cron.clone();
    restarted.invokers = Arc::new(Invokers::new());
    let doctors = Doctors::default();
    doctors.register(restarted);
    let mut ops = Ops::<()>::new();
    doctors.add_to(&mut ops).unwrap();
    let (router, _) = ops.build().unwrap().http.split_for_parts();
    let request = Request::post("/ops/system.doctor")
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert!(response.status().is_success());
    let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["ok"], true);
    let findings = body["data"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    for (finding, job, problem) in [
        (&findings[0], "no-directory", "cwd"),
        (&findings[1], "no-source", "not registered"),
    ] {
        assert_eq!(finding["level"], "error");
        let message = finding["message"].as_str().unwrap();
        assert!(message.contains(job) && message.contains(problem));
        assert!(!finding["hint"].as_str().unwrap().is_empty());
    }
    assert!(!body.to_string().contains("secret-value"));
    assert!(r.started.try_recv().is_err());
}

#[tokio::test]
async fn doctor_rechecks_source_and_work_tree_and_recovers_after_storage_error() {
    if ran_in_fixture() {
        return;
    }
    use sc_command::{DoctorLevel, DoctorRequest, Doctors};
    let r = rig();
    let cron = memory(&r);
    let repo = temp_repo();
    let mut job = new("checked", "ok");
    job.env_source = Some("test-source".into());
    job.job.spec["cwd"] = serde_json::json!(repo.path());
    cron.add(job).await.unwrap();
    cron.add(new("map-only", "ok")).await.unwrap();
    let doctors = Doctors::default();
    doctors.register(cron.clone());
    let run = || doctors.run(DoctorRequest::default());
    cron.storage.fail_next_select();
    let failure = run().await;
    assert_eq!(failure[0].level, DoctorLevel::Error);
    assert!(failure[0].message.contains("read saved schedules"));
    assert_eq!(run().await[0].level, DoctorLevel::Ok);
    r.fail_source.store(true, Ordering::SeqCst);
    let denied = run().await;
    assert_eq!(denied.len(), 1);
    assert_eq!(denied[0].level, DoctorLevel::Error);
    assert!(
        denied[0].message.contains("checked") && denied[0].message.contains("could not be read")
    );
    assert!(!denied[0].message.contains("env denied"));
    r.fail_source.store(false, Ordering::SeqCst);
    std::fs::remove_dir_all(repo.path().join(".git")).unwrap();
    init_git(repo.path(), true);
    let outside = run().await;
    assert_eq!(outside.len(), 1);
    assert_eq!(outside[0].level, DoctorLevel::Error);
    assert!(outside[0].message.contains("checked") && outside[0].message.contains("work tree"));
    assert!(
        doctors
            .run(DoctorRequest {
                skip: vec!["cron".into()]
            })
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn doctor_checks_only_requested_parent_names_and_never_prints_values() {
    use sc_command::{Doctor, DoctorLevel};
    const NAME: &str = "SC_CRON_DOCTOR_PRESENT";
    if ran_in_fixture() {
        return;
    }
    let r = rig();
    let cron = memory(&r);
    let mut supplied = new("present", "ok");
    supplied.env_passthrough = vec![NAME.into()];
    cron.add(supplied).await.unwrap();
    let mut invalid = new("missing-name", "ok");
    invalid.env_passthrough = vec!["MISSING".into(), "TOKEN=secret".into()];
    invalid.env = JobEnv::new(Env::from([("MISSING".into(), "saved-value".into())]));
    cron.add(invalid).await.unwrap();
    let findings = cron.check().await;
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].level, DoctorLevel::Error);
    let text = &findings[0].message;
    assert!(
        text.contains("missing-name")
            && text.contains("MISSING")
            && text.contains("invalid passthrough")
    );
    for value in ["secret", "private-value", "saved-value"] {
        assert!(!format!("{findings:?}").contains(value));
    }
}
