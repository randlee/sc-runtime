//! Daemon process. Loads config, starts logging, then builds the daemon.
//!
//! Early failures print one stderr line, `<code> <cause> — <recovery>`, before
//! logging exists. `/health` does not check the widget database. `GET /ready`
//! does.

// rustc 1.98 needs a deeper query limit to lay out the daemon future when
// the MySQL store is generated.
#![recursion_limit = "256"]

#[cfg(test)]
#[path = "../tests/support/hang_guard.rs"]
mod hang_guard;

use std::{future::Future, process::ExitCode};

use clap::Parser;
use daemon::composition::report_bound;
use tokio_util::sync::CancellationToken;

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
    let shutdown = CancellationToken::new();
    let result = run_until_shutdown(shutdown.clone(), shutdown_signal(), async move {
        daemon::composition::start(args.endpoint, shutdown, report_bound)
            .await
            .map_err(|error| error.to_string())
    })
    .await;
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}

async fn run_until_shutdown(
    shutdown: CancellationToken,
    signal: impl Future<Output = std::io::Result<()>>,
    run: impl Future<Output = Result<(), String>>,
) -> Result<(), String> {
    tokio::pin!(run);
    tokio::select! {
        // Register signals before polling startup, retaining early cancellation.
        biased;
        signal = signal => {
            signal.map_err(|error| api_types::agent_line(
                "RUNTIME.SERVE_FAILED",
                error,
                "read the cause and start the daemon again",
            ))?;
            shutdown.cancel();
            run.await
        }
        result = &mut run => result,
    }
}

