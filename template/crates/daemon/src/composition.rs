//! Application-owned assembly shared by production main and composition tests.
use std::path::Path;
use std::{future::Future, io::Write};

use sc_runtime::{DaemonBuilder, NeedRoutes, Ready};
use tokio_util::sync::CancellationToken;
use utoipa_axum::router::OpenApiRouter;

sc_error::error_codes! {
    classes {
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
    }
    pub enum StartupError;

    FAILED wire "DAEMON.STARTUP_FAILED"
        => UNAVAILABLE, Error, "daemon startup failed", "inspect the reported startup cause";
}

fn startup_error(code: &str, cause: impl std::fmt::Display, recovery: &str) -> sc_error::Error {
    let cause = cause.to_string();
    let base: sc_error::Error = StartupError::Failed {}.into();
    base.with_message(cause.clone())
        .with_hint(recovery)
        .with_field("original_code", code)
        .with_field("cause", cause)
}

fn with_secondary(error: sc_error::Error, secondary: &sc_error::Error) -> sc_error::Error {
    let previous = error
        .fields()
        .details
        .iter()
        .find_map(|(key, value)| (*key == "secondary").then(|| value.to_json()));
    let secondary = match previous {
        Some(previous) => format!("{previous}; {}", secondary.to_json()),
        None => secondary.to_json(),
    };
    error.with_field("secondary", secondary)
}

fn runtime_error(error: &sc_error::Error) -> sc_error::Error {
    error.clone()
}

fn transport_error(error: &sc_error::Error) -> sc_error::Error {
    error.clone()
}

/// Runs the application until its runtime shuts down.
///
/// # Errors
/// Returns the structured runtime failure.
pub async fn run(
    config: &crate::AppConfig,
    transport_name: &sc_transport::AppName,
    observability: &crate::observability::Observability,
    config_dir: &Path,
    shutdown: CancellationToken,
    on_bound: impl FnOnce(sc_transport::Endpoint) + Send + 'static,
) -> Result<(), sc_error::Error> {
    let _ = config_dir;
    run_inner(
        config,
        transport_name,
        observability,
        shutdown,
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        config_dir,
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        crate::ai::ProfileOverrides::default(),
        on_bound,
    )
    .await
}

