//! Daemon process. Loads config, starts logging, then builds the daemon.
//!
//! Early failures print one stderr line, `<code> <cause> — <recovery>`, before
//! logging exists. `/health` does not check the widget database. `GET /ready`
//! does.

// rustc 1.98 needs a deeper query limit to lay out the daemon future when
// the MySQL store is generated.
#![recursion_limit = "256"]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = daemon::APP_NAME)]
struct Args {
    /// Listen endpoint override (`uds:<path>` or `tcp:<socket-addr>`).
    #[arg(long)]
    endpoint: Option<String>,
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = match Args::try_parse() {
        Ok(args) => args,
        Err(err) => return usage(err),
    };
    let config_name = match sc_config::AppName::new(daemon::APP_NAME) {
        Ok(name) => name,
        Err(err) => return config_exit(&err),
    };
    let mut config = match sc_config::load::<daemon::AppConfig>(config_name) {
        Ok(config) => config,
        Err(err) => return config_exit(&err),
    };
    if args.endpoint.is_some() {
        config.daemon.endpoint_flag = args.endpoint;
    }
    let transport_name = match sc_transport::AppName::new(daemon::APP_NAME) {
        Ok(name) => name,
        Err(err) => {
            return transport_exit(&err);
        }
    };
    let log_root = match log_root(&config, &transport_name) {
        Ok(path) => path,
        Err(err) => {
            return transport_exit(&err);
        }
    };
    let observability = match daemon::observability::Observability::init(
        daemon::APP_NAME,
        &config.logging,
        log_root,
    ) {
        Ok(observability) => observability,
        Err(err) => {
            return startup_exit(
                "DAEMON.OBSERVABILITY",
                err,
                "fix logging configuration or sink paths and retry",
            );
        }
    };
    let result = daemon::composition::run(
        &config,
        &transport_name,
        &observability,
        #[cfg(feature = "cron")]
        daemon::composition::CronServices::default(),
    )
    .await;
    // `run` has joined both library users and dropped every injected handle.
    match daemon::agent_error::finish(result, observability.shutdown()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}

fn log_root(
    config: &daemon::AppConfig,
    app: &sc_transport::AppName,
) -> Result<PathBuf, sc_transport::TransportError> {
    if let Some(root) = &config.logging.log_root {
        return Ok(root.clone());
    }
    daemon::instance_root(config, app)
}

fn transport_exit(error: &sc_transport::TransportError) -> ExitCode {
    eprintln!("{}", daemon::agent_error::transport_error(error));
    ExitCode::from(1)
}

fn startup_exit(code: &str, cause: impl std::fmt::Display, recovery: &str) -> ExitCode {
    eprintln!(
        "{}",
        daemon::agent_error::format_agent_error(code, cause, recovery)
    );
    ExitCode::from(1)
}

// `ConfigError`'s `Display` already includes `code()` and `recovery()`.
// Pass those to `startup_exit` once so the stderr line does not repeat them.
fn config_exit(err: &sc_config::ConfigError) -> ExitCode {
    startup_exit(err.code(), err.cause(), err.recovery())
}

fn usage(err: clap::Error) -> ExitCode {
    if matches!(
        err.kind(),
        clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
    ) {
        print!("{err}");
        return ExitCode::from(u8::try_from(err.exit_code()).unwrap_or(0));
    }
    let rendered = err.to_string();
    let cause = rendered
        .lines()
        .find(|line| !line.is_empty())
        .unwrap_or("invalid arguments");
    eprintln!(
        "{}",
        daemon::agent_error::format_agent_error("CLI.USAGE", cause, "run with --help")
    );
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::Path;

    use sc_config::ConfigError;

    fn startup_line(err: &ConfigError) -> String {
        daemon::agent_error::format_agent_error(err.code(), err.cause(), err.recovery())
    }

    fn assert_library_line(err: &ConfigError) {
        let line = startup_line(err);
        let code = err.code();
        let recovery = err.recovery();
        assert!(line.starts_with(&format!("{code} ")), "{line}");
        let (head, tail) = line
            .split_once(" — ")
            .unwrap_or_else(|| panic!("missing recovery separator: {line}"));
        assert_eq!(tail, recovery, "{line}");
        assert!(head.starts_with(code), "{line}");
        assert!(!head[code.len()..].contains(code), "{line}");
        assert!(!head.contains(recovery), "{line}");
        assert!(!line.contains("DAEMON.CONFIG"), "{line}");
        assert!(!err.cause().is_empty(), "{line}");
    }

    #[cfg(feature = "cron")]
    #[tokio::test]
    async fn runtime_failure_before_stores_releases_handles_without_waiting_for_worker() {
        let root = tempfile::tempdir().expect("instance root");
        let mut values: serde_json::Value =
            serde_json::from_str(include_str!("../../../config/default.json"))
                .expect("default config");
        values["instance_root"] = serde_json::json!(root.path());
        values["cron"]["database_path"] = serde_json::json!("invalid-endpoint-cron.db");
        let mut config: daemon::AppConfig = serde_json::from_value(values).expect("config");
        config.daemon.endpoint_flag = Some("invalid-endpoint".to_owned());
        let observability = daemon::observability::Observability::init(
            daemon::APP_NAME,
            &config.logging,
            root.path().to_path_buf(),
        )
        .unwrap_or_else(|error| panic!("logger: {error}"));
        let weak = std::sync::Arc::downgrade(&observability.logger());
        let app = sc_transport::AppName::new(daemon::APP_NAME).expect("app");
        let error = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            daemon::composition::run(
                &config,
                &app,
                &observability,
                daemon::composition::CronServices::default(),
            ),
        )
        .await
        .expect("no worker handle exists before the stores closure runs")
        .expect_err("endpoint rejected");
        assert_eq!(
            error,
            "RUNTIME.ENDPOINT_FAILED the endpoint could not be resolved: TRANSPORT.INVALID_ENDPOINT: invalid-endpoint: endpoint must start with uds: or tcp: — Use uds:<path> or tcp:<socket-addr>."
        );
        assert!(
            !root.path().join("invalid-endpoint-cron.db").exists(),
            "endpoint failure must not open cron"
        );
        assert_eq!(weak.strong_count(), 1, "only owner retains logger handle");
        observability.shutdown().expect("consuming shutdown");
        assert!(weak.upgrade().is_none());
        assert_no_cron_events(root.path());
    }

