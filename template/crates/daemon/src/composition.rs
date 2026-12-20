//! Application-owned assembly shared by production main and composition tests.
use std::path::Path;
use std::{future::Future, io::Write};

use sc_runtime::{DaemonBuilder, NeedRoutes, Ready, RuntimeError};
use tokio_util::sync::CancellationToken;
use utoipa_axum::router::OpenApiRouter;

/// Runs the application until its runtime shuts down.
///
/// # Errors
/// Returns the structured runtime failure.
pub async fn run(
    config: &crate::AppConfig,
    transport_name: &sc_transport::AppName,
    observability: &crate::observability::Observability,
    shutdown: CancellationToken,
    on_bound: impl FnOnce(sc_transport::Endpoint) + Send + 'static,
) -> Result<(), String> {
    let targets = crate::store_targets(config, transport_name)
        .map_err(|error| crate::agent_error::transport_error(&error))?;
    #[cfg(feature = "cron")]
    let cron_config = config.cron.clone();
    #[cfg(feature = "cron")]
    let cron_logger = observability.logger();
    #[cfg(feature = "cron")]
    let (worker_tx, worker_rx) = tokio::sync::oneshot::channel::<(
        CancellationToken,
        tokio::task::JoinHandle<Result<(), sc_cron::CronError>>,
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
                let cron = crate::cron::open(&cron_config, stores.sqlite_database(), cron_logger)?;
                let state = RuntimeStores::new(
                    stores,
                    #[cfg(feature = "cron")]
                    Some(cron.clone()),
                )?;
                #[cfg(feature = "cron")]
                {
                    let cancel = CancellationToken::new();
                    let worker_cancel = cancel.clone();
                    let worker = tokio::spawn(async move { cron.run(worker_cancel).await });
                    let _ = worker_tx.send((cancel, worker));
                }
                Ok(state)
            }),
    );
    #[cfg(feature = "cron")]
    {
        let result = builder
            .run_with_cleanup_and_bound(on_bound, || async {
                if let Ok((cancel, worker)) = worker_rx.await {
                    cancel.cancel();
                    match worker.await {
                        Ok(Ok(())) => {}
                        Ok(Err(error)) => cron_failure = Some(error.to_string()),
                        Err(error) => cron_failure = Some(format!("cron worker failed: {error}")),
                    }
                }
            })
            .await;
        finish_cron(
            result.map_err(|error| crate::agent_error::runtime_error(&error)),
            cron_failure,
        )
    }
    #[cfg(not(feature = "cron"))]
    {
        builder
            .run_with_cleanup_and_bound(on_bound, || async {})
            .await
            .map_err(|error| crate::agent_error::runtime_error(&error))
    }
}

#[cfg(feature = "cron")]
fn finish_cron(primary: Result<(), String>, worker: Option<String>) -> Result<(), String> {
    if let Some(cause) = worker {
        let worker = crate::agent_error::format_agent_error(
            "CRON.WORKER_FAILED",
            cause,
            "inspect the cron worker failure and restart the daemon",
        );
        return Err(match primary {
            Ok(()) => worker,
            Err(primary) => format!("{primary}; {worker}"),
        });
    }
    primary
}

/// Loads the project configuration and resolves the optional web UI directory.
///
/// # Errors
/// Returns an agent-formatted startup error.
pub async fn start(
    endpoint_flag: Option<String>,
    shutdown: CancellationToken,
    on_bound: impl FnOnce(sc_transport::Endpoint) + Send + 'static,
) -> Result<(), String> {
    let config_name = sc_config::AppName::new(crate::APP_NAME).map_err(|error| {
        crate::agent_error::format_agent_error(error.code(), error.cause(), error.recovery())
    })?;
    let mut config = sc_config::load::<crate::AppConfig>(config_name).map_err(|error| {
        crate::agent_error::format_agent_error(error.code(), error.cause(), error.recovery())
    })?;
    config.daemon.endpoint_flag = endpoint_flag;
    resolve_ui_dir(&mut config, Path::new("config"))?;
    let transport_name = sc_transport::AppName::new(crate::APP_NAME)
        .map_err(|error| crate::agent_error::transport_error(&error))?;
    let log_root = config.logging.log_root.clone().map_or_else(
        || {
            crate::instance_root(&config, &transport_name)
                .map_err(|error| crate::agent_error::transport_error(&error))
        },
        Ok,
    )?;
    let observability =
        crate::observability::Observability::init(crate::APP_NAME, &config.logging, log_root)
            .map_err(|error| {
                crate::agent_error::format_agent_error(
                    "DAEMON.OBSERVABILITY",
                    error,
                    "fix logging configuration or sink paths and retry",
                )
            })?;
    let result = run(&config, &transport_name, &observability, shutdown, on_bound).await;
    crate::agent_error::finish(result, observability.shutdown())
}

/// Resolves the startup endpoint without creating the instance directory.
///
/// # Errors
/// Returns the same agent-formatted startup errors as the daemon process.
pub fn endpoint(endpoint_flag: Option<String>) -> Result<sc_transport::Endpoint, String> {
    let config_name = sc_config::AppName::new(crate::APP_NAME).map_err(|error| {
        crate::agent_error::format_agent_error(error.code(), error.cause(), error.recovery())
    })?;
    let config = sc_config::load::<crate::AppConfig>(config_name).map_err(|error| {
        crate::agent_error::format_agent_error(error.code(), error.cause(), error.recovery())
    })?;
    let app = sc_transport::AppName::new(crate::APP_NAME)
        .map_err(|error| crate::agent_error::transport_error(&error))?;
    sc_transport::resolve_endpoint(
        &app,
        endpoint_flag.as_deref().map(std::ffi::OsStr::new),
        std::env::var_os("SC_ENDPOINT").as_deref(),
        &config.daemon.transport,
    )
    .map_err(|error| crate::agent_error::transport_error(&error))
}