async fn run_inner(
    config: &crate::AppConfig,
    transport_name: &sc_transport::AppName,
    observability: &crate::observability::Observability,
    shutdown: CancellationToken,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %} config_dir: &Path,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %} ai_overrides: crate::ai::ProfileOverrides,
    on_bound: impl FnOnce(sc_transport::Endpoint) + Send + 'static,
) -> Result<(), sc_error::Error> {
    let targets =
        crate::store_targets(config, transport_name).map_err(|error| transport_error(&error))?;
    #[cfg(feature = "scripts")]
    let (script_config, script_logger, script_database, (scripts_tx, scripts_rx)) = (
        config.scripts.clone(),
        observability.logger(),
        targets.script_database(),
        tokio::sync::oneshot::channel(),
    );
    #[cfg(feature = "cron")]
    let cron_config = config.cron.clone();
    #[cfg(feature = "cron")]
    let cron_logger = observability.logger();
    #[cfg(feature = "cron")]
    let cron_cancel = shutdown.child_token();
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    let ai_config = config.ai.clone();
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    let config_dir = config_dir.to_path_buf();
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    let ai_drain = shutdown.child_token();
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    let allowed_hosts = config.daemon.allowed_hosts.clone();
    #[cfg(feature = "cron")]
    let (worker_tx, worker_rx) = tokio::sync::oneshot::channel::<(
        CancellationToken,
        tokio::task::JoinHandle<Option<String>>,
    )>();
    #[cfg(feature = "cron")]
    let mut cron_failure = None;
    let builder = wire(
        sc_runtime::Daemon::builder(transport_name, &config.daemon)
            .logger(observability.logger())
            .shutdown_on(shutdown)
            .stores(move || async move {
                let stores = crate::open_stores(targets).await?;
                #[cfg(feature = "cron")]
                let (cron, cron_allow_process) =
                    crate::cron::open(&cron_config, stores.sqlite_database(), cron_logger)?;
                #[cfg(feature = "scripts")]
                let scripts =
                    crate::scripts::app(&stores, script_config, script_logger, script_database)
                        .and_then(crate::scripts::build)
                        .map(std::sync::Arc::new)?;
                {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                let (ai, doctors) = crate::ai::compose(&stores, &ai_config, ai_overrides, &config_dir).await?;
                #[cfg(feature = "scripts")]
                let _ = scripts_tx.send(scripts.clone());
                let state = RuntimeStores::new(
                    stores,
                    #[cfg(feature = "scripts")]
                    scripts,
                    #[cfg(feature = "cron")]
                    Some((cron.clone(), cron_allow_process)),
                    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                    ai,
                    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                    doctors,
                    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                    ai_drain.clone(),
                )?;
                {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                let state = state.with_allowed_hosts(allowed_hosts);
                #[cfg(feature = "cron")]
                {
                    let cancel = cron_cancel;
                    let worker_cancel = cancel.clone();
                    let worker = tokio::spawn(async move { cron.run(worker_cancel).await });
                    let join = tokio::spawn(join_cron_after_cancel(cancel.clone(), worker));
                    let _ = worker_tx.send((cancel, join));
                }
                Ok(state)
            }),
    );
    #[cfg(feature = "cron")]
    {
        let result = builder
            .run_with_cleanup_and_bound(on_bound, || async {
                #[cfg(feature = "scripts")]
                if let Ok(scripts) = scripts_rx.await {
                    scripts.shutdown().await;
                }
                if let Ok((cancel, worker)) = worker_rx.await {
                    cancel.cancel();
                    cron_failure = match worker.await {
                        Ok(failure) => failure,
                        Err(error) => Some(format!("cron join task failed: {error}")),
                    };
                }
            })
            .await;
        finish_cron(result.map_err(|error| runtime_error(&error)), cron_failure)
    }
    #[cfg(not(feature = "cron"))]
    {
        builder
            .run_with_cleanup_and_bound(on_bound, || async {
                #[cfg(feature = "scripts")]
                if let Ok(scripts) = scripts_rx.await {
                    scripts.shutdown().await;
                }
            })
            .await
            .map_err(|error| runtime_error(&error))
    }
}

#[cfg(feature = "cron")]
async fn join_cron_after_cancel(
    cancel: CancellationToken,
    worker: tokio::task::JoinHandle<Result<(), sc_error::Error>>,
) -> Option<String> {
    cancel.cancelled().await;
    // Match sc-runtime: 30 seconds of drain plus its 1-second backstop.
    const WORKER_JOIN_BOUND: std::time::Duration = std::time::Duration::from_secs(31);
    let mut worker = tokio_util::task::AbortOnDropHandle::new(worker);
    match tokio::time::timeout(WORKER_JOIN_BOUND, &mut worker).await {
        Ok(Ok(Ok(()))) => None,
        Ok(Ok(Err(error))) => Some(error.to_string()),
        Ok(Err(error)) => Some(format!("cron worker failed: {error}")),
        Err(_) => {
            worker.abort();
            let _ = worker.await;
            Some(format!(
                "cron worker did not stop within {WORKER_JOIN_BOUND:?}"
            ))
        }
    }
}

#[cfg(feature = "cron")]
fn finish_cron(
    primary: Result<(), sc_error::Error>,
    worker: Option<String>,
) -> Result<(), sc_error::Error> {
    let Some(cause) = worker else { return primary };
    let worker = startup_error(
        "CRON.WORKER_FAILED",
        cause,
        "inspect the cron worker failure and restart the daemon",
    );
    Err(match primary {
        Ok(()) => worker,
        Err(primary) => with_secondary(primary, &worker),
    })
}

/// Loads the project configuration and resolves the optional web UI directory.
///
/// # Errors
/// Returns an agent-formatted startup error.
pub async fn start(
    endpoint_flag: Option<String>,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %} ai_overrides: crate::ai::ProfileOverrides,
    shutdown: CancellationToken,
    on_bound: impl FnOnce(sc_transport::Endpoint) + Send + 'static,
) -> Result<(), sc_error::Error> {
    let config_dir = Path::new("config");
    let mut config = load_config(config_dir, std::env::vars_os().collect())?;
    config.daemon.endpoint_flag = endpoint_flag;
    resolve_ui_dir(&mut config, config_dir)?;
    let transport_name =
        sc_transport::AppName::new(crate::APP_NAME).map_err(|error| transport_error(&error))?;
    let log_root = config.logging.log_root.clone().map_or_else(
        || crate::instance_root(&config, &transport_name).map_err(|error| transport_error(&error)),
        Ok,
    )?;
    let observability =
        crate::observability::Observability::init(crate::APP_NAME, &config.logging, log_root)
            .map_err(|error| {
                startup_error(
                    "DAEMON.OBSERVABILITY",
                    error,
                    "fix logging configuration or sink paths and retry",
                )
            })?;
    let result = run_inner(
        &config,
        &transport_name,
        &observability,
        shutdown,
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        config_dir,
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        ai_overrides,
        on_bound,
    )
    .await;
    finish_startup(result, observability.shutdown())
}

fn finish_startup(
    result: Result<(), sc_error::Error>,
    shutdown: Result<(), crate::observability::ObservabilityShutdown>,
) -> Result<(), sc_error::Error> {
    let shutdown = shutdown.map_err(|error| {
        startup_error(
            "DAEMON.OBSERVABILITY_SHUTDOWN",
            error,
            "inspect sink health and retry shutdown",
        )
    });
    match (result, shutdown) {
        (Err(primary), Err(secondary)) => Err(with_secondary(primary, &secondary)),
        (Err(primary), Ok(())) => Err(primary),
        (Ok(()), shutdown) => shutdown,
    }
}

/// Resolves the startup endpoint without creating the instance directory.
///
/// # Errors
/// Returns the same agent-formatted startup errors as the daemon process.
pub fn endpoint(endpoint_flag: Option<String>) -> Result<sc_transport::Endpoint, sc_error::Error> {
    endpoint_in(
        Path::new("config"),
        std::env::vars_os().collect(),
        endpoint_flag,
    )
}

pub(crate) fn load_config(
    config_dir: &Path,
    environment: Vec<(std::ffi::OsString, std::ffi::OsString)>,
) -> Result<crate::AppConfig, sc_error::Error> {
    let app = sc_config::AppName::new(crate::APP_NAME)
        .map_err(|error| startup_error(error.code().wire(), &error, error.code().hint()))?;
    let config: crate::AppConfig = sc_config::Layers::new()
        .push(sc_config::FileSource::new(config_dir.join("default.json")))
        .push(sc_config::FileSource::new(config_dir.join("local.json")).optional())
        .push(sc_config::EnvSource::new(app.env_prefix(), environment))
        .load()
        .map_err(|error| startup_error(error.code().wire(), &error, error.code().hint()))?;
    #[cfg(feature = "scripts")]
    let config = {
        let mut config = config;
        resolve_script_directory(&mut config, config_dir)?;
        config
    };
    Ok(config)
}

#[cfg(feature = "scripts")]
fn resolve_script_directory(
    config: &mut crate::AppConfig,
    config_dir: &Path,
) -> Result<(), sc_error::Error> {
    let configured = config.scripts["directory"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            startup_error(
                "SCRIPT.CONFIG",
                "scripts.directory is required",
                "set scripts.directory in config/default.json",
            )
        })?;
    let path = std::path::PathBuf::from(configured);
    if path.is_absolute() {
        return Ok(());
    }
    let project = config_dir.parent().map_or(config_dir, |parent| parent);
    let project = if project.is_absolute() {
        project.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| {
                startup_error(
                    "SCRIPT.CONFIG",
                    error,
                    "resolve config/default.json from a valid project directory",
                )
            })?
            .join(project)
    };
    let path = project.join(path);
    let text = path.to_str().ok_or_else(|| {
        startup_error(
            "SCRIPT.CONFIG",
            "script directory is not UTF-8",
            "use a UTF-8 scripts.directory in config/default.json",
        )
    })?;
    config.scripts["directory"] = serde_json::Value::String(text.to_owned());
    Ok(())
}