    #[cfg(feature = "cron")]
    fn assert_no_cron_events(root: &Path) {
        let log = root
            .join("logs")
            .join(format!("{}.log.jsonl", daemon::APP_NAME));
        let lines = match std::fs::read_to_string(log) {
            Ok(lines) => lines,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => panic!("flushed log: {error}"),
        };
        for line in lines.lines() {
            let event: sc_observability_types::LogEvent =
                serde_json::from_str(line).expect("event");
            assert!(
                !event.target.as_str().starts_with("cron."),
                "cron must not open or start a worker"
            );
        }
    }

    #[cfg(feature = "cron")]
    #[tokio::test]
    async fn lock_loser_leaves_fresh_cron_database_absent_and_never_starts_worker() {
        let app = sc_transport::AppName::new(daemon::APP_NAME).expect("app");
        let mut runtime_config = sc_runtime::DaemonConfig::default();
        runtime_config.endpoint_flag = Some("tcp:127.0.0.1:0".to_owned());
        let holder = sc_runtime::testing::DaemonFixture::start_with(
            sc_runtime::Daemon::builder(&app, &runtime_config)
                .stores(|| async { Ok(()) })
                .routes(|()| utoipa_axum::router::OpenApiRouter::new()),
            || async {},
        )
        .await
        .expect("fixture holds daemon.lock");
        let root = holder.instance_root();
        let mut values: serde_json::Value =
            serde_json::from_str(include_str!("../../../config/default.json"))
                .expect("default config");
        values["instance_root"] = serde_json::json!(root);
        values["cron"]["database_path"] = serde_json::json!("losing-invocation-cron.db");
        let mut config: daemon::AppConfig = serde_json::from_value(values).expect("config");
        config.daemon.endpoint_flag = Some("tcp:127.0.0.1:0".to_owned());
        let observability = daemon::observability::Observability::init(
            daemon::APP_NAME,
            &config.logging,
            root.to_path_buf(),
        )
        .unwrap_or_else(|error| panic!("logger: {error}"));
        let weak = std::sync::Arc::downgrade(&observability.logger());
        let error = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            daemon::composition::run(
                &config,
                &app,
                &observability,
                daemon::composition::CronServices::default(),
            ),
        )
        .await
        .expect("lock contention and unused sender cleanup are bounded")
        .expect_err("lock held");
        assert_eq!(
            error,
            "RUNTIME.LOCK_HELD a daemon already holds the instance lock — stop the other daemon for this instance root, or choose a different instance root"
        );
        assert!(
            !root.join("losing-invocation-cron.db").exists(),
            "losing invocation must not open its distinct cron database"
        );
        assert_eq!(weak.strong_count(), 1, "unused startup logger was released");
        observability.shutdown().expect("logger shutdown");
        assert_no_cron_events(root);
        let health: serde_json::Value = holder
            .client()
            .get("/health")
            .await
            .expect("holder still serves");
        assert_eq!(health["ok"], true);
        holder.shutdown().await.expect("fixture cleanup");
    }

    #[cfg(feature = "cron")]
    #[tokio::test]
    async fn cron_scheduler_open_failure_preserves_exact_code_cause_and_recovery() {
        let root = tempfile::tempdir().expect("instance root");
        let config = daemon::cron::CronConfig {
            database_path: Path::new("../outside.db").to_path_buf(),
            ..daemon::cron::CronConfig::default()
        };
        let app_config: daemon::AppConfig =
            serde_json::from_str(include_str!("../../../config/default.json"))
                .expect("default application config");
        let observability = daemon::observability::Observability::init(
            daemon::APP_NAME,
            &app_config.logging,
            root.path().to_path_buf(),
        )
        .unwrap_or_else(|error| panic!("logger: {error}"));
        let weak = std::sync::Arc::downgrade(&observability.logger());
        let error = match daemon::composition::CronServices::default().open_scheduler(
            &config,
            root.path(),
            observability.logger(),
        ) {
            Err(error) => error,
            Ok(_) => panic!("parent traversal in the cron path must be rejected"),
        };
        assert_eq!(
            error.to_string(),
            "invalid schedule: cron.database_path must be a relative path without parent traversal"
        );
        assert_eq!(error.code(), "INVALID_SPEC");
        assert_eq!(
            error.recovery(),
            "correct the named field; if the detail names the schedule row limit, stop or delete a schedule to free a row, or raise ScheduleLimits at store open or in app config"
        );
        assert_eq!(
            daemon::agent_error::format_agent_error(
                error.code(),
                error.public_message(),
                error.recovery(),
            ),
            "INVALID_SPEC invalid cron specification — correct the named field; if the detail names the schedule row limit, stop or delete a schedule to free a row, or raise ScheduleLimits at store open or in app config",
        );
        assert_eq!(
            weak.strong_count(),
            1,
            "failed cron open releases all injected handles"
        );
        observability.shutdown().expect("logger shutdown");
        assert_no_cron_events(root.path());
    }

    #[cfg(feature = "cron")]
    #[tokio::test]
    #[ignore = "server layouts require a live database; generated SQLite and paired layouts run this explicitly"]
    async fn cron_startup_failure_preserves_exact_code_cause_and_recovery() {
        let root = tempfile::tempdir().expect("instance root");
        let mut values: serde_json::Value =
            serde_json::from_str(include_str!("../../../config/default.json"))
                .expect("default config");
        values["instance_root"] = serde_json::json!(root.path());
        values["cron"]["database_path"] = serde_json::json!("../outside.db");
        let configured_url = values
            .get("remote_database")
            .and_then(serde_json::Value::as_str)
            .or_else(|| values.get("database").and_then(serde_json::Value::as_str));
        if let Some(configured_url) = configured_url {
            let variable = if configured_url.starts_with("postgres://")
                || configured_url.starts_with("postgresql://")
            {
                "POSTGRES_DATABASE_URL"
            } else if configured_url.starts_with("mysql://") {
                "MYSQL_DATABASE_URL"
            } else {
                ""
            };
            if !variable.is_empty() {
                let url = std::env::var(variable).unwrap_or_else(|_| {
                    panic!("{variable} is required for the live cron startup test")
                });
                let field = if values.get("remote_database").is_some() {
                    "remote_database"
                } else {
                    "database"
                };
                values[field] = serde_json::Value::String(url);
            }
        }
        let mut config: daemon::AppConfig = serde_json::from_value(values).expect("config");
        config.daemon.endpoint_flag = Some("tcp:127.0.0.1:0".to_owned());
        let observability = daemon::observability::Observability::init(
            daemon::APP_NAME,
            &config.logging,
            root.path().to_path_buf(),
        )
        .unwrap_or_else(|error| panic!("logger: {error}"));
        let app = sc_transport::AppName::new(daemon::APP_NAME).expect("app");
        let result = daemon::composition::run(
            &config,
            &app,
            &observability,
            daemon::composition::CronServices::default(),
        )
        .await;
        observability.shutdown().expect("logger shutdown");
        let error = result.expect_err("invalid cron path must fail application startup");
        let (code, detail) = error.split_once(' ').expect("error code");
        let (cause, recovery) = detail.split_once(" — ").expect("error recovery");
        assert_eq!(code, "INVALID_SPEC");
        assert_eq!(cause, "invalid cron specification");
        assert_eq!(
            recovery,
            "correct the named field; if the detail names the schedule row limit, stop or delete a schedule to free a row, or raise ScheduleLimits at store open or in app config"
        );
        assert_no_cron_events(root.path());
    }

    #[test]
    fn config_startup_uses_each_library_code_once() {
        let errors = [
            ConfigError::MissingDefault {
                path: Path::new("config/default.json").to_path_buf(),
            },
            ConfigError::Read {
                path: Path::new("config/default.json").to_path_buf(),
                source: std::io::Error::other("denied"),
            },
            ConfigError::Parse {
                path: Path::new("config/default.json").to_path_buf(),
                line: 2,
                column: 4,
                message: "unexpected ; token".to_owned(),
            },
            ConfigError::Override {
                variable: "MY_APP__A__B".to_owned(),
            },
            ConfigError::Deserialize {
                message: "type".to_owned(),
                files: vec![Path::new("config/default.json").to_path_buf()],
                variables: vec!["MY_APP__A".to_owned()],
            },
            ConfigError::InvalidName {
                name: "my app".to_owned(),
            },
            ConfigError::NonUnicode {
                variable: OsString::from("MY_APP__NAME"),
            },
        ];
        for err in &errors {
            assert_library_line(err);
        }
    }
}