async fn shutdown_signal() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut interrupt = signal(SignalKind::interrupt())?;
        let mut terminate = signal(SignalKind::terminate())?;
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(windows)]
    {
        let mut interrupt = tokio::signal::windows::ctrl_c()?;
        let mut breaking = tokio::signal::windows::ctrl_break()?;
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = breaking.recv() => {}
        }
    }
    Ok(())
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
        api_types::agent_line("CLI.USAGE", cause, "run with --help")
    );
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::Path;

    use sc_config::ConfigError;

    use super::{CancellationToken, report_bound};

    #[tokio::test]
    async fn signal_cancels_cron_before_daemon_cleanup_finishes() {
        use std::future::Future;

        let shutdown = CancellationToken::new();
        let cron = shutdown.child_token();
        let (signal, signalled) = tokio::sync::oneshot::channel();
        let (entered, mut started) = tokio::sync::oneshot::channel();
        let (stopped, mut observed) = tokio::sync::oneshot::channel();
        let (release, cleanup) = tokio::sync::oneshot::channel();
        let run = super::run_until_shutdown(
            shutdown.clone(),
            async {
                signalled.await.expect("controlled signal");
                Ok(())
            },
            async move {
                entered.send(()).expect("startup observed");
                cron.cancelled().await;
                stopped.send(()).expect("cron cancellation observed");
                cleanup.await.expect("controlled cleanup");
                Err("cleanup failure".to_owned())
            },
        );
        tokio::pin!(run);
        std::future::poll_fn(|cx| {
            assert!(run.as_mut().poll(cx).is_pending());
            std::task::Poll::Ready(())
        })
        .await;
        started.try_recv().expect("daemon started");
        assert!(!shutdown.is_cancelled());
        signal.send(()).expect("trigger shutdown");
        std::future::poll_fn(|cx| {
            assert!(
                run.as_mut().poll(cx).is_pending(),
                "cleanup is still held open"
            );
            std::task::Poll::Ready(())
        })
        .await;
        assert!(shutdown.is_cancelled());
        observed.try_recv().expect("cron stopped during drain");
        release.send(()).expect("finish cleanup");
        assert_eq!(
            tokio::time::timeout(crate::hang_guard::HANG_GUARD, run)
                .await
                .expect("signal shutdown completed"),
            Err("cleanup failure".into())
        );
    }

    #[tokio::test]
    async fn signal_registration_failure_prevents_startup() {
        let shutdown = CancellationToken::new();
        let mut started = false;
        let error = super::run_until_shutdown(
            shutdown.clone(),
            async { Err(std::io::Error::other("signal registration denied")) },
            async {
                started = true;
                Ok(())
            },
        )
        .await
        .expect_err("registration failure is reported");
        assert!(!started);
        assert!(!shutdown.is_cancelled());
        assert_eq!(
            error,
            "RUNTIME.SERVE_FAILED signal registration denied — read the cause and start the daemon again"
        );
    }

    fn startup_line(err: &ConfigError) -> String {
        api_types::agent_line(err.code(), err.cause(), err.recovery())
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

    #[tokio::test]
    async fn runtime_failure_before_stores_releases_handles_without_waiting_for_worker() {
        let root = tempfile::tempdir().expect("instance root");
        let mut values: serde_json::Value =
            serde_json::from_str(include_str!("../../../config/default.json"))
                .expect("default config");
        values["instance_root"] = serde_json::json!(root.path());
        values["database"] = serde_json::json!("invalid-endpoint-application.db");
        let mut config: daemon::AppConfig = serde_json::from_value(values).expect("config");
        config.daemon.ui_dir = None;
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
            crate::hang_guard::HANG_GUARD,
            daemon::composition::run(
                &config,
                &app,
                &observability,
                CancellationToken::new(),
                report_bound,
            ),
        )
        .await
        .expect("no worker handle exists before the stores closure runs")
        .expect_err("endpoint rejected");
        assert_eq!(error.code, "RUNTIME.ENDPOINT_FAILED");
        assert_eq!(
            error.cause,
            "the endpoint could not be resolved: TRANSPORT.INVALID_ENDPOINT: invalid-endpoint: endpoint must start with uds: or tcp:"
        );
        assert_eq!(error.recovery, "Use uds:<path> or tcp:<socket-addr>.");
        assert_eq!(
            error.to_string(),
            "RUNTIME.ENDPOINT_FAILED the endpoint could not be resolved: TRANSPORT.INVALID_ENDPOINT: invalid-endpoint: endpoint must start with uds: or tcp: — Use uds:<path> or tcp:<socket-addr>."
        );
        assert!(
            !root.path().join("invalid-endpoint-application.db").exists(),
            "endpoint failure must not open the database"
        );
        assert_eq!(weak.strong_count(), 1, "only owner retains logger handle");
        observability.shutdown().expect("consuming shutdown");
        assert!(weak.upgrade().is_none());
    }

    #[tokio::test]
    async fn lock_loser_does_not_open_database() {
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
        values["database"] = serde_json::json!("losing-invocation-application.db");
        let mut config: daemon::AppConfig = serde_json::from_value(values).expect("config");
        config.daemon.ui_dir = None;
        config.daemon.endpoint_flag = Some("tcp:127.0.0.1:0".to_owned());
        let observability = daemon::observability::Observability::init(
            daemon::APP_NAME,
            &config.logging,
            root.to_path_buf(),
        )
        .unwrap_or_else(|error| panic!("logger: {error}"));
        let weak = std::sync::Arc::downgrade(&observability.logger());
        let error = tokio::time::timeout(
            crate::hang_guard::HANG_GUARD,
            daemon::composition::run(
                &config,
                &app,
                &observability,
                CancellationToken::new(),
                report_bound,
            ),
        )
        .await
        .expect("lock contention and unused sender cleanup are bounded")
        .expect_err("lock held");
        assert_eq!(error.code, "RUNTIME.LOCK_HELD");
        assert_eq!(error.cause, "a daemon already holds the instance lock");
        assert_eq!(
            error.recovery,
            "stop the other daemon for this instance root, or choose a different instance root"
        );
        assert_eq!(
            error.to_string(),
            "RUNTIME.LOCK_HELD a daemon already holds the instance lock — stop the other daemon for this instance root, or choose a different instance root"
        );
        assert!(
            !root.join("losing-invocation-application.db").exists(),
            "losing invocation must not open its database"
        );
        assert_eq!(weak.strong_count(), 1, "unused startup logger was released");
        observability.shutdown().expect("logger shutdown");
        let health: serde_json::Value = holder
            .client()
            .get("/health")
            .await
            .expect("holder still serves");
        assert_eq!(health["ok"], true);
        holder.shutdown().await.expect("fixture cleanup");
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