fn endpoint_in(
    config_dir: &Path,
    environment: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    endpoint_flag: Option<String>,
) -> Result<sc_transport::Endpoint, sc_error::Error> {
    let config = load_config(config_dir, environment)?;
    let app =
        sc_transport::AppName::new(crate::APP_NAME).map_err(|error| transport_error(&error))?;
    sc_transport::resolve_endpoint_from_env(
        &app,
        endpoint_flag.as_deref().map(std::ffi::OsStr::new),
        &config.daemon.transport,
    )
    .map_err(|error| transport_error(&error))
}

fn resolve_ui_dir(config: &mut crate::AppConfig, config_dir: &Path) -> Result<(), sc_error::Error> {
    let Some(path) = config.daemon.ui_dir.as_mut() else {
        return Ok(());
    };
    let env_key = format!(
        "{}UI_DIR",
        sc_config::AppName::new(crate::APP_NAME)
            .expect("generated app name is valid")
            .env_prefix()
    );
    resolve_ui_path(
        path,
        config_dir,
        std::env::var_os(env_key).is_some(),
        std::env::current_dir,
    )
}

fn resolve_ui_path(
    path: &mut std::path::PathBuf,
    config_file_parent: &Path,
    from_env: bool,
    current_dir: impl FnOnce() -> std::io::Result<std::path::PathBuf>,
) -> Result<(), sc_error::Error> {
    if path.is_absolute() {
        return Ok(());
    }
    if from_env {
        return Err(startup_error(
            "RUNTIME.UI_DIR_RELATIVE",
            "ui_dir from environment is relative",
            "set an absolute ui_dir path",
        ));
    }
    let root = current_dir().map_err(|error| {
        startup_error(
            "RUNTIME.CURRENT_DIR_FAILED",
            error,
            "run from the project directory that contains config/default.json",
        )
    })?;
    *path = root.join(config_file_parent).join(&*path);
    Ok(())
}

