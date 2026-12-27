//! Application-owned composition for the shared SQLite cron table.

use std::sync::Arc;

use api_types::{
    CronAdd, CronId, CronInvokeError, CronJob, CronList, CronOutput, CronSchedule, CronScheduleId,
};
use sc_command::{ErrorKind, OpError};
use sc_cron::{Cron, CronApp, CronError, LogLevel, NewSchedule, Schedule};
use sc_invoke::{Env, ErrorKind as InvokeErrorKind, InvokeError, Invoker, Invokers, Job, JobKind};
use sc_runtime_db_sqlite::SharedDb;
use serde::Deserialize;
use serde_json::Value;

const SCHEDULES_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS sc_cron_schedules (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, body TEXT NOT NULL);";

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Config {
    max_schedule_rows: Option<u64>,
    log_level: LogLevel,
    environment: EnvironmentConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_schedule_rows: Some(10),
            log_level: LogLevel::All,
            environment: EnvironmentConfig::default(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct EnvironmentConfig {
    allow_process: Vec<String>,
}

impl Default for EnvironmentConfig {
    fn default() -> Self {
        Self {
            allow_process: vec!["PATH".to_owned(), "HOME".to_owned()],
        }
    }
}

struct App {
    allowed_environment: Vec<String>,
    lookup: fn(&str) -> Option<std::ffi::OsString>,
}

#[async_trait::async_trait]
impl CronApp for App {
    fn env(&self, _schedule: &Schedule) -> Result<Env, InvokeError> {
        self.allowed_environment
            .iter()
            .filter_map(|name| (self.lookup)(name).map(|value| (name, value)))
            .map(|(name, value)| {
                value
                    .into_string()
                    .map(|value| (name.clone(), value))
                    .map_err(|_| InvokeError {
                        kind: InvokeErrorKind::InvalidSpec,
                        message: format!("configured environment variable {name} is not Unicode"),
                    })
            })
            .collect()
    }
}

/// Opens the schedule table on the application's SQLite database and builds the invoker registry.
///
/// # Errors
///
/// Returns the configuration, schema, or invoker registration error.
pub fn open(
    value: &Value,
    database: SharedDb,
    logger: sc_command::observability::SharedCanonicalLog,
) -> Result<Scheduler, sc_runtime::RuntimeError> {
    let config = if value.is_null() {
        Config::default()
    } else {
        serde_json::from_value::<Config>(value.clone()).map_err(startup_failure)?
    };
    database
        .apply_schema(SCHEDULES_SCHEMA)
        .map_err(startup_failure)?;

    let mut invokers = Invokers::new();
    for invoker in [
        Box::new(sc_invoke::ProcessInvoker) as Box<dyn Invoker>,
        Box::new(sc_invoke::PythonInvoker),
        Box::new(monty_invoke::MontyInvoker::new(
            monty_types::ResourceLimits::default(),
        )),
    ] {
        invokers.register(invoker).map_err(startup_failure)?;
    }
    let mut cron = Cron::new(
        database,
        Arc::new(invokers),
        Arc::new(App {
            allowed_environment: config.environment.allow_process,
            lookup: |name| std::env::var_os(name),
        }),
    )
    .with_log(logger, config.log_level);
    if let Some(limit) = config.max_schedule_rows.and_then(std::num::NonZeroU64::new) {
        cron = cron.with_max_schedules(limit);
    }
    Ok(cron)
}

fn startup_failure(error: impl std::fmt::Display) -> sc_runtime::RuntimeError {
    sc_runtime::RuntimeError::stores_failed(
        "CRON.STARTUP",
        error.to_string(),
        "check the cron configuration and SQLite database, then restart the daemon",
        None,
    )
}

/// The scheduler on the application's shared SQLite database.
pub type Scheduler = Cron<SharedDb>;

pub(crate) async fn add(cron: Scheduler, request: CronAdd) -> Result<CronScheduleId, OpError> {
    let job = request.job;
    let kind = JobKind::new(&job.kind).map_err(|error| api_types::input_error(&error.message))?;
    let id = cron
        .add(NewSchedule {
            name: request.name,
            cron: request.cron,
            job: Job {
                kind,
                spec: job.spec,
                timeout: job.timeout,
            },
            input: request.input,
        })
        .await
        .map_err(map_error)?;
    Ok(CronScheduleId { id: id.get() })
}

pub(crate) async fn list(cron: Scheduler, _: CronList) -> Result<Vec<CronSchedule>, OpError> {
    Ok(cron
        .list()
        .await
        .map_err(map_error)?
        .into_iter()
        .map(schedule)
        .collect())
}

pub(crate) async fn remove(cron: Scheduler, request: CronId) -> Result<(), OpError> {
    cron.remove(&request.id.into()).await.map_err(map_error)
}

pub(crate) async fn enable(cron: Scheduler, request: CronId) -> Result<(), OpError> {
    cron.set_enabled(&request.id.into(), true)
        .await
        .map_err(map_error)
}

pub(crate) async fn disable(cron: Scheduler, request: CronId) -> Result<(), OpError> {
    cron.set_enabled(&request.id.into(), false)
        .await
        .map_err(map_error)
}

pub(crate) async fn trigger(cron: Scheduler, request: CronId) -> Result<CronOutput, OpError> {
    cron.trigger(&request.id.into())
        .await
        .map(CronOutput)
        .map_err(map_error)
}

fn schedule(value: Schedule) -> CronSchedule {
    let job = value.job;
    CronSchedule {
        id: value.id.get(),
        name: value.name,
        cron: value.cron.as_str().to_owned(),
        job: CronJob {
            kind: job.kind.into(),
            spec: job.spec,
            timeout: job.timeout,
        },
        input: value.input,
        enabled: value.enabled,
        next_due_at: value.next_due_at.to_string(),
        last_run_at: value.last_run_at.map(|timestamp| timestamp.to_string()),
        last_error: value.last_error.map(|error| CronInvokeError {
            kind: match &error.kind {
                InvokeErrorKind::InvalidSpec => "invalid_spec",
                InvokeErrorKind::UnknownKind => "unknown_kind",
                InvokeErrorKind::DuplicateKind => "duplicate_kind",
                InvokeErrorKind::SpawnFailed => "spawn_failed",
                InvokeErrorKind::Exited { .. } => "exited",
                InvokeErrorKind::BadOutput { .. } => "bad_output",
                InvokeErrorKind::Panicked => "panicked",
                InvokeErrorKind::TimedOut => "timed_out",
                InvokeErrorKind::Cancelled => "cancelled",
            }
            .into(),
            message: error.to_string(),
        }),
    }
}

fn map_error(error: CronError) -> OpError {
    match error {
        CronError::InvalidCron(_) => OpError::from_code(
            ErrorKind::InvalidInput,
            "CRON.INVALID_CRON",
            "the cron expression is invalid",
        ),
        CronError::Invoke(error) => {
            let (kind, code) = match &error.kind {
                InvokeErrorKind::InvalidSpec | InvokeErrorKind::UnknownKind => {
                    (ErrorKind::InvalidInput, "CRON.INVALID_JOB")
                }
                _ => (ErrorKind::Internal, "CRON.JOB_FAILED"),
            };
            OpError::from_code(kind, code, error.to_string())
        }
        CronError::NotFound(_) => OpError::from_code(
            ErrorKind::NotFound,
            "CRON.NOT_FOUND",
            "the schedule does not exist",
        ),
        CronError::Storage(error) => {
            OpError::from_code(ErrorKind::Internal, "CRON.STORAGE", error.to_string())
        }
        CronError::LimitReached { limit } => OpError::from_code(
            ErrorKind::Conflict,
            "CRON.LIMIT_REACHED",
            format!("the schedule limit of {limit} has been reached"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{add, list, open, trigger};
    use api_types::{CronAdd, CronId, CronList};
    use sc_command::observability::{CanonicalLog, SharedCanonicalLog};
    use sc_cron::CronApp;
    use sc_observability_types::{LogEvent, ServiceName, v2};
    use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
    use sc_storage::compat::StorageError;
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};
    use tower::ServiceExt;

    struct FailingInvoker(sc_invoke::ErrorKind);

    #[async_trait::async_trait]
    impl sc_invoke::Invoker for FailingInvoker {
        fn kind(&self) -> sc_invoke::JobKind {
            sc_invoke::JobKind::new("controlled").expect("fixed kind")
        }
        fn validate(&self, _: &Value) -> Result<(), sc_invoke::InvokeError> {
            if self.0 == sc_invoke::ErrorKind::InvalidSpec {
                Err(sc_invoke::InvokeError {
                    kind: self.0.clone(),
                    message: "original failure detail".into(),
                })
            } else {
                Ok(())
            }
        }
        async fn invoke(
            &self,
            _: &sc_invoke::Job,
            _: &Value,
            _: &sc_invoke::Env,
            _: tokio_util::sync::CancellationToken,
        ) -> Result<sc_invoke::Output, sc_invoke::InvokeError> {
            Err(sc_invoke::InvokeError {
                kind: self.0.clone(),
                message: "original failure detail".into(),
            })
        }
    }

    async fn post_json(
        router: axum::Router,
        name: sc_command::OpName,
        body: Value,
    ) -> (u16, Value) {
        let request =
            axum::http::Request::post(sc_command::op_path(name.as_str()).expect("operation path"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body.to_string()))
                .expect("request");
        let response = router.oneshot(request).await.expect("response");
        let status = response.status().as_u16();
        let body = axum::body::to_bytes(response.into_body(), 8192)
            .await
            .expect("body");
        (
            status,
            serde_json::from_slice(&body).expect("JSON envelope"),
        )
    }

    #[tokio::test]
    async fn http_errors_distinguish_invalid_jobs_from_failed_runs() {
        let check = async {
            use sc_invoke::{ErrorKind as Kind, Invokers};
            let mut failures = Vec::new();
            for kind in [
                Kind::InvalidSpec,
                Kind::UnknownKind,
                Kind::Exited { code: Some(7) },
                Kind::Exited { code: None },
                Kind::TimedOut,
                Kind::Cancelled,
                Kind::Panicked,
                Kind::SpawnFailed,
                Kind::BadOutput { item: 3 },
            ] {
                let database = SharedDb::open_in_memory_with_observability(Arc::new(NullSqliteLog))
                    .expect("database");
                database
                    .apply_schema(super::SCHEDULES_SCHEMA)
                    .expect("schedule schema");
                let mut invokers = Invokers::new();
                invokers
                    .register(Box::new(FailingInvoker(kind.clone())))
                    .expect("controlled invoker");
                let cron = sc_cron::Cron::new(
                    database,
                    Arc::new(invokers),
                    Arc::new(super::App {
                        allowed_environment: Vec::new(),
                        lookup: |_| None,
                    }),
                );
                let mut ops = sc_command::Ops::new();
                crate::ops::register_cron(&mut ops, crate::ops::Binding::Live(cron));
                let (router, _) = ops
                    .build()
                    .expect("cron registrations")
                    .http
                    .split_for_parts();
                let validation = matches!(kind, Kind::InvalidSpec | Kind::UnknownKind);
                let job_kind = if kind == Kind::UnknownKind {
                    "missing"
                } else {
                    "controlled"
                };
                let body = json!({
                    "name": "controlled",
                    "cron": "0 * * * * *",
                    "job": {
                        "kind": job_kind,
                        "spec": null,
                        "timeout": {"secs": 1800, "nanos": 0}
                    },
                    "input": null
                });
                let (add_status, added) =
                    post_json(router.clone(), api_types::CRON_ADD, body).await;
                let (status, envelope) = if validation {
                    (add_status, added)
                } else {
                    assert_eq!(add_status, 200);
                    assert_eq!(added["ok"], true, "{added}");
                    post_json(
                        router,
                        api_types::CRON_TRIGGER,
                        json!({"id": added["data"]["id"]}),
                    )
                    .await
                };
                let expected_status = if validation { 400 } else { 500 };
                let expected_kind = if validation {
                    "invalid_input"
                } else {
                    "internal"
                };
                let expected_code = if validation {
                    "CRON.INVALID_JOB"
                } else {
                    "CRON.JOB_FAILED"
                };
                let expected_message = if kind == Kind::UnknownKind {
                    "UnknownKind: Unregistered job kind".into()
                } else {
                    format!("{kind:?}: original failure detail")
                };
                if status != expected_status
                    || envelope["ok"] != false
                    || envelope["error"]["kind"] != expected_kind
                    || envelope["error"]["code"] != expected_code
                    || envelope["error"]["message"] != expected_message
                {
                    failures.push(format!("{kind:?}: expected {expected_kind}/{expected_code}/{expected_message}, got {envelope}"));
                }
            }
            assert!(failures.is_empty(), "{}", failures.join("\n"));
        };
        hexide_testing::await_guarded(check, &"HTTP error classification over every invoke kind")
            .await;
    }

    #[derive(Debug)]
    struct EventLog {
        service: ServiceName,
        events: Mutex<Vec<LogEvent>>,
    }

    impl EventLog {
        fn new() -> Self {
            Self {
                service: ServiceName::new("generated-daemon").expect("valid service name"),
                events: Mutex::new(Vec::new()),
            }
        }

        fn events(&self) -> Vec<LogEvent> {
            self.events
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        }
    }

    impl CanonicalLog for EventLog {
        fn service_name(&self) -> &ServiceName {
            &self.service
        }

        fn emit(&self, event: LogEvent) -> Result<(), v2::EventError> {
            self.events
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(event);
            Ok(())
        }
    }

    struct NullSqliteLog;

    impl SqliteObservability for NullSqliteLog {
        fn emit(&self, _event: SqliteObservabilityEvent) -> Result<(), StorageError> {
            Ok(())
        }
    }

    async fn run_job(cron: &sc_cron::Cron<SharedDb>, kind: &str, spec: Value) -> Value {
        let added = add(
            cron.clone(),
            serde_json::from_value(json!({
                "name": kind,
                "cron": "0 * * * * *",
                "job": {"kind": kind, "spec": spec, "timeout": {"secs": 1800, "nanos": 0}},
                "input": {"source": "generated-daemon"}
            }))
            .expect("typed job"),
        )
        .await
        .expect("generated cron add");
        let triggered = trigger(cron.clone(), CronId { id: added.id })
            .await
            .expect("generated cron trigger");
        serde_json::to_value(triggered).expect("trigger result")
    }

    fn schedule_body(name: &str) -> CronAdd {
        serde_json::from_value(json!({
            "name": name,
            "cron": "0 * * * * *",
            "job": {
                "kind": "process",
                "spec": {"argv": [python_command(), "-c", "pass"]},
                "timeout": {"secs": 1800, "nanos": 0}
            },
            "input": Value::Null
        }))
        .expect("typed schedule")
    }

    fn open_with_config(config: Value) -> sc_cron::Cron<SharedDb> {
        let logger: SharedCanonicalLog = Arc::new(EventLog::new());
        let database = SharedDb::open_in_memory_with_observability(Arc::new(NullSqliteLog))
            .expect("in-memory application database opens");
        open(&config, database, logger).expect("configured cron opens")
    }

    fn default_cron_config() -> Value {
        let config: Value = serde_json::from_str(include_str!("../../../config/default.json"))
            .expect("generated default config is valid JSON");
        config.get("cron").cloned().unwrap_or(Value::Null)
    }

    fn fixture_schedule() -> sc_cron::Schedule {
        serde_json::from_value(json!({
            "id": 1,
            "name": "environment-check",
            "cron": "* * * * * *",
            "job": {
                "kind": "process",
                "spec": {"argv": ["unused"]},
                "timeout": {"secs": 1, "nanos": 0}
            },
            "input": null,
            "enabled": true,
            "next_due_at": "1970-01-01T00:00:00Z",
            "last_run_at": null,
            "last_error": null
        }))
        .expect("fixed schedule is valid")
    }

    fn default_app(lookup: fn(&str) -> Option<std::ffi::OsString>) -> super::App {
        let config: super::Config = serde_json::from_value(default_cron_config())
            .expect("generated cron defaults are valid");
        super::App {
            allowed_environment: config.environment.allow_process,
            lookup,
        }
    }

    #[test]
    fn app_env_passes_only_allowlisted_variables() {
        let app = default_app(|name| match name {
            "PATH" => Some("/fixture/path".into()),
            "HOME" => Some("/fixture/home".into()),
            "OUTSIDE_CRON_ALLOWLIST" => Some("must-not-leak".into()),
            _ => None,
        });
        let env = app
            .env(&fixture_schedule())
            .expect("allowlisted environment is valid");
        assert_eq!(
            env,
            std::collections::BTreeMap::from([
                ("PATH".to_owned(), "/fixture/path".to_owned()),
                ("HOME".to_owned(), "/fixture/home".to_owned()),
            ])
        );
    }

    #[cfg(unix)]
    #[test]
    fn app_env_refuses_a_non_unicode_allowlisted_variable() {
        use std::os::unix::ffi::OsStringExt;
        let app = default_app(|name| {
            (name == "PATH").then(|| std::ffi::OsString::from_vec(vec![0x66, 0xff]))
        });
        let error = app
            .env(&fixture_schedule())
            .expect_err("a non-Unicode value is refused");
        assert_eq!(error.kind, sc_invoke::ErrorKind::InvalidSpec);
        assert!(error.message.contains("PATH"), "{}", error.message);
    }

    fn python_command() -> &'static str {
        if cfg!(windows) { "python" } else { "python3" }
    }

    #[tokio::test]
    async fn configured_default_caps_ten_rows_and_zero_means_unlimited() {
        let capped = open_with_config(default_cron_config());
        for index in 0..10 {
            add(capped.clone(), schedule_body(&format!("schedule-{index}")))
                .await
                .expect("schedule is below the default limit");
        }
        let error = add(capped.clone(), schedule_body("schedule-10"))
            .await
            .expect_err("the default limit rejects the eleventh row");
        assert_eq!(error.code.as_str(), "CRON.LIMIT_REACHED");

        let unlimited = open_with_config(json!({"max_schedule_rows": 0}));
        for index in 0..11 {
            add(
                unlimited.clone(),
                schedule_body(&format!("unlimited-{index}")),
            )
            .await
            .expect("zero disables the row limit");
        }
    }

    #[tokio::test]
    async fn default_generated_cron_runs_process_and_monty_and_logs_without_storing_output() {
        let logger = Arc::new(EventLog::new());
        let shared_logger: SharedCanonicalLog = logger.clone();
        let database = SharedDb::open_in_memory_with_observability(Arc::new(NullSqliteLog))
            .expect("in-memory application database opens");
        let cron =
            open(&default_cron_config(), database, shared_logger).expect("default cron opens");
        let missing_program = std::env::temp_dir()
            .join("generated-cron-probe-never-created")
            .join("program");
        let process = add(
            cron.clone(),
            serde_json::from_value(json!({
                "name": "process",
                "cron": "0 * * * * *",
                "job": {"kind": "process", "spec": {"argv": [missing_program]}, "timeout": {"secs": 1800, "nanos": 0}},
                "input": {"source": "generated-daemon"}
            }))
            .expect("typed process job"),
        )
        .await
        .expect("the default registry accepts a process job");
        let failed = trigger(cron.clone(), CronId { id: process.id })
            .await
            .expect_err("the process invoker runs and cannot spawn a missing program");
        assert_eq!(failed.code.as_str(), "CRON.JOB_FAILED");
        assert!(
            failed.message.starts_with("SpawnFailed"),
            "{}",
            failed.message
        );
        let mut unknown = schedule_body("unknown-kind");
        unknown.job.kind = "missing".into();
        let error = add(cron.clone(), unknown)
            .await
            .expect_err("an unregistered kind is refused");
        assert_eq!(error.code.as_str(), "CRON.INVALID_JOB");
        let monty = run_job(
            &cron,
            "monty",
            json!({"source": "[{'line': 'monty-one'}, {'line': 'monty-two'}]"}),
        )
        .await;

        let events = logger.events();
        assert_eq!(events.len(), 2);
        assert!(
            events
                .iter()
                .all(|event| event.target.as_str() == "cron.run"
                    && event.action.as_str() == "invoke")
        );
        assert_eq!(events[0].fields["outcome_kind"], "SpawnFailed");
        assert_eq!(events[0].fields["output"], json!([]));
        assert_eq!(events[1].fields["output"], monty);
        assert_eq!(monty, json!([{"line": "monty-one"}, {"line": "monty-two"}]));

        let schedules =
            serde_json::to_value(list(cron, CronList {}).await.expect("generated cron list"))
                .expect("cron list JSON");
        let rows = schedules.as_array().expect("cron list is an array");
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.get("output").is_none()));
        assert!(
            rows.iter()
                .all(|row| row["input"] == json!({"source": "generated-daemon"}))
        );
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cron_mirror_matches_live_json() {
        for (kind, expected_kind) in [
            (InvokeErrorKind::InvalidSpec, "invalid_spec"),
            (InvokeErrorKind::UnknownKind, "unknown_kind"),
            (InvokeErrorKind::DuplicateKind, "duplicate_kind"),
            (InvokeErrorKind::SpawnFailed, "spawn_failed"),
            (InvokeErrorKind::Exited { code: Some(7) }, "exited"),
            (InvokeErrorKind::Exited { code: None }, "exited"),
            (InvokeErrorKind::BadOutput { item: 3 }, "bad_output"),
            (InvokeErrorKind::Panicked, "panicked"),
            (InvokeErrorKind::TimedOut, "timed_out"),
            (InvokeErrorKind::Cancelled, "cancelled"),
        ] {
            let mut value: Schedule = serde_json::from_value(json!({
                "id": 1, "name": "wire", "cron": "0 * * * * *",
                "job": {"kind": "process", "spec": {}, "timeout": {"secs": 1, "nanos": 7}},
                "input": null, "enabled": true, "next_due_at": "2026-01-01T00:00:00Z",
                "last_run_at": "2025-12-31T23:59:59Z", "last_error": null
            }))
            .expect("schedule wire");
            let expected_message = format!("{kind:?}: failure");
            value.last_error = Some(InvokeError {
                kind,
                message: "failure".into(),
            });
            let live = serde_json::to_value(&value).expect("live wire");
            let mut expected = live.clone();
            expected["last_error"]["kind"] = json!(expected_kind);
            expected["last_error"]["message"] = json!(expected_message);
            assert_eq!(
                serde_json::to_value(schedule(value)).expect("mirror wire"),
                expected
            );
            let input: CronAdd = serde_json::from_value(json!({
                "name": live["name"], "cron": live["cron"], "job": live["job"], "input": live["input"]
            })).expect("request mirror");
            assert_eq!(
                serde_json::to_value(input.job).expect("job wire"),
                live["job"]
            );
        }
        let output: sc_invoke::Output = vec![json!({"row": 1}), Value::Null];
        let wire = serde_json::to_value(&output).expect("live output");
        let mirror: CronOutput = serde_json::from_value(wire.clone()).expect("output mirror");
        assert_eq!(serde_json::to_value(mirror).expect("mirrored output"), wire);
    }
}
