//! Application-owned composition for the shared SQLite cron table.

use std::sync::Arc;

use api_types::{
    CronAdd, CronId, CronInvokeError, CronJob, CronList, CronOutput, CronSchedule, CronScheduleId,
};
use sc_cron::{Cron, CronApp, LogLevel, NewSchedule, ScheduleView};
use sc_error::Error;
#[cfg(test)]
use sc_error::Error as InvokeError;
#[cfg(test)]
use sc_invoke::codes;
use sc_invoke::{Invoker, Invokers, Job, JobEnv, JobKind};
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

struct App(sc_command::observability::SharedCanonicalLog);

#[async_trait::async_trait]
impl CronApp for App {
    async fn on_result(&self, schedule: &sc_cron::Schedule, result: &Result<sc_invoke::Output, Error>) {
        if let Err(error) = result {
            notify_failure(&self.0, &schedule.name, error);
        }
    }
}

fn notify_failure(
    logger: &sc_command::observability::SharedCanonicalLog,
    schedule_name: &str,
    error: &Error,
) {
    let message = format!("cron schedule `{schedule_name}` failed: {error}");
    if let Some(mut event) = sc_command::observability::event(
        logger.service_name().clone(),
        "cron",
        "schedule_failure",
        sc_observability_types::Level::Error,
        Some("failure"),
        Some(("CRON.SCHEDULE_FAILED", &message, "inspect the schedule and its invocation configuration")),
    ) {
        event.message = Some(message);
        let _ = logger.emit(event);
    }
}

fn parse_config(value: &Value) -> Result<Config, Error> {
    if value.is_null() {
        Ok(Config::default())
    } else {
        serde_json::from_value::<Config>(value.clone()).map_err(startup_failure)
    }
}

/// Opens the schedule table on the application's SQLite database and returns the scheduler and its process environment allowlist.
///
/// # Errors
///
/// Returns the configuration, schema, or invoker registration error.
pub fn open(
    value: &Value,
    database: SharedDb,
    logger: sc_command::observability::SharedCanonicalLog,
) -> Result<(Scheduler, Vec<String>), sc_error::Error> {
    let config = parse_config(value)?;
    database
        .apply_schema(SCHEDULES_SCHEMA)
        .map_err(startup_failure)?;

    let mut invokers = Invokers::new();
    crate::env_sources::register(invokers.env_sources_mut())?;
    for invoker in [
        Box::new(sc_invoke::ProcessInvoker) as Box<dyn Invoker>,
        Box::new(sc_invoke::PythonInvoker),
        Box::new(monty_invoke::MontyInvoker::new(
            monty_types::ResourceLimits::default(),
        )),
    ] {
        invokers.register(invoker).map_err(startup_failure)?;
    }
    let mut cron =
        Cron::new(database, Arc::new(invokers), Arc::new(App(Arc::clone(&logger))))
            .with_log(logger, config.log_level);
    if let Some(limit) = config.max_schedule_rows.and_then(std::num::NonZeroU64::new) {
        cron = cron.with_max_schedules(limit);
    }
    Ok((cron, config.environment.allow_process))
}

fn startup_failure(error: impl std::fmt::Display) -> Error {
    let cause = error.to_string();
    crate::codes::cron_startup(&cause).with_message(cause)
}

/// The scheduler on the application's shared SQLite database.
pub type Scheduler = Cron<SharedDb>;

pub(crate) async fn add(
    cron: Scheduler,
    allow_process: &[String],
    request: CronAdd,
) -> Result<CronScheduleId, Error> {
    let job = request.job;
    let kind = JobKind::new(&job.kind).map_err(|error| api_types::input_error(&error.message()))?;
    let env_source = match job.spec.get("env_source") {
        None | Some(Value::Null) => None,
        Some(Value::String(source)) => Some(source.clone()),
        Some(_) => return Err(api_types::input_error("job env_source must be a string")),
    };
    let env = job
        .spec
        .get("env")
        .cloned()
        .map(serde_json::from_value::<JobEnv>)
        .transpose()
        .map_err(|error| api_types::input_error(&error.to_string()))?
        .unwrap_or_default();
    let env_passthrough = job
        .spec
        .get("env_passthrough")
        .cloned()
        .map(serde_json::from_value::<Vec<String>>)
        .transpose()
        .map_err(|error| api_types::input_error(&error.to_string()))?
        .unwrap_or_default();
    if env_passthrough
        .iter()
        .any(|name| !allow_process.contains(name))
    {
        return Err(api_types::input_error(
            "job env_passthrough contains a name outside cron.environment.allow_process",
        ));
    }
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
            env,
            env_source,
            env_passthrough,
        })
        .await?;
    Ok(CronScheduleId { id: id.get() })
}