/// Adds the application's HTTP routes and optional MCP service to the runtime.
pub fn wire<F, Fut>(
    builder: DaemonBuilder<NeedRoutes, RuntimeStores, F>,
) -> DaemonBuilder<Ready, RuntimeStores, F, fn(RuntimeStores) -> OpenApiRouter>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<RuntimeStores, sc_error::Error>> + Send + 'static,
{
    let routes = RuntimeStores::routes as fn(RuntimeStores) -> OpenApiRouter;
    #[cfg(feature = "mcp")]
    {
        use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
        let sessions = std::sync::Arc::new(LocalSessionManager::default());
        builder
            .routes(routes)
            .mcp_sessions(sessions.clone())
            .mcp(move |state| crate::mcp::runtime_service(state, sessions))
    }
    #[cfg(not(feature = "mcp"))]
    {
        builder.routes(routes)
    }
}

/// The stores and registered presentations shared by the running application.
#[derive(Clone)]
pub struct RuntimeStores {
    stores: service::Stores,
    http: OpenApiRouter,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    ai: crate::ai::Service,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    ai_drain: CancellationToken,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    allowed_hosts: Vec<String>,
    #[cfg(feature = "mcp")]
    pub(crate) tools: rmcp::handler::server::router::tool::ToolRouter<crate::Server>,
}

impl RuntimeStores {
    /// Registers live operations against opened stores and explicitly supplied script runners.
    ///
    /// # Errors
    /// Returns the startup error if the operation names collide.
    pub fn new(
        stores: service::Stores,
        #[cfg(feature = "scripts")] scripts: std::sync::Arc<service::scripts::Scripts>,
        #[cfg(feature = "cron")] cron: Option<(crate::cron::Scheduler, Vec<String>)>,
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %} ai: crate::ai::Service,
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %} doctors: sc_command::Doctors,
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %} ai_drain: CancellationToken,
    ) -> Result<Self, sc_error::Error> {
        let built = crate::ops::build_with_scripts(
            stores.clone(),
            #[cfg(feature = "scripts")]
            scripts,
            #[cfg(feature = "cron")]
            cron,
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            ai.clone(),
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            doctors,
        )?;
        Ok(Self {
            stores,
            http: built.http,
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            ai,
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            ai_drain,
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            allowed_hosts: Vec::new(),
            #[cfg(feature = "mcp")]
            tools: built.tools,
        })
    }

    {% if ai %}
    #[cfg(feature = "ai")]
    /// Adds the allowed TCP hosts used to validate AI request origins.
    pub fn with_allowed_hosts(mut self, allowed_hosts: Vec<String>) -> Self {
        self.allowed_hosts = allowed_hosts;
        self
    }
    {% endif %}

    fn routes(self) -> OpenApiRouter {
        crate::routes::router(
            self.stores,
            self.http,
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            self.ai,
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            self.ai_drain,
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            self.allowed_hosts,
        )
    }
}

fn readiness_line(endpoint: &sc_transport::Endpoint) -> String {
    match endpoint {
        sc_transport::Endpoint::Tcp(addr) => format!("listening on http://{addr}"),
        other => format!("listening on {other}"),
    }
}

/// Prints readiness after the runtime has bound its listener.
pub fn report_bound(endpoint: sc_transport::Endpoint) {
    let _ = writeln!(std::io::stdout(), "{}", readiness_line(&endpoint));
    let _ = std::io::stdout().flush();
}

#[cfg(test)]
mod readiness_tests {
    use super::readiness_line;
    use sc_transport::Endpoint;

    #[test]
    fn reports_bound_tcp_address_and_unix_socket() {
        let address = "127.0.0.1:1234".parse().unwrap();
        assert_eq!(
            readiness_line(&Endpoint::Tcp(address)),
            "listening on http://127.0.0.1:1234"
        );
        assert_eq!(
            readiness_line(&Endpoint::Uds("daemon.sock".into())),
            "listening on uds:daemon.sock"
        );
    }
}

#[cfg(test)]
mod startup_tests {
    use super::resolve_ui_path;

    #[test]
    fn structured_runtime_and_transport_errors_keep_exact_library_recovery() {
        let error = sc_runtime::codes::stores_failed()
            .with_source(sc_error::standard::err_internal("permission denied"))
            .with_message("opening application stores failed")
            .with_hint("repair the database path");
        let projected = super::runtime_error(&error);
        assert_eq!(projected.code().wire(), "RUNTIME.STORES_FAILED");
        assert!(projected.to_json().contains("permission denied"));
        assert!(
            projected
                .fields()
                .hints
                .contains(&"repair the database path".to_owned())
        );
        let error = sc_runtime::codes::stores_failed()
            .with_message("opening stores failed")
            .with_hint("repair stores");
        assert_eq!(
            super::runtime_error(&error).code().wire(),
            "RUNTIME.STORES_FAILED"
        );
        let error = "invalid-endpoint"
            .parse::<sc_transport::Endpoint>()
            .expect_err("endpoint rejected");
        let projected = super::transport_error(&error);
        assert_eq!(projected.code().wire(), "TRANSPORT.INVALID_ENDPOINT");
        assert!(projected.to_json().contains("invalid-endpoint"));
    }

