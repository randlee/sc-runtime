//! Application-owned composition for the shared SQLite cron table.

use std::sync::Arc;

use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
};
use sc_command::{Envelope, ErrorKind, OpError};
use sc_cron::{Cron, CronApp, CronError, LogLevel, NewSchedule, Schedule, ScheduleId};
use sc_invoke::{Env, ErrorKind as InvokeErrorKind, InvokeError, Invoker, Invokers, Job};
use sc_runtime_db_sqlite::SharedDb;
use serde::Deserialize;
use serde_json::Value;
use utoipa_axum::{router::OpenApiRouter, routes};

const SCHEDULES_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS sc_cron_schedules (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, body TEXT NOT NULL);";

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Config {
    max_schedule_rows: Option<u64>,
    log_level: ConfigLogLevel,
    environment: EnvironmentConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_schedule_rows: Some(10),
            log_level: ConfigLogLevel::All,
            environment: EnvironmentConfig::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ConfigLogLevel {
    #[default]
    All,
    Errors,
    Off,
}

impl From<ConfigLogLevel> for LogLevel {
    fn from(value: ConfigLogLevel) -> Self {
        match value {
            ConfigLogLevel::All => Self::All,
            ConfigLogLevel::Errors => Self::Errors,
            ConfigLogLevel::Off => Self::Off,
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
}

#[async_trait::async_trait]
impl CronApp for App {
    fn env(&self, _schedule: &Schedule) -> Result<Env, InvokeError> {
        self.allowed_environment
            .iter()
            .filter_map(|name| std::env::var_os(name).map(|value| (name, value)))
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

    async fn on_result(
        &self,
        _schedule: &Schedule,
        _result: &Result<sc_invoke::Output, InvokeError>,
    ) {
    }
}

/// Opens the schedule table on the application's SQLite database and builds the invoker registry.
pub(crate) fn open(
    value: &Value,
    database: SharedDb,
    logger: sc_command::observability::SharedCanonicalLog,
) -> Result<Cron<SharedDb>, String> {
    let config = if value.is_null() {
        Config::default()
    } else {
        serde_json::from_value::<Config>(value.clone()).map_err(|error| error.to_string())?
    };
    database
        .apply_schema(SCHEDULES_SCHEMA)
        .map_err(|error| error.to_string())?;

    let mut invokers = Invokers::new();
    for invoker in [
        Box::new(sc_invoke::ProcessInvoker) as Box<dyn Invoker>,
        Box::new(sc_invoke::PythonInvoker),
        Box::new(monty_invoke::MontyInvoker::new(
            monty_types::ResourceLimits::default(),
        )),
    ] {
        invokers
            .register(invoker)
            .map_err(|error| error.to_string())?;
    }
    let mut cron = Cron::new(
        database,
        Arc::new(invokers),
        Arc::new(App {
            allowed_environment: config.environment.allow_process,
        }),
    )
    .with_log(logger, config.log_level.into());
    if let Some(limit) = config.max_schedule_rows.and_then(std::num::NonZeroU64::new) {
        cron = cron.with_max_schedules(limit);
    }
    Ok(cron)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddRequest {
    name: String,
    cron: String,
    job: Job,
    input: Value,
}

pub(crate) async fn invoke(
    cron: &Cron<SharedDb>,
    verb: &str,
    body: Value,
) -> Result<Value, OpError> {
    match verb {
        "add" => {
            let request: AddRequest = parse(body)?;
            let id = cron
                .add(NewSchedule {
                    name: request.name,
                    cron: request.cron,
                    job: request.job,
                    input: request.input,
                })
                .await
                .map_err(map_error)?;
            Ok(serde_json::json!({"id": id.get()}))
        }
        "list" => {
            serde_json::to_value(cron.list().await.map_err(map_error)?).map_err(internal_error)
        }
        "remove" => {
            let id = schedule_id(&body)?;
            cron.remove(&id).await.map_err(map_error)?;
            Ok(Value::Null)
        }
        "enable" | "disable" => {
            let id = schedule_id(&body)?;
            cron.set_enabled(&id, verb == "enable")
                .await
                .map_err(map_error)?;
            Ok(Value::Null)
        }
        "trigger" => {
            let id = schedule_id(&body)?;
            serde_json::to_value(cron.trigger(&id).await.map_err(map_error)?)
                .map_err(internal_error)
        }
        _ => Err(invalid_request()),
    }
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, OpError> {
    serde_json::from_value(value).map_err(|_| invalid_request())
}

fn schedule_id(value: &Value) -> Result<ScheduleId, OpError> {
    value
        .get("id")
        .and_then(Value::as_i64)
        .map(ScheduleId::from)
        .ok_or_else(invalid_request)
}

fn invalid_request() -> OpError {
    OpError::from_code(
        ErrorKind::InvalidInput,
        "CRON.INVALID_REQUEST",
        "the cron request is invalid",
    )
}

fn internal_error(error: serde_json::Error) -> OpError {
    OpError::from_code(
        ErrorKind::Internal,
        "CRON.RESPONSE_ENCODING",
        error.to_string(),
    )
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

/// Registers the six schedule operations on the generated daemon's HTTP router.
pub(crate) fn router(cron: Cron<SharedDb>) -> OpenApiRouter {
    OpenApiRouter::new()
        .routes(routes!(add_route))
        .routes(routes!(list_route))
        .routes(routes!(remove_route))
        .routes(routes!(enable_route))
        .routes(routes!(disable_route))
        .routes(routes!(trigger_route))
        .with_state(cron)
}

async fn http_dispatch(
    cron: Cron<SharedDb>,
    verb: &'static str,
    body: Result<Json<Value>, JsonRejection>,
) -> Envelope<Value> {
    match body {
        Ok(Json(body)) => Envelope::from(invoke(&cron, verb, body).await),
        Err(_) => Envelope::failure(invalid_request()),
    }
}

#[utoipa::path(post, path = api_types::CRON_ADD_PATH, request_body = Value, responses((status = 200)))]
async fn add_route(
    State(cron): State<Cron<SharedDb>>,
    body: Result<Json<Value>, JsonRejection>,
) -> Envelope<Value> {
    http_dispatch(cron, "add", body).await
}

#[utoipa::path(post, path = api_types::CRON_LIST_PATH, request_body = Value, responses((status = 200)))]
async fn list_route(
    State(cron): State<Cron<SharedDb>>,
    body: Result<Json<Value>, JsonRejection>,
) -> Envelope<Value> {
    http_dispatch(cron, "list", body).await
}

#[utoipa::path(post, path = api_types::CRON_REMOVE_PATH, request_body = Value, responses((status = 200)))]
async fn remove_route(
    State(cron): State<Cron<SharedDb>>,
    body: Result<Json<Value>, JsonRejection>,
) -> Envelope<Value> {
    http_dispatch(cron, "remove", body).await
}

#[utoipa::path(post, path = api_types::CRON_ENABLE_PATH, request_body = Value, responses((status = 200)))]
async fn enable_route(
    State(cron): State<Cron<SharedDb>>,
    body: Result<Json<Value>, JsonRejection>,
) -> Envelope<Value> {
    http_dispatch(cron, "enable", body).await
}

#[utoipa::path(post, path = api_types::CRON_DISABLE_PATH, request_body = Value, responses((status = 200)))]
async fn disable_route(
    State(cron): State<Cron<SharedDb>>,
    body: Result<Json<Value>, JsonRejection>,
) -> Envelope<Value> {
    http_dispatch(cron, "disable", body).await
}

#[utoipa::path(post, path = api_types::CRON_TRIGGER_PATH, request_body = Value, responses((status = 200)))]
async fn trigger_route(
    State(cron): State<Cron<SharedDb>>,
    body: Result<Json<Value>, JsonRejection>,
) -> Envelope<Value> {
    http_dispatch(cron, "trigger", body).await
}

#[cfg(test)]
mod tests {
    use super::{http_dispatch, invoke, open};
    use axum::Json;
    use sc_command::observability::{CanonicalLog, SharedCanonicalLog};
    use sc_cron::CronApp;
    use sc_observability_types::{LogEvent, ServiceName, v2};
    use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
    use sc_storage::StorageError;
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};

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

    async fn post_json(address: std::net::SocketAddr, path: &str, body: Value) -> (u16, Value) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(address)
            .await
            .expect("HTTP connect");
        let body = body.to_string();
        let request = format!(
            "POST {path} HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream
            .write_all(request.as_bytes())
            .await
            .expect("HTTP request");
        let mut response = String::new();
        stream
            .read_to_string(&mut response)
            .await
            .expect("HTTP response");
        let (headers, body) = response.split_once("\r\n\r\n").expect("HTTP headers");
        let status = headers
            .split_whitespace()
            .nth(1)
            .expect("HTTP status")
            .parse()
            .expect("numeric HTTP status");
        (status, serde_json::from_str(body).expect("JSON envelope"))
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
                    }),
                );
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                    .await
                    .expect("HTTP listener");
                let address = listener.local_addr().expect("bound address");
                let (router, _) = super::router(cron).split_for_parts();
                let server = tokio::spawn(async move {
                    axum::serve(listener, router).await.expect("HTTP server");
                });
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
                let (add_status, added) = post_json(address, api_types::CRON_ADD_PATH, body).await;
                let (status, envelope) = if validation {
                    (add_status, added)
                } else {
                    assert_eq!(add_status, 200);
                    assert_eq!(added["ok"], true, "{added}");
                    post_json(
                        address,
                        api_types::CRON_TRIGGER_PATH,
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
                server.abort();
                assert!(server.await.expect_err("server aborted").is_cancelled());
            }
            assert!(failures.is_empty(), "{}", failures.join("\n"));
        };
        tokio::time::timeout(std::time::Duration::from_secs(1800), check)
            .await
            .expect("failure-only guard: HTTP classification test hung");
    }

    const ENV_TEST_CHILD: &str = "SC_CRON_ENV_TEST_CHILD";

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
        let added = http_dispatch(
            cron.clone(),
            "add",
            Ok(Json(json!({
                "name": kind,
                "cron": "0 * * * * *",
                "job": {"kind": kind, "spec": spec, "timeout": {"secs": 1800, "nanos": 0}},
                "input": {"source": "generated-daemon"}
            }))),
        )
        .await;
        assert!(added.is_ok(), "generated cron add: {:?}", added.error());
        let id = added.data().expect("generated cron add has data")["id"]
            .as_i64()
            .expect("cron id is an integer");
        let triggered = http_dispatch(cron.clone(), "trigger", Ok(Json(json!({"id": id})))).await;
        assert!(
            triggered.is_ok(),
            "generated cron trigger: {:?}",
            triggered.error()
        );
        triggered
            .data()
            .expect("generated cron trigger has data")
            .clone()
    }

    fn schedule_body(name: &str) -> Value {
        json!({
            "name": name,
            "cron": "0 * * * * *",
            "job": {
                "kind": "process",
                "spec": {"argv": [python_command(), "-c", "pass"]},
                "timeout": {"secs": 1800, "nanos": 0}
            },
            "input": Value::Null
        })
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

    #[test]
    fn app_env_filters_process_environment_in_isolated_child() {
        if std::env::var_os(ENV_TEST_CHILD).is_some() {
            let config: super::Config = serde_json::from_value(default_cron_config())
                .expect("generated cron defaults are valid");
            let app = super::App {
                allowed_environment: config.environment.allow_process,
            };
            let schedule: sc_cron::Schedule = serde_json::from_value(json!({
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
            .expect("fixed schedule is valid");
            let env = app
                .env(&schedule)
                .expect("allowlisted environment is valid");
            assert_eq!(
                env,
                std::collections::BTreeMap::from([
                    ("PATH".to_owned(), "/fixture/path".to_owned()),
                    ("HOME".to_owned(), "/fixture/home".to_owned()),
                ])
            );
            return;
        }

        let output = std::process::Command::new(
            std::env::current_exe().expect("test executable path is available"),
        )
        .arg("--exact")
        .arg("cron::tests::app_env_filters_process_environment_in_isolated_child")
        .env_clear()
        .env("PATH", "/fixture/path")
        .env("HOME", "/fixture/home")
        .env("OUTSIDE_CRON_ALLOWLIST", "must-not-leak")
        .env(ENV_TEST_CHILD, "1")
        .output()
        .expect("isolated environment test child starts");
        assert!(
            output.status.success(),
            "isolated environment assertion failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn python_command() -> &'static str {
        if cfg!(windows) { "python" } else { "python3" }
    }

    #[tokio::test]
    async fn configured_default_caps_ten_rows_and_zero_means_unlimited() {
        let capped = open_with_config(default_cron_config());
        for index in 0..10 {
            invoke(&capped, "add", schedule_body(&format!("schedule-{index}")))
                .await
                .expect("schedule is below the default limit");
        }
        let error = invoke(&capped, "add", schedule_body("schedule-10"))
            .await
            .expect_err("the default limit rejects the eleventh row");
        assert_eq!(error.code.as_str(), "CRON.LIMIT_REACHED");

        let unlimited = open_with_config(json!({"max_schedule_rows": 0}));
        for index in 0..11 {
            invoke(
                &unlimited,
                "add",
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
        let process = run_job(
            &cron,
            "process",
            json!({
                "argv": [
                    python_command(),
                    "-c",
                    "import json; print(json.dumps({'line':'process-one'})); print(json.dumps({'line':'process-two'}))"
                ]
            }),
        )
        .await;
        let monty = run_job(
            &cron,
            "monty",
            json!({"source": "[{'line': 'monty-one'}, {'line': 'monty-two'}]"}),
        )
        .await;

        let events = logger.events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].target.as_str(), "cron.run");
        assert_eq!(events[0].action.as_str(), "invoke");
        assert_eq!(events[0].fields["output"], process);
        assert_eq!(events[1].target.as_str(), "cron.run");
        assert_eq!(events[1].action.as_str(), "invoke");
        assert_eq!(events[1].fields["output"], monty);
        assert_eq!(monty, json!([{"line": "monty-one"}, {"line": "monty-two"}]));

        let schedules = http_dispatch(cron, "list", Ok(Json(Value::Null))).await;
        assert!(
            schedules.is_ok(),
            "generated cron list: {:?}",
            schedules.error()
        );
        let schedules = schedules.data().expect("generated cron list has data");
        let rows = schedules.as_array().expect("cron list is an array");
        assert_eq!(rows.len(), 2);
        assert!(
            rows.iter()
                .all(|row| row["input"] == json!({"source": "generated-daemon"}))
        );
        assert!(rows.iter().all(|row| row.get("output").is_none()));
    }
}