fn resolve_ui_dir(config: &mut crate::AppConfig, config_dir: &Path) -> Result<(), String> {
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
) -> Result<(), String> {
    if path.is_absolute() {
        return Ok(());
    }
    if from_env {
        return Err(crate::agent_error::format_agent_error(
            "RUNTIME.UI_DIR_RELATIVE",
            "ui_dir from environment is relative",
            "set an absolute ui_dir path",
        ));
    }
    let root = current_dir().map_err(|error| {
        crate::agent_error::format_agent_error(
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
    Fut: Future<Output = Result<RuntimeStores, RuntimeError>> + Send + 'static,
{
    let routes = RuntimeStores::routes as fn(RuntimeStores) -> OpenApiRouter;
    #[cfg(feature = "mcp")]
    {
        let builder = builder.routes(routes);
        builder.mcp(crate::mcp::runtime_service)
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
    #[cfg(feature = "mcp")]
    pub(crate) tools: rmcp::handler::server::router::tool::ToolRouter<crate::Server>,
}

impl RuntimeStores {
    /// Registers the operations once against the opened application stores.
    ///
    /// # Errors
    /// Returns the startup error if the operation names collide.
    pub fn new(
        stores: service::Stores,
        #[cfg(feature = "cron")] cron: Option<crate::cron::Scheduler>,
    ) -> Result<Self, RuntimeError> {
        let built = crate::ops::build(
            stores.clone(),
            #[cfg(feature = "cron")]
            cron,
        )
        .map_err(operations_failed)?;
        Ok(Self {
            stores,
            http: built.http,
            #[cfg(feature = "mcp")]
            tools: built.tools,
        })
    }

    fn routes(self) -> OpenApiRouter {
        crate::routes::router(self.stores, self.http)
    }
}

fn operations_failed(error: sc_command::OpError) -> sc_runtime::RuntimeError {
    sc_runtime::RuntimeError::stores_failed(
        sc_command::DUPLICATE_NAME_CODE,
        error.to_string(),
        "use distinct operation names",
        None,
    )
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
    fn ui_dir_relative_resolves_against_config_file() {
        let mut ui = std::path::PathBuf::from("../ui/dist");
        resolve_ui_path(
            &mut ui,
            std::path::Path::new("/app/config"),
            false,
            std::env::current_dir,
        )
        .expect("resolve");
        assert_eq!(ui, std::path::Path::new("/app/config/../ui/dist"));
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
        assert!(error.starts_with("RUNTIME.UI_DIR_RELATIVE "), "{error}");
        assert_eq!(ui, std::path::Path::new("ui/dist"));
    }

    #[test]
    fn ui_dir_current_directory_failure_has_its_own_code() {
        let mut ui = std::path::PathBuf::from("ui/dist");
        let error = resolve_ui_path(&mut ui, std::path::Path::new("config"), false, || {
            Err(std::io::Error::other("current directory unavailable"))
        })
        .expect_err("current directory unavailable");
        assert!(error.starts_with("RUNTIME.CURRENT_DIR_FAILED "), "{error}");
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

    #[tokio::test]
    async fn endpoint_resolution_does_not_create_instance_directory() {
        const CHILD: &str = "SC_ENDPOINT_CHECK_CHILD";
        if std::env::var_os(CHILD).is_some() {
            let resolved =
                super::endpoint(Some("tcp:127.0.0.1:0".into())).expect("endpoint resolution");
            assert_eq!(resolved.to_string(), "tcp:127.0.0.1:0");
            assert!(!std::path::Path::new("not-created").exists());
            return;
        }
        let root = tempfile::tempdir().expect("temp working directory");
        std::fs::create_dir(root.path().join("config")).expect("config directory");
        let mut config: serde_json::Value =
            serde_json::from_str(include_str!("../../../config/default.json")).expect("config");
        config["instance_root"] = serde_json::json!(root.path().join("not-created"));
        std::fs::write(root.path().join("config/default.json"), config.to_string())
            .expect("config");
        let output = tokio::time::timeout(
            std::time::Duration::from_secs(1800),
            tokio::process::Command::new(std::env::current_exe().expect("test executable"))
                .args(["--exact", "composition::startup_tests::endpoint_resolution_does_not_create_instance_directory"])
                .current_dir(root.path()).env_clear().env(CHILD, "1")
                .kill_on_drop(true).output(),
        ).await.expect("hang-only guard: endpoint test child").expect("endpoint test child");
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!root.path().join("not-created").exists());
    }

    #[cfg(feature = "cron")]
    #[test]
    fn cron_failure_preserves_the_primary_and_has_recovery() {
        let primary = "RUNTIME.BIND_FAILED occupied — choose another endpoint".to_owned();
        let worker = "CRON.WORKER_FAILED worker failed — inspect the cron worker failure and restart the daemon";
        assert_eq!(
            super::finish_cron(Err(primary.clone()), Some("worker failed".into())),
            Err(format!("{primary}; {worker}"))
        );
        assert_eq!(
            super::finish_cron(Ok(()), Some("worker failed".into())),
            Err(worker.into())
        );
        assert_eq!(super::finish_cron(Err(primary.clone()), None), Err(primary));
        assert_eq!(super::finish_cron(Ok(()), None), Ok(()));
    }
}