    #[test]
    fn empty_transport_subjects_keep_the_separator_in_agent_text() {
        let name_error = sc_transport::AppName::new("").unwrap_err();
        assert_eq!(
            super::transport_error(&name_error).code().wire(),
            "APP.INVALID_NAME"
        );
        let endpoint_error = "".parse::<sc_transport::Endpoint>().unwrap_err();
        assert_eq!(
            super::transport_error(&endpoint_error).code().wire(),
            "TRANSPORT.INVALID_ENDPOINT"
        );
    }

    #[test]
    fn startup_error_preserves_cron_and_observability_failures() {
        let worker = super::startup_error("CRON.WORKER_FAILED", "worker failure", "inspect cron");
        let primary = super::with_secondary(
            super::startup_error("RUNTIME.LOCK_HELD", "lock held", "retry"),
            &worker,
        );
        let shutdown = crate::observability::ObservabilityShutdown("sink failure".into());
        let error = super::finish_startup(Err(primary), Err(shutdown)).expect_err("startup failed");
        assert_eq!(error.code().wire(), "DAEMON.STARTUP_FAILED");
        let details = error.fields().details;
        assert!(
            details.iter().any(|(name, value)| *name == "original_code"
                && value.to_json() == "\"RUNTIME.LOCK_HELD\"")
        );
        let secondary = details
            .iter()
            .find(|(name, _)| *name == "secondary")
            .map(|(_, value)| value.to_json())
            .expect("secondary failures retained");
        assert!(secondary.contains("CRON.WORKER_FAILED"), "{secondary}");
        assert!(secondary.contains("worker failure"), "{secondary}");
        assert!(
            secondary.contains("DAEMON.OBSERVABILITY_SHUTDOWN"),
            "{secondary}"
        );
        assert!(secondary.contains("sink failure"), "{secondary}");
        let details = error.fields().details;
        let secondary = details
            .iter()
            .find(|(name, _)| *name == "secondary")
            .map(|(_, value)| value.to_json())
            .expect("desktop sees secondary failures");
        assert!(secondary.contains("CRON.WORKER_FAILED"));
        assert!(secondary.contains("DAEMON.OBSERVABILITY_SHUTDOWN"));
    }

    #[test]
    fn observability_shutdown_failure_remains_visible_with_or_without_primary() {
        let shutdown = || crate::observability::ObservabilityShutdown("sink failure".into());
        let primary = super::startup_error("RUNTIME.LOCK_HELD", "lock held", "retry");
        let combined = super::finish_startup(Err(primary), Err(shutdown())).unwrap_err();
        assert_eq!(combined.code().wire(), "DAEMON.STARTUP_FAILED");
        assert!(combined.to_json().contains("DAEMON.OBSERVABILITY_SHUTDOWN"));
        let primary_only = super::startup_error("RUNTIME.BIND_FAILED", "occupied", "retry");
        assert_eq!(
            super::finish_startup(Err(primary_only.clone()), Ok(()))
                .unwrap_err()
                .to_json(),
            primary_only.to_json()
        );
        let only = super::finish_startup(Ok(()), Err(shutdown())).unwrap_err();
        assert_eq!(only.code().wire(), "DAEMON.STARTUP_FAILED");
        assert!(only.to_json().contains("sink failure"));
        assert!(
            only.to_json()
                .contains("inspect sink health and retry shutdown")
        );
        assert!(super::finish_startup(Ok(()), Ok(())).is_ok());
    }

    #[cfg(feature = "cron")]
    #[tokio::test]
    async fn shutdown_after_bound_cancels_and_joins_cron_before_run_returns() {
        struct SqliteLog;
        impl sc_runtime_db_sqlite::SqliteObservability for SqliteLog {
            fn emit(
                &self,
                _: sc_runtime_db_sqlite::SqliteObservabilityEvent,
            ) -> Result<(), sc_error::Error> {
                Ok(())
            }
        }

        let database = sc_runtime_db_sqlite::SharedDb::open_in_memory_with_observability(
            std::sync::Arc::new(SqliteLog),
        )
        .expect("application database");
        let (cron, _) = crate::cron::open(
            &serde_json::Value::Null,
            database,
            std::sync::Arc::new(
                sc_command::observability::NoopCanonicalLog::named_or_default(crate::APP_NAME),
            ),
        )
        .expect("cron scheduler");
        let shutdown = tokio_util::sync::CancellationToken::new();
        let cancel = shutdown.child_token();
        let worker_cancel = cancel.clone();
        let worker = tokio::spawn(async move {
            let result = cron.run(worker_cancel.clone()).await;
            assert!(worker_cancel.is_cancelled(), "cron exits on cancellation");
            result
        });
        let join = tokio::spawn(super::join_cron_after_cancel(cancel.clone(), worker));
        let root = tempfile::tempdir().unwrap();
        let app = sc_transport::AppName::new(crate::APP_NAME).unwrap();
        let mut config = sc_runtime::DaemonConfig::default();
        config.endpoint_flag = Some("tcp:127.0.0.1:0".into());
        config.transport.instance_root = Some(root.path().to_owned());
        let (bound, ready) = tokio::sync::oneshot::channel();
        let run = sc_runtime::Daemon::builder(&app, &config)
            .stores(|| async { Ok(()) })
            .routes(|()| utoipa_axum::router::OpenApiRouter::new())
            .shutdown_on(shutdown.clone())
            .run_with_cleanup_and_bound(
                move |_| bound.send(()).expect("bound receipt"),
                || async {
                    assert!(cancel.is_cancelled(), "cron cancelled before cleanup");
                    assert_eq!(join.await.expect("cron joined before run returns"), None);
                },
            );
        hexide_testing::await_guarded(
            async {
                let cancellation = async {
                    ready.await.expect("real daemon bound");
                    shutdown.cancel();
                };
                let (result, ()) = tokio::join!(run, cancellation);
                result.expect("runtime shutdown and cron cleanup");
            },
            &"bound/cron join",
        )
        .await;
    }