#[derive(serde::Serialize, utoipa::ToSchema, schemars::JsonSchema)]
#[serde(transparent)]
pub(crate) struct CronSchedules(Vec<CronSchedule>);

pub(crate) async fn list(cron: Scheduler, _: CronList) -> Result<CronSchedules, Error> {
    Ok(CronSchedules(cron.list().await?.into_iter().map(schedule).collect()))
}

pub(crate) async fn remove(cron: Scheduler, request: CronId) -> Result<(), Error> {
    cron.remove(&request.id.into()).await
}

pub(crate) async fn enable(cron: Scheduler, request: CronId) -> Result<(), Error> {
    cron.set_enabled(&request.id.into(), true).await
}

pub(crate) async fn disable(cron: Scheduler, request: CronId) -> Result<(), Error> {
    cron.set_enabled(&request.id.into(), false).await
}

pub(crate) async fn trigger(cron: Scheduler, request: CronId) -> Result<CronOutput, Error> {
    cron.trigger(&request.id.into()).await.map(CronOutput)
}

fn schedule(value: ScheduleView) -> CronSchedule {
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
        env_source: value.env_source,
        env_passthrough: value.env_passthrough,
        env_names: value.env_names,
        enabled: value.enabled,
        next_due_at: value.next_due_at.to_string(),
        last_run_at: value.last_run_at.map(|timestamp| timestamp.to_string()),
        last_error: value.last_error.map(|error| {
            let code = error["code"].as_str().unwrap_or("INVOKE.UNKNOWN");
            let kind = code
                .strip_prefix("INVOKE.")
                .unwrap_or(code)
                .to_ascii_lowercase();
            CronInvokeError {
                kind: if kind == "killed" {
                    "exited".into()
                } else {
                    kind
                },
                message: error["message"].as_str().unwrap_or_default().to_owned(),
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::{InvokeError, add as add_with_allowlist, codes, list, notify_failure, open, trigger};
    use api_types::{CronAdd, CronId, CronList};
    use sc_command::observability::{CanonicalLog, SharedCanonicalLog};
    use sc_error::Error as StorageError;
    use sc_observability_types::{LogEvent, ServiceName, v2};
    use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};
    use tower::ServiceExt;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Failure {
        InvalidSpec,
        UnknownKind,
        Exited { code: Option<i64> },
        TimedOut,
        Cancelled,
        Panicked,
        SpawnFailed,
        BadOutput { item: usize },
    }

    fn failure(kind: &Failure) -> InvokeError {
        let detail = "original failure detail";
        match kind {
            Failure::InvalidSpec => codes::invalid_spec(detail),
            Failure::UnknownKind => codes::unknown_kind(detail),
            Failure::Exited { code: Some(code) } => codes::exited(*code, detail),
            Failure::Exited { code: None } => codes::killed(detail),
            Failure::TimedOut => codes::timed_out(detail),
            Failure::Cancelled => codes::cancelled(detail),
            Failure::Panicked => codes::panicked(detail),
            Failure::SpawnFailed => codes::spawn_failed(detail),
            Failure::BadOutput { item } => codes::bad_output(*item, detail),
        }
    }

    struct FailingInvoker(Failure);

    #[async_trait::async_trait]
    impl sc_invoke::Invoker for FailingInvoker {
        fn kind(&self) -> sc_invoke::JobKind {
            sc_invoke::JobKind::new("controlled").expect("fixed kind")
        }
        fn validate(&self, _: &Value) -> Result<(), InvokeError> {
            if self.0 == Failure::InvalidSpec {
                Err(failure(&self.0))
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
        ) -> Result<sc_invoke::Output, InvokeError> {
            Err(failure(&self.0))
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
    async fn remote_add_filters_requested_names_before_persisting() {
        let (cron, allow) = open_with_config(json!({
            "environment": {"allow_process": ["VISIBLE", "UNREQUESTED"]}
        }));
        let mut ops = sc_command::Ops::new();
        crate::ops::register_cron(&mut ops, crate::ops::Binding::Live(cron.clone()), allow);
        let (router, _) = ops.build().expect("cron operations").http.split_for_parts();
        let mut body = serde_json::to_value(schedule_body("requested")).expect("cron request");
        for forbidden in ["DAEMON_SECRET", "visible", "PATH"] {
            body["job"]["spec"]["env_passthrough"] = json!(["VISIBLE", forbidden]);
            let (status, response) =
                post_json(router.clone(), api_types::CRON_ADD, body.clone()).await;
            assert_eq!(status, 400, "{response}");
            assert_eq!(response["error"]["code"], "INPUT.INVALID");
        }
        assert!(cron.list().await.expect("no rejected jobs").is_empty());
        body["job"]["spec"]["env_passthrough"] = json!(["VISIBLE"]);
        let (status, response) = post_json(router.clone(), api_types::CRON_ADD, body).await;
        assert_eq!(status, 200, "{response}");
        let empty = serde_json::to_value(schedule_body("unspecified")).expect("cron request");
        let (status, response) = post_json(router, api_types::CRON_ADD, empty).await;
        assert_eq!(status, 200, "{response}");
        let rows = cron.list().await.expect("accepted jobs");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].env_passthrough, ["VISIBLE"]);
        assert!(rows[1].env_passthrough.is_empty());
    }

    #[tokio::test]
    async fn remote_list_returns_only_sorted_environment_names() {
        let (cron, allow) = open_with_config(default_cron_config());
        let mut ops = sc_command::Ops::new();
        crate::ops::register_cron(&mut ops, crate::ops::Binding::Live(cron), allow);
        let (router, _) = ops.build().expect("cron operations").http.split_for_parts();
        let mut body = serde_json::to_value(schedule_body("private")).expect("cron request");
        body["job"]["spec"]["env"] = json!({"TOKEN": "secret-token", "KEY": "secret-key"});
        let (status, response) = post_json(router.clone(), api_types::CRON_ADD, body).await;
        assert_eq!(status, 200, "{response}");
        let (status, response) = post_json(router, api_types::CRON_LIST, json!({})).await;
        assert_eq!(status, 200, "{response}");
        let rows = response["data"].as_array().expect("cron list");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["env_names"], json!(["KEY", "TOKEN"]));
        assert!(rows[0].get("env").is_none());
        assert!(rows[0]["job"]["spec"].get("env").is_none());
        let wire = response.to_string();
        assert!(!wire.contains("secret-"));
        assert!(!wire.contains("<redacted>"));
    }

    #[tokio::test]
    async fn invalid_cron_expression_is_a_bad_request() {
        let (cron, allow_process) = open_with_config(default_cron_config());
        let mut ops = sc_command::Ops::new();
        crate::ops::register_cron(&mut ops, crate::ops::Binding::Live(cron), allow_process);
        let (router, _) = ops
            .build()
            .expect("cron registrations")
            .http
            .split_for_parts();
        let mut request = schedule_body("invalid-expression");
        request.cron = "invalid".into();
        let (status, envelope) = post_json(
            router,
            api_types::CRON_ADD,
            serde_json::to_value(request).expect("cron request"),
        )
        .await;
        assert_eq!(status, 400);
        assert_eq!(envelope["ok"], false);
        assert_eq!(envelope["error"]["schema"], "sc-error/1");
        assert_eq!(envelope["error"]["code"], "CRON.INVALID_CRON");
        assert_eq!(envelope["error"]["class"], "ARGUMENT");
        assert_eq!(
            envelope["error"]["message"],
            "invalid cron expression `invalid`"
        );
        assert_eq!(
            envelope["error"]["hints"],
            json!(["Correct the cron expression."])
        );
    }

    #[tokio::test]
    async fn http_errors_distinguish_invalid_jobs_from_failed_runs() {
        let check = async {
            use sc_invoke::Invokers;
            let mut failures = Vec::new();
            for kind in [
                Failure::InvalidSpec,
                Failure::UnknownKind,
                Failure::Exited { code: Some(7) },
                Failure::Exited { code: None },
                Failure::TimedOut,
                Failure::Cancelled,
                Failure::Panicked,
                Failure::SpawnFailed,
                Failure::BadOutput { item: 3 },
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
                let logger: SharedCanonicalLog = Arc::new(EventLog::new());
                let cron = sc_cron::Cron::new(
                    database,
                    Arc::new(invokers),
                    Arc::new(super::App(logger)),
                );
                let mut ops = sc_command::Ops::new();
                crate::ops::register_cron(&mut ops, crate::ops::Binding::Live(cron), Vec::new());
                let (router, _) = ops
                    .build()
                    .expect("cron registrations")
                    .http
                    .split_for_parts();
                let validation = matches!(kind, Failure::InvalidSpec | Failure::UnknownKind);
                let job_kind = if kind == Failure::UnknownKind {
                    "missing"
                } else {
                    "controlled"
                };
                let body = json!({
                    "name": "controlled",
                    "cron": "0 * * * * *",
                    "job": {
                        "kind": job_kind,
                        "spec": {},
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
                let (expected_class, expected_code, expected_hint) = match &kind {
                    Failure::InvalidSpec => (
                        "INVALID_INPUT",
                        "INVOKE.INVALID_SPEC",
                        "Correct the job spec.",
                    ),
                    Failure::UnknownKind => (
                        "INVALID_INPUT",
                        "INVOKE.UNKNOWN_KIND",
                        "Register an invoker for the kind or use a registered kind.",
                    ),
                    Failure::Exited { code: Some(_) } => (
                        "INTERNAL",
                        "INVOKE.EXITED",
                        "Read the message for the child's error output.",
                    ),
                    Failure::Exited { code: None } => (
                        "UNAVAILABLE",
                        "INVOKE.KILLED",
                        "Run the job again if it is still needed.",
                    ),
                    Failure::TimedOut => (
                        "UNAVAILABLE",
                        "INVOKE.TIMED_OUT",
                        "Raise the timeout or shorten the job.",
                    ),
                    Failure::Cancelled => (
                        "UNAVAILABLE",
                        "INVOKE.CANCELLED",
                        "Run the job again if it is still needed.",
                    ),
                    Failure::Panicked => (
                        "INTERNAL",
                        "INVOKE.PANICKED",
                        "Report the failure with its message.",
                    ),
                    Failure::SpawnFailed => (
                        "UNAVAILABLE",
                        "INVOKE.SPAWN_FAILED",
                        "Check the program path and permissions.",
                    ),
                    Failure::BadOutput { .. } => (
                        "INTERNAL",
                        "INVOKE.BAD_OUTPUT",
                        "Write one JSON object per standard output line, within MAX_OUTPUT_BYTES.",
                    ),
                };
                let expected_status = match expected_class {
                    "INVALID_INPUT" => 400,
                    "UNAVAILABLE" => 503,
                    _ => 500,
                };
                let expected_details = match &kind {
                    Failure::Exited { code: Some(code) } => json!({"code": code}),
                    Failure::BadOutput { item } => json!({"item": item}),
                    _ => json!({}),
                };
                let expected_message = match &kind {
                    Failure::InvalidSpec => "invalid job spec: original failure detail",
                    Failure::UnknownKind => "no invoker is registered for kind `missing`",
                    Failure::Panicked => "script panicked: original failure detail",
                    Failure::SpawnFailed => {
                        "the process could not be started: original failure detail"
                    }
                    Failure::BadOutput { item: 3 } => {
                        "output line 3 is not usable: original failure detail"
                    }
                    Failure::BadOutput { .. } => unreachable!("fixture uses item 3"),
                    _ => "original failure detail",
                };
                if status != expected_status
                    || envelope["ok"] != false
                    || envelope["error"]["class"] != expected_class
                    || envelope["error"]["code"] != expected_code
                    || envelope["error"]["message"] != expected_message
                    || envelope["error"]["schema"] != "sc-error/1"
                    || envelope["error"]["severity"] != "error"
                    || envelope["error"]["details"] != expected_details
                    || envelope["error"]["hints"] != json!([expected_hint])
                {
                    failures.push(format!("{kind:?}: expected {expected_class}/{expected_code}/{expected_message}, got {envelope}"));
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

    #[test]
    fn application_notifies_the_canonical_log_when_a_schedule_fails() {
        let log = Arc::new(EventLog::new());
        let logger: SharedCanonicalLog = Arc::clone(&log) as SharedCanonicalLog;
        notify_failure(&logger, "nightly", &codes::invalid_spec("controlled failure"));
        let events = log.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].level, sc_observability_types::Level::Error);
        assert_eq!(events[0].message.as_deref(), Some("cron schedule `nightly` failed: invalid job spec: controlled failure"));
    }

    struct NullSqliteLog;

    impl SqliteObservability for NullSqliteLog {
        fn emit(&self, _event: SqliteObservabilityEvent) -> Result<(), StorageError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn registered_cron_doctor_checks_stored_schedules() {
        use axum::{body::{Body, to_bytes}, http::Request};
        use tower::ServiceExt;
        let (cron, allow) = open_with_config(serde_json::json!({}));
        let doctors = sc_command::Doctors::default();
        let built = crate::ops::registrations(
            crate::ops::Binding::Describe,
            #[cfg(feature = "scripts")]
            crate::ops::Binding::Describe,
            Some((crate::ops::Binding::Live(cron), allow)),
            &doctors,
        ).expect("operation registration").build().expect("built operations");
        let (router, _) = built.http.split_for_parts();
        let response = router.with_state(()).oneshot(
            Request::post("/ops/system.doctor").header("content-type", "application/json")
                .body(Body::from("{}" )).expect("request")
        ).await.expect("response");
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.expect("body");
        let value: serde_json::Value = serde_json::from_slice(&body).expect("JSON response");
        assert_eq!(value["ok"], true);
        assert_eq!(value["data"][0]["message"], "Cron checked 0 saved schedules.");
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

    fn open_with_config(config: Value) -> (super::Scheduler, Vec<String>) {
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
    fn config_exposes_the_default_passthrough_names() {
        let (_, names) = open_with_config(default_cron_config());
        assert_eq!(names, vec!["PATH".to_owned(), "HOME".to_owned()]);
    }

    async fn add(
        cron: sc_cron::Cron<SharedDb>,
        request: CronAdd,
    ) -> Result<api_types::CronScheduleId, sc_error::Error> {
        add_with_allowlist(cron, &[], request).await
    }

    #[tokio::test]
    async fn app_env_passes_only_allowlisted_variables() {
        let (cron, allow_process) = open_with_config(default_cron_config());
        let request: CronAdd = serde_json::from_value(json!({
            "name": "path-visible",
            "cron": "0 * * * * *",
            "job": {
                "kind": "process",
                "spec": {
                    "argv": [python_command(), "-c", "import os,sys; sys.exit(0 if os.environ.get('PATH') else 2)"],
                    "env_passthrough": ["PATH"]
                },
                "timeout": {"secs": 10, "nanos": 0}
            },
            "input": null
        }))
        .expect("typed process job");
        let added = add_with_allowlist(cron.clone(), &allow_process, request)
            .await
            .expect("schedule with no source is accepted");
        let scheduled = cron
            .list()
            .await
            .expect("schedule listing")
            .into_iter()
            .find(|schedule| schedule.id.get() == added.id)
            .expect("schedule exists");
        assert_eq!(scheduled.env_source, None);
        assert_eq!(scheduled.env_passthrough, vec!["PATH"]);
        let result = trigger(cron, CronId { id: added.id })
            .await
            .expect("process sees allowlisted PATH");
        assert!(result.0.is_empty(), "{result:?}");
    }

    #[tokio::test]
    async fn cron_environment_source_reads_project_files() {
        // Both init and the scheduler's Git checks must ignore ambient Git settings.
        let thread = std::thread::current();
        let name = thread.name().unwrap();
        if std::env::var("CRON_SOURCE_FIXTURE").as_deref() != Ok(name) {
            let home = tempfile::tempdir().unwrap();
            let mut env = hexide_testing::declared_env(&["PATH", "SYSTEMROOT", "TEMP", "TMP"]);
            env.insert("HOME".into(), home.path().to_str().unwrap().into());
            env.insert("GIT_CONFIG_NOSYSTEM".into(), "1".into());
            env.insert("CRON_SOURCE_FIXTURE".into(), name.into());
            let exe = std::env::current_exe().unwrap();
            let mut child = hexide_testing::child(exe.to_str().unwrap(), &env);
            child.args(["--exact", name, "--nocapture"]);
            let output = hexide_testing::output_guarded(child, &name);
            assert!(output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"), "{output:?}");
            return;
        }
        let root = crate::env_sources::project();
        let git = hexide_testing::declared_env(&["PATH", "SYSTEMROOT", "HOME", "GIT_CONFIG_NOSYSTEM"]);
        let mut init = hexide_testing::child("git", &git);
        init.args(["init", "--quiet"]).current_dir(root.path());
        let output = hexide_testing::output_guarded(init, &"git init");
        assert!(output.status.success(), "{output:?}");
        for (source, config, shared) in [("dotenv", None, "dotenv"), ("config", Some("config"), "local")] {
            let (cron, _) = open_with_config(default_cron_config());
            let output = run_job(&cron, "process", json!({
                "cwd": root.path(),
                "argv": [python_command(), "-I", "-c",
                    "import json,os; print(json.dumps({k: os.environ.get(k) for k in ('from_dotenv','from_config','shared','unrelated')}))"],
                "env_source": source
            })).await;
            assert_eq!(output, json!([{
                "from_dotenv": "dotenv", "from_config": config, "shared": shared, "unrelated": null
            }]));
        }
    }

    fn python_command() -> &'static str {
        if cfg!(windows) { "python" } else { "python3" }
    }

    #[tokio::test]
    async fn configured_default_caps_ten_rows_and_zero_means_unlimited() {
        let (capped, _) = open_with_config(default_cron_config());
        for index in 0..10 {
            add(capped.clone(), schedule_body(&format!("schedule-{index}")))
                .await
                .expect("schedule is below the default limit");
        }
        let error = add(capped.clone(), schedule_body("schedule-10"))
            .await
            .expect_err("the default limit rejects the eleventh row");
        assert_eq!(error.code().wire(), "CRON.LIMIT_REACHED");

        let (unlimited, _) = open_with_config(json!({"max_schedule_rows": 0}));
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
        let (cron, _) =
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
        assert_eq!(failed.code().wire(), "INVOKE.SPAWN_FAILED");
        assert!(
            failed.message().contains("could not be started"),
            "{}",
            failed.message()
        );
        let mut unknown = schedule_body("unknown-kind");
        unknown.job.kind = "missing".into();
        let error = add(cron.clone(), unknown)
            .await
            .expect_err("an unregistered kind is refused");
        assert_eq!(error.code().wire(), "INVOKE.UNKNOWN_KIND");
        let monty = run_job(
            &cron,
            "monty",
            json!({"source": "[{'line': 'monty-one'}, {'line': 'monty-two'}]"}),
        )
        .await;

        let events = logger.events();
        // REQ-RUN-0722 / wave 4.1 adds the failure callback before the run log.
        assert_eq!(events.len(), 3);
        let [failure, failed_run, monty_run] = events.as_slice() else { unreachable!() };
        assert_eq!(failure.target.as_str(), "cron");
        assert_eq!(failure.action.as_str(), "schedule_failure");
        assert_eq!(failure.level, sc_observability_types::Level::Error);
        assert_eq!(failure.diagnostic.as_ref().expect("failure diagnostic").code.as_str(), "CRON.SCHEDULE_FAILED");
        assert!(failure.message.as_deref().expect("failure message").contains("cron schedule `process` failed"));
        for event in [failed_run, monty_run] {
            assert_eq!(event.target.as_str(), "cron.run");
            assert_eq!(event.action.as_str(), "invoke");
        }
        assert_eq!(failed_run.fields["outcome_kind"], "INVOKE.SPAWN_FAILED");
        assert_eq!(failed_run.fields["output"], json!([]));
        assert_eq!(monty_run.fields["output"], monty);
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
        for (error, expected_kind) in [
            (codes::invalid_spec("failure"), "invalid_spec"),
            (codes::unknown_kind("failure"), "unknown_kind"),
            (codes::duplicate_kind("failure"), "duplicate_kind"),
            (codes::spawn_failed("failure"), "spawn_failed"),
            (codes::exited(7, "failure"), "exited"),
            (codes::killed("failure"), "exited"),
            (codes::bad_output(3, "failure"), "bad_output"),
            (codes::panicked("failure"), "panicked"),
            (codes::timed_out("failure"), "timed_out"),
            (codes::cancelled("failure"), "cancelled"),
        ] {
            let mut value: ScheduleView = serde_json::from_value(json!({
                "id": 1, "name": "wire", "cron": "0 * * * * *",
                "job": {"kind": "process", "spec": {}, "timeout": {"secs": 1, "nanos": 7}},
                "input": null, "enabled": true, "next_due_at": "2026-01-01T00:00:00Z",
                "last_run_at": "2025-12-31T23:59:59Z", "last_error": null,
                "env_source": "project", "env_passthrough": ["PATH"],
                "env_names": ["TOKEN"]
            }))
            .expect("schedule wire");
            let expected_message = error.message().into_owned();
            value.last_error =
                Some(serde_json::from_str(&error.to_json()).expect("error document"));
            let live = serde_json::to_value(&value).expect("live wire");
            let mut expected = live.clone();
            expected["last_error"] = json!({"kind": expected_kind, "message": expected_message});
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