    #[cfg(feature = "cron")]
    #[tokio::test(start_paused = true)]
    async fn cron_join_deadline_runs_during_daemon_drain() {
        use std::future::Future;
        use std::task::Poll;

        let shutdown = tokio_util::sync::CancellationToken::new();
        let cancel = shutdown.child_token();
        let (entered, started) = tokio::sync::oneshot::channel();
        let (lifetime, mut dropped) = tokio::sync::oneshot::channel::<()>();
        let worker = tokio::spawn(async move {
            let _lifetime = lifetime;
            entered.send(()).expect("worker started");
            std::future::pending::<Result<(), sc_error::Error>>().await
        });
        started.await.expect("controlled worker start");
        let join = super::join_cron_after_cancel(cancel, worker);
        tokio::pin!(join);
        shutdown.cancel();
        std::future::poll_fn(|cx| {
            assert!(join.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        tokio::time::advance(std::time::Duration::from_secs(31)).await;
        let failure = join.await.expect("non-cooperative worker is reported");
        assert_eq!(failure, "cron worker did not stop within 31s");
        assert!(matches!(
            dropped.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Closed)
        ));
    }

    #[test]
    fn startup_error_becomes_an_operation_error_without_losing_fields() {
        let error = super::startup_error(
            "RUNTIME.LOCK_HELD",
            "instance locked",
            "stop the other daemon",
        );
        let fields = error.fields();
        assert_eq!(error.code().wire(), "DAEMON.STARTUP_FAILED");
        assert_eq!(fields.message, "instance locked");
        assert!(fields.hints.contains(&"stop the other daemon".to_owned()));
        assert!(fields.details.iter().any(|(name, value)| {
            *name == "original_code" && value.to_json() == "\"RUNTIME.LOCK_HELD\""
        }));
    }

    #[test]
    fn ui_dir_relative_resolves_against_config_file() {
        let mut ui = std::path::PathBuf::from("../ui/dist");
        resolve_ui_path(&mut ui, std::path::Path::new("config"), false, || {
            Ok(std::path::PathBuf::from("/work"))
        })
        .expect("resolve");
        assert_eq!(ui, std::path::Path::new("/work/config/../ui/dist"));
    }

    #[test]
    fn ui_dir_relative_from_env_is_refused() {
        let mut ui = std::path::PathBuf::from("ui/dist");
        let error = resolve_ui_path(
            &mut ui,
            std::path::Path::new("/app/config"),
            true,
            std::env::current_dir,
        )
        .expect_err("relative environment path refused");
        assert_eq!(error.code().wire(), "DAEMON.STARTUP_FAILED");
        assert!(error.to_json().contains("RUNTIME.UI_DIR_RELATIVE"));
        assert_eq!(ui, std::path::Path::new("ui/dist"));
    }

    #[test]
    fn ui_dir_current_directory_failure_has_its_own_code() {
        let mut ui = std::path::PathBuf::from("ui/dist");
        let error = resolve_ui_path(&mut ui, std::path::Path::new("config"), false, || {
            Err(std::io::Error::other("current directory unavailable"))
        })
        .expect_err("current directory unavailable");
        assert_eq!(error.code().wire(), "DAEMON.STARTUP_FAILED");
        assert!(error.to_json().contains("RUNTIME.CURRENT_DIR_FAILED"));
        assert_eq!(ui, std::path::Path::new("ui/dist"));
    }

    #[test]
    fn absolute_ui_dir_does_not_need_current_directory() {
        let root = tempfile::tempdir().expect("temporary directory");
        let mut ui = root.path().join("dist");
        let expected = ui.clone();
        resolve_ui_path(&mut ui, std::path::Path::new("config"), true, || {
            panic!("absolute path must not query current directory")
        })
        .expect("absolute path accepted");
        assert_eq!(ui, expected);
    }

    #[test]
    fn configuration_layers_preserve_defaults_local_file_and_explicit_environment() {
        let root = tempfile::tempdir().expect("config directory");
        let mut config: serde_json::Value =
            serde_json::from_str(include_str!("../../../config/default.json")).expect("config");
        config["endpoint"] = serde_json::json!("tcp:127.0.0.1:41001");
        std::fs::write(root.path().join("default.json"), config.to_string()).expect("defaults");
        assert_eq!(
            super::load_config(root.path(), Vec::new())
                .unwrap()
                .daemon
                .transport
                .endpoint
                .as_deref(),
            Some("tcp:127.0.0.1:41001")
        );
        std::fs::write(
            root.path().join("local.json"),
            r#"{"endpoint":"tcp:127.0.0.1:41002"}"#,
        )
        .expect("local config");
        assert_eq!(
            super::load_config(root.path(), Vec::new())
                .unwrap()
                .daemon
                .transport
                .endpoint
                .as_deref(),
            Some("tcp:127.0.0.1:41002")
        );
        let prefix = sc_config::AppName::new(crate::APP_NAME)
            .unwrap()
            .env_prefix();
        let config = super::load_config(
            root.path(),
            vec![(
                format!("{prefix}ENDPOINT").into(),
                "tcp:127.0.0.1:41003".into(),
            )],
        )
        .unwrap();
        assert_eq!(
            config.daemon.transport.endpoint.as_deref(),
            Some("tcp:127.0.0.1:41003")
        );
    }

    #[cfg(feature = "scripts")]
    #[test]
    fn script_directory_is_resolved_from_the_config_project_root() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("deployed-project");
        let config_dir = project.join("config");
        std::fs::create_dir_all(&config_dir).unwrap();
        let config = include_str!("../../../config/default.json");
        std::fs::write(config_dir.join("default.json"), config).unwrap();
        assert_ne!(std::env::current_dir().unwrap(), project);
        let loaded = super::load_config(&config_dir, Vec::new()).unwrap();
        assert_eq!(
            std::path::Path::new(loaded.scripts["directory"].as_str().unwrap()),
            project.join("scripts")
        );
    }

    #[cfg(all(feature = "scripts", not(feature = "general-db")))]
    #[tokio::test]
    async fn script_startup_uses_config_root_outside_current_directory() {
        let _guard = hexide_testing::HangGuard::new();
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("deployed-project");
        let config_dir = project.join("config");
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::create_dir(project.join("scripts")).unwrap();
        for name in ["monty_example.mty", "python_example.py"] {
            let source = std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../scripts")
                    .join(name),
            )
            .unwrap();
            std::fs::write(
                project.join("scripts").join(name),
                source.replace("; rows=", "; config-root rows="),
            )
            .unwrap();
        }
        let mut values: serde_json::Value =
            serde_json::from_str(include_str!("../../../config/default.json")).unwrap();
        values["instance_root"] = serde_json::json!(root.path().join("instance"));
        values["scripts"]["cache"] = serde_json::json!(13);
        if values.get("ui_dir").is_some() {
            fn copy_assets(source: &std::path::Path, destination: &std::path::Path) {
                std::fs::create_dir_all(destination).unwrap();
                for entry in std::fs::read_dir(source).unwrap() {
                    let entry = entry.unwrap();
                    let target = destination.join(entry.file_name());
                    if entry.file_type().unwrap().is_dir() {
                        copy_assets(&entry.path(), &target);
                    } else {
                        std::fs::copy(entry.path(), target).unwrap();
                    }
                }
            }
            copy_assets(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/dist"),
                &project.join("ui/dist"),
            );
        }
        values["logging"] = serde_json::json!({"enableConsoleSink":false,"enableFileSink":true});
        std::fs::write(config_dir.join("default.json"), values.to_string()).unwrap();
        assert_ne!(std::env::current_dir().unwrap(), project);
        let mut config = super::load_config(&config_dir, Vec::new()).unwrap();
        if let Some(path) = config.daemon.ui_dir.as_mut() {
            // This configuration came from the file, with an explicitly empty environment.
            super::resolve_ui_path(path, &config_dir, false, std::env::current_dir).unwrap();
        }
        config.daemon.endpoint_flag = Some("tcp:127.0.0.1:0".into());
        let app = sc_transport::AppName::new(crate::APP_NAME).unwrap();
        let observability = crate::observability::Observability::init(
            crate::APP_NAME,
            &config.logging,
            root.path().join("logs"),
        )
        .unwrap_or_else(|error| panic!("logger: {error}"));
        let stop = tokio_util::sync::CancellationToken::new();
        let (bound, endpoint) = tokio::sync::oneshot::channel();
        let run = super::run(
            &config,
            &app,
            &observability,
            &config_dir,
            stop.clone(),
            move |address| {
                let _ = bound.send(address);
            },
        );
        let exercise = async {
            let sc_transport::Endpoint::Tcp(address) =
                endpoint.await.map_err(|error| error.to_string())?
            else {
                panic!("TCP endpoint required");
            };
            let response: serde_json::Value = reqwest::Client::new()
                .post(format!("http://{address}/ops/script.monty_example"))
                .json(&serde_json::json!({"name":"Ada"}))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(response["ok"], true, "{response}");
            assert_eq!(response["data"]["count"], 13);
            assert_eq!(response["data"]["greeting"], "hi Ada; config-root rows=0");
            stop.cancel();
            Ok::<(), String>(())
        };
        let (result, exercise) = tokio::join!(run, exercise);
        result.unwrap();
        exercise.unwrap();
        observability.shutdown().unwrap();
    }

    #[test]
    fn endpoint_resolution_does_not_create_instance_directory() {
        let root = tempfile::tempdir().expect("temporary config directory");
        let mut config: serde_json::Value =
            serde_json::from_str(include_str!("../../../config/default.json")).expect("config");
        config["instance_root"] = serde_json::json!(root.path().join("not-created"));
        std::fs::write(root.path().join("default.json"), config.to_string()).expect("config");
        let resolved = super::endpoint_in(root.path(), Vec::new(), Some("tcp:127.0.0.1:0".into()))
            .expect("endpoint resolution");
        assert_eq!(resolved.to_string(), "tcp:127.0.0.1:0");
        assert!(!root.path().join("not-created").exists());
    }

    #[cfg(feature = "cron")]
    #[tokio::test(start_paused = true)]
    async fn unresponsive_cron_worker_is_aborted_and_reported() {
        let cancel = tokio_util::sync::CancellationToken::new();
        let (entered, started) = tokio::sync::oneshot::channel();
        let (lifetime, mut dropped) = tokio::sync::oneshot::channel::<()>();
        let worker = tokio::spawn(async move {
            let _lifetime = lifetime;
            entered.send(()).expect("worker started");
            std::future::pending::<Result<(), sc_error::Error>>().await
        });
        started.await.expect("controlled worker start");
        cancel.cancel();
        let failure = super::join_cron_after_cancel(cancel, worker).await;
        let error = super::finish_cron(Ok(()), failure).expect_err("worker deadline reported");
        assert_eq!(error.code().wire(), "DAEMON.STARTUP_FAILED");
        assert!(
            error
                .to_json()
                .contains("cron worker did not stop within 31s")
        );
        assert!(
            matches!(
                dropped.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Closed)
            ),
            "worker resources are released before cleanup returns"
        );
    }

    #[cfg(feature = "cron")]
    #[test]
    fn cron_failure_appends_to_existing_secondary_failure() {
        let earlier = sc_error::standard::err_internal("earlier failure");
        let primary = super::with_secondary(
            super::startup_error("RUNTIME.BIND_FAILED", "occupied", "retry"),
            &earlier,
        );
        let error = super::finish_cron(Err(primary), Some("worker failed".into()))
            .expect_err("primary remains a failure");
        assert_eq!(error.code().wire(), "DAEMON.STARTUP_FAILED");
        assert!(error.to_json().contains("earlier failure"));
        assert!(error.to_json().contains("worker failed"));
    }

    #[cfg(feature = "cron")]
    #[test]
    fn cron_failure_preserves_the_primary_and_has_recovery() {
        let primary =
            super::startup_error("RUNTIME.BIND_FAILED", "occupied", "choose another endpoint");
        let combined =
            super::finish_cron(Err(primary.clone()), Some("worker failed".into())).unwrap_err();
        assert_eq!(combined.code().wire(), primary.code().wire());
        assert!(combined.to_json().contains("occupied"));
        assert!(combined.to_json().contains("worker failed"));
        let worker_error = super::finish_cron(Ok(()), Some("worker failed".into())).unwrap_err();
        assert_eq!(worker_error.code().wire(), "DAEMON.STARTUP_FAILED");
        let fields = worker_error.fields();
        assert_eq!(fields.message, "worker failed");
        assert!(fields.details.iter().any(|(name, value)| {
            *name == "original_code" && value.to_json() == "\"CRON.WORKER_FAILED\""
        }));
        assert!(
            fields.details.iter().any(|(name, value)| {
                *name == "cause" && value.to_json() == "\"worker failed\""
            })
        );
        assert!(
            fields
                .hints
                .contains(&"inspect the cron worker failure and restart the daemon".to_owned())
        );
        assert_eq!(
            super::finish_cron(Err(primary.clone()), None)
                .unwrap_err()
                .code()
                .wire(),
            primary.code().wire()
        );
        assert!(super::finish_cron(Ok(()), None).is_ok());
    }
}
