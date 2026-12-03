//! Report-only CLI. `daemon start` is the one command that execs the daemon.

#[cfg(feature = "cron-commands")]
pub mod cron_commands;

use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

use api_types::{CreateWidget, GetWidget, WidgetId, WidgetName};
#[cfg(feature = "general-db")]
use api_types::{DeleteRow, DeleteWidget};
use clap::{Parser, Subcommand};
use sc_command::{Envelope, ErrorKind, OpError};
use sc_transport::{Client, Endpoint, TransportConfig, TransportError};
use serde::Serialize;
use serde_json::Value;

/// Generated application name. cargo-generate fills this from `--name`.
pub const APP_NAME: &str = "{{project-name}}";

/// Stable code for argv that does not match a command.
pub const CODE_USAGE: &str = "CLI.USAGE";

/// Stable code when `daemon start` cannot exec the sibling daemon binary.
pub const CODE_DAEMON_EXEC: &str = "DAEMON.EXEC_FAILED";

/// Recovery line for [`CODE_DAEMON_EXEC`].
const DAEMON_EXEC_RECOVERY: &str = "build the sibling daemon binary and run daemon start again";

/// Envelope message for [`CODE_DAEMON_EXEC`].
const DAEMON_EXEC_MESSAGE: &str = "the daemon binary could not be started";

/// Parsed argv, excluding the program name.
#[derive(Clone, PartialEq, Eq)]
pub enum Command {
    #[cfg(feature = "cron-commands")]
    /// Standard cron request sent unchanged through the daemon boundary.
    Cron {
        /// Canonical version-1 JSON request.
        request: Value,
        /// Endpoint override.
        endpoint: Option<String>,
        /// Print the canonical JSON envelope.
        json: bool,
    },
    /// Exec the daemon binary. Report-only commands never produce this.
    DaemonStart {
        /// `--json` was present.
        json: bool,
    },
    /// `widget create`.
    WidgetCreate {
        /// Widget name.
        name: String,
        /// `--endpoint` text, when the flag was present.
        endpoint: Option<String>,
        /// `--json` was present.
        json: bool,
    },
    /// `widget get`.
    WidgetGet {
        /// Widget id.
        id: String,
        /// `--endpoint` text, when the flag was present.
        endpoint: Option<String>,
        /// `--json` was present.
        json: bool,
    },
    /// `widget delete`. Present when general database commands are on.
    #[cfg(feature = "general-db")]
    WidgetDelete {
        /// Widget id.
        id: String,
        /// `--endpoint` text, when the flag was present.
        endpoint: Option<String>,
        /// `--json` was present.
        json: bool,
    },
    /// `delete row <table> <id>`. Present when general database commands are on.
    #[cfg(feature = "general-db")]
    DeleteRow {
        /// Table name.
        table: String,
        /// Row id.
        id: String,
        /// `--endpoint` text, when the flag was present.
        endpoint: Option<String>,
        /// `--json` was present.
        json: bool,
    },
}

impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(feature = "cron-commands")]
            Self::Cron { json, .. } => f
                .debug_struct("Cron")
                .field("json", json)
                .finish_non_exhaustive(),
            Self::DaemonStart { json } => {
                f.debug_struct("DaemonStart").field("json", json).finish()
            }
            Self::WidgetCreate {
                name,
                endpoint,
                json,
            } => f
                .debug_struct("WidgetCreate")
                .field("name", name)
                .field("endpoint", endpoint)
                .field("json", json)
                .finish(),
            Self::WidgetGet { id, endpoint, json } => f
                .debug_struct("WidgetGet")
                .field("id", id)
                .field("endpoint", endpoint)
                .field("json", json)
                .finish(),
            #[cfg(feature = "general-db")]
            Self::WidgetDelete { id, endpoint, json } => f
                .debug_struct("WidgetDelete")
                .field("id", id)
                .field("endpoint", endpoint)
                .field("json", json)
                .finish(),
            #[cfg(feature = "general-db")]
            Self::DeleteRow {
                table,
                id,
                endpoint,
                json,
            } => f
                .debug_struct("DeleteRow")
                .field("table", table)
                .field("id", id)
                .field("endpoint", endpoint)
                .field("json", json)
                .finish(),
        }
    }
}

/// Structured parse failure. `--help` carries clap's rendered text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// Stable code. Usage failures use [`CODE_USAGE`].
    pub code: &'static str,
    /// What was wrong with the arguments.
    pub cause: String,
    /// How to recover.
    pub recovery: &'static str,
    /// Process status. Help exits 0. Usage exits 2.
    pub exit_code: u8,
    /// Rendered help or version text, when clap asked to display it.
    pub help: Option<String>,
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&api_types::agent_line(self.code, &self.cause, self.recovery))
    }
}

impl ParseError {
    fn usage(cause: impl Into<String>) -> Self {
        Self {
            code: CODE_USAGE,
            cause: cause.into(),
            recovery: "run with --help",
            exit_code: 2,
            help: None,
        }
    }

    fn from_clap(err: clap::Error) -> Self {
        let help = matches!(
            err.kind(),
            clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
        );
        if help {
            let exit_code = u8::try_from(err.exit_code()).unwrap_or(0);
            return Self {
                code: CODE_USAGE,
                cause: "help requested".to_owned(),
                recovery: "see the command help",
                exit_code,
                help: Some(err.to_string()),
            };
        }
        let cause = err
            .to_string()
            .lines()
            .find(|line| !line.is_empty())
            .unwrap_or("invalid arguments")
            .to_owned();
        Self::usage(cause)
    }
}

#[derive(Parser, Debug)]
#[command(name = APP_NAME)]
struct CliArgs {
    /// Endpoint override (`uds:<path>` or `tcp:<socket-addr>`).
    #[arg(long, global = true)]
    endpoint: Option<String>,

    /// Print the JSON envelope.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: CliCommand,
}

#[derive(Subcommand, Debug)]
enum CliCommand {
    #[cfg(feature = "cron-commands")]
    /// Optional standard cron management commands.
    Cron {
        #[command(subcommand)]
        action: cron_commands::CronAction,
    },
    /// Daemon process commands.
    Daemon {
        #[command(subcommand)]
        action: DaemonAction,
    },
    /// Widget commands.
    Widget {
        #[command(subcommand)]
        action: WidgetAction,
    },
    /// General database commands. Absent when the feature is off.
    #[cfg(feature = "general-db")]
    Delete {
        #[command(subcommand)]
        action: DeleteAction,
    },
}

#[derive(Subcommand, Debug)]
enum DaemonAction {
    /// Replace this process with the daemon binary.
    Start,
}

#[derive(Subcommand, Debug)]
enum WidgetAction {
    /// Create one widget.
    Create {
        /// Widget name.
        #[arg(long)]
        name: String,
    },
    /// Get one widget by id.
    Get {
        /// Widget id.
        #[arg(long)]
        id: String,
    },
    /// Delete one widget. Same delete as `delete row widgets <id>`.
    #[cfg(feature = "general-db")]
    Delete {
        /// Widget id.
        #[arg(long)]
        id: String,
    },
}

/// `delete row`.
#[cfg(feature = "general-db")]
#[derive(Subcommand, Debug)]
enum DeleteAction {
    /// Delete one row by table and id.
    Row {
        /// Table name.
        table: String,
        /// Row id.
        id: String,
    },
}

/// Loads the endpoint fields and ignores the daemon-only keys.
#[derive(Debug, serde::Deserialize)]
struct CliConfig {
    #[serde(flatten)]
    transport: TransportConfig,
}

/// Parses CLI arguments.
///
/// # Errors
///
/// Returns [`ParseError`] with code [`CODE_USAGE`] when the arguments do not
/// match a command.
pub fn parse(args: &[String]) -> Result<Command, ParseError> {
    let parsed =
        CliArgs::try_parse_from(std::iter::once(APP_NAME.to_owned()).chain(args.iter().cloned()))
            .map_err(ParseError::from_clap)?;
    let endpoint = parsed.endpoint;
    let json = parsed.json;
    let command = match parsed.command {
        #[cfg(feature = "cron-commands")]
        CliCommand::Cron { action } => Command::Cron {
            request: cron_commands::parse(action)?,
            endpoint,
            json,
        },
        CliCommand::Daemon {
            action: DaemonAction::Start,
        } => Command::DaemonStart { json },
        CliCommand::Widget {
            action: WidgetAction::Create { name },
        } => Command::WidgetCreate {
            name,
            endpoint,
            json,
        },
        CliCommand::Widget {
            action: WidgetAction::Get { id },
        } => Command::WidgetGet { id, endpoint, json },
        #[cfg(feature = "general-db")]
        CliCommand::Widget {
            action: WidgetAction::Delete { id },
        } => Command::WidgetDelete { id, endpoint, json },
        #[cfg(feature = "general-db")]
        CliCommand::Delete {
            action: DeleteAction::Row { table, id },
        } => Command::DeleteRow {
            table,
            id,
            endpoint,
            json,
        },
    };
    Ok(command)
}

/// Maps one transport failure into the CLI envelope error.
///
/// `DAEMON.NOT_RUNNING` uses `run <app> daemon start` from this application's
/// name. Transport does not carry that string. This mapping has no operation
/// context; [`execute`] adds reconciliation guidance for uncertain cron mutations.
#[must_use]
pub fn map_transport(error: &TransportError) -> OpError {
    let code = error.code();
    let (endpoint, cause) = (error.subject(), error.detail());
    let action = if code == sc_transport::CODE_DAEMON_NOT_RUNNING {
        Some(format!("run {APP_NAME} daemon start"))
    } else {
        None
    };
    OpError::from_transport_strings(code, &endpoint, &cause, action.as_deref())
}

/// Runs a report-only command. `DaemonStart` is rejected here so the process
/// image is replaced only by [`exec_daemon`].
///
/// # Errors
///
/// The returned status is non-zero when the command fails. The string is the
/// JSON envelope when `--json` is set.
pub async fn execute(command: Command) -> (ExitCode, String) {
    execute_inner(command, post_widget)
        .await
        .unwrap_or_else(|error| (ExitCode::from(1), config_error(&error)))
}

/// Runs a report-only command, printing configuration failures to stderr.
pub async fn run(command: Command) -> ExitCode {
    match execute_inner(command, post_widget).await {
        Ok((code, text)) => {
            if !text.is_empty() {
                println!("{text}");
            }
            code
        }
        Err(error) => {
            eprintln!("{}", config_error(&error));
            ExitCode::from(1)
        }
    }
}

fn config_error(error: &sc_config::ConfigError) -> String {
    api_types::agent_line(error.code(), error.cause(), error.recovery())
}

async fn execute_inner(
    command: Command,
    post: impl AsyncFnOnce(
        Option<&str>,
        &str,
        &WidgetBody,
        bool,
    ) -> Result<Reply, sc_config::ConfigError>,
) -> Result<(ExitCode, String), sc_config::ConfigError> {
    let (endpoint_flag, json, path, body) = match command {
        #[cfg(feature = "cron-commands")]
        Command::Cron {
            request,
            endpoint,
            json,
        } => {
            let parsed: sc_cron_commands::CronRequest = match serde_json::from_value(request) {
                Ok(parsed) => parsed,
                Err(_) => return Ok(usage_result("invalid versioned cron request")),
            };
            let path = match parsed.operation.verb() {
                api_types::CRON_START_VERB => api_types::CRON_START_PATH,
                api_types::CRON_END_VERB => api_types::CRON_END_PATH,
                _ => api_types::CRON_LIST_PATH,
            };
            (endpoint, json, path, WidgetBody::Cron(parsed))
        }
        Command::DaemonStart { .. } => {
            return Ok((
                ExitCode::from(1),
                String::from("daemon start is not a report-only command"),
            ));
        }
        Command::WidgetCreate {
            name,
            endpoint,
            json,
        } => {
            let Ok(name) = WidgetName::parse(&name) else {
                return Ok(usage_result("widget name is longer than 256 bytes"));
            };
            (
                endpoint,
                json,
                api_types::WIDGET_CREATE_PATH,
                WidgetBody::Create(CreateWidget { name }),
            )
        }
        Command::WidgetGet { id, endpoint, json } => {
            let Ok(id) = WidgetId::parse(&id) else {
                return Ok(usage_result(
                    "widget id must be 1-64 ascii letters, digits, hyphens, or underscores",
                ));
            };
            (
                endpoint,
                json,
                api_types::WIDGET_GET_PATH,
                WidgetBody::Get(GetWidget { id }),
            )
        }
        #[cfg(feature = "general-db")]
        Command::WidgetDelete { id, endpoint, json } => {
            let Ok(id) = WidgetId::parse(&id) else {
                return Ok(usage_result(
                    "widget id must be 1-64 ascii letters, digits, hyphens, or underscores",
                ));
            };
            (
                endpoint,
                json,
                api_types::WIDGET_DELETE_PATH,
                WidgetBody::Delete(DeleteWidget { id }),
            )
        }
        #[cfg(feature = "general-db")]
        Command::DeleteRow {
            table,
            id,
            endpoint,
            json,
        } => (
            endpoint,
            json,
            api_types::DELETE_ROW_PATH,
            WidgetBody::DeleteRow(DeleteRow { table, id }),
        ),
    };
    match post(endpoint_flag.as_deref(), path, &body, json).await? {
        Reply::Value(value) => {
            let failed = value.get("ok").and_then(Value::as_bool) != Some(true);
            let text = if json {
                serde_json::to_string(&value).unwrap_or_else(|_| "{}".to_owned())
            } else {
                String::new()
            };
            let code = if failed {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            };
            Ok((code, text))
        }
        Reply::Report(code, text) => Ok((code, text)),
    }
}

const CRON_UNCERTAIN_RECOVERY: &str = "Completion is unknown. Do not replay this mutation. Use a separately authorized cron.list request and application persistence evidence to reconcile the schedule name and generation before deciding what to do next.";

fn transport_report(error: &TransportError, path: &str, json: bool) -> (ExitCode, String) {
    let uncertain = matches!(path, api_types::CRON_START_PATH | api_types::CRON_END_PATH)
        && matches!(
            error,
            TransportError::TimedOut { .. }
                | TransportError::Request { .. }
                | TransportError::ResponseDecode { .. }
        );
    let mapped = if uncertain {
        map_transport(error).with_suggestion(CRON_UNCERTAIN_RECOVERY)
    } else {
        map_transport(error)
    };
    let text = if json {
        let envelope: Envelope<Value> = Envelope::failure(mapped);
        serde_json::to_string(&envelope).unwrap_or_else(|_| "{}".to_owned())
    } else if uncertain {
        format!("{mapped} — {CRON_UNCERTAIN_RECOVERY}")
    } else {
        error.to_string()
    };
    (ExitCode::from(1), text)
}

/// Example choice: the daemon binary is `{app}-daemon` beside this executable.
#[must_use]
pub fn daemon_binary() -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let parent = current.parent()?;
    Some(parent.join(format!("{APP_NAME}-daemon")))
}

/// Text a failed `daemon start` writes. Stdout is empty unless `--json` is set.
#[derive(Debug, Clone, PartialEq)]
pub struct DaemonStartReport {
    /// Process status. Failed exec is 1. A Windows wait that exits 0 is 0.
    pub code: ExitCode,
    /// Coded stderr line, without a trailing newline.
    pub stderr: String,
    /// JSON envelope when `--json` is set. Empty otherwise.
    pub stdout: String,
}

/// Replaces this process with the daemon binary.
///
/// A missing sibling binary, or any exec that returns, sets
/// [`DaemonStartReport::stderr`] to a [`CODE_DAEMON_EXEC`] line. `json` also
/// fills [`DaemonStartReport::stdout`] with the failure envelope
/// `{version, ok, data, error}`. The caller writes those strings.
pub fn exec_daemon(json: bool) -> DaemonStartReport {
    let path = match prepare_daemon_path() {
        Ok(path) => path,
        Err(error) => return error.report(json),
    };
    let mut command = std::process::Command::new(&path);
    #[cfg(unix)]
    {
        #[cfg(unix)]
        use std::os::unix::process::CommandExt;
        let io_error = command.exec();
        DaemonExecError::io(&path, &io_error).report(json)
    }
    #[cfg(not(unix))]
    {
        match command.status() {
            Ok(status) if status.success() => DaemonStartReport {
                code: ExitCode::SUCCESS,
                stderr: String::new(),
                stdout: String::new(),
            },
            Ok(status) => DaemonExecError::status(&path, &status).report(json),
            Err(error) => DaemonExecError::io(&path, &error).report(json),
        }
    }
}

/// Coded failure when `daemon start` does not replace this process.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DaemonExecError {
    code: &'static str,
    cause: String,
    recovery: &'static str,
    path: String,
}

impl fmt::Display for DaemonExecError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&api_types::agent_line(self.code, &self.cause, self.recovery))
    }
}

impl DaemonExecError {
    fn unresolved() -> Self {
        Self {
            code: CODE_DAEMON_EXEC,
            cause: "could not locate this executable or its directory".to_owned(),
            recovery: DAEMON_EXEC_RECOVERY,
            path: String::new(),
        }
    }

    fn missing(path: &Path) -> Self {
        Self {
            code: CODE_DAEMON_EXEC,
            cause: format!("daemon binary {} is missing", path.display()),
            recovery: DAEMON_EXEC_RECOVERY,
            path: path.display().to_string(),
        }
    }

    fn io(path: &Path, error: &std::io::Error) -> Self {
        Self {
            code: CODE_DAEMON_EXEC,
            cause: format!("could not exec {}: {error}", path.display()),
            recovery: DAEMON_EXEC_RECOVERY,
            path: path.display().to_string(),
        }
    }

    #[cfg(not(unix))]
    fn status(path: &Path, status: &std::process::ExitStatus) -> Self {
        Self {
            code: CODE_DAEMON_EXEC,
            cause: format!("daemon binary {} exited {status}", path.display()),
            recovery: DAEMON_EXEC_RECOVERY,
            path: path.display().to_string(),
        }
    }

    fn report(&self, json: bool) -> DaemonStartReport {
        let stderr = self.to_string();
        let stdout = if json {
            self.envelope_json()
        } else {
            String::new()
        };
        DaemonStartReport {
            code: ExitCode::from(1),
            stderr,
            stdout,
        }
    }

    fn envelope_json(&self) -> String {
        let operation = exec_operation(self);
        let envelope: Envelope<Value> = Envelope::failure(operation);
        serde_json::to_string(&envelope).unwrap_or_else(|_| "{}".to_owned())
    }
}

fn prepare_daemon_path() -> Result<PathBuf, DaemonExecError> {
    let Some(path) = daemon_binary() else {
        return Err(DaemonExecError::unresolved());
    };
    if path.is_file() {
        Ok(path)
    } else {
        Err(DaemonExecError::missing(&path))
    }
}

fn exec_operation(error: &DaemonExecError) -> OpError {
    let path = if error.path.is_empty() {
        None
    } else {
        Some(error.path.as_str())
    };
    OpError::from_code(ErrorKind::Unavailable, error.code, DAEMON_EXEC_MESSAGE)
        .with_details(serde_json::json!({"path": path, "cause": error.cause}))
        .with_suggestion(error.recovery)
}

#[derive(Serialize)]
#[serde(untagged)]
enum WidgetBody {
    #[cfg(feature = "cron-commands")]
    Cron(sc_cron_commands::CronRequest),
    Create(CreateWidget),
    Get(GetWidget),
    #[cfg(feature = "general-db")]
    Delete(DeleteWidget),
    #[cfg(feature = "general-db")]
    DeleteRow(DeleteRow),
}

fn usage_result(cause: &str) -> (ExitCode, String) {
    (ExitCode::from(2), ParseError::usage(cause).to_string())
}

enum Reply {
    Value(Value),
    Report(ExitCode, String),
}

async fn post_widget(
    endpoint_flag: Option<&str>,
    path: &str,
    body: &WidgetBody,
    json: bool,
) -> Result<Reply, sc_config::ConfigError> {
    let result = async {
        let endpoint = resolve(endpoint_flag)?;
        let client = Client::new(endpoint)?.with_header("x-request-id", &correlation_id())?;
        client
            .post(path, body)
            .await
            .map_err(RequestError::Transport)
    }
    .await;
    match result {
        Ok(value) => Ok(Reply::Value(value)),
        Err(RequestError::Transport(error)) => {
            let (code, text) = transport_report(&error, path, json);
            Ok(Reply::Report(code, text))
        }
        Err(RequestError::Config(error)) => Err(error),
    }
}

fn correlation_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let tick = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("cli-{tick}")
}

enum RequestError {
    Transport(TransportError),
    Config(sc_config::ConfigError),
}

impl From<TransportError> for RequestError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}

fn resolve(endpoint_flag: Option<&str>) -> Result<Endpoint, RequestError> {
    let app = sc_transport::AppName::new(APP_NAME)?;
    let transport = load_transport().map_err(RequestError::Config)?;
    let flag = endpoint_flag.map(OsStr::new);
    sc_transport::resolve_endpoint_from_env(&app, flag, &transport).map_err(RequestError::Transport)
}

fn load_transport() -> Result<TransportConfig, sc_config::ConfigError> {
    let Ok(config_name) = sc_config::AppName::new(APP_NAME) else {
        return Ok(TransportConfig::default());
    };
    match sc_config::load::<CliConfig>(config_name) {
        Ok(config) => Ok(config.transport),
        Err(sc_config::ConfigError::MissingDefault { .. }) => Ok(TransportConfig::default()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[path = "../tests/support/report_only.rs"]
mod report_only_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "cron-commands")]
    fn cron_timeout_request(verb: &str) -> Value {
        let request = match verb {
            "cron.start" => serde_json::json!({"name":"daily", "cron":"0 * * * *",
                "timeout_ms":1000, "target":{"kind":"rust"}, "payload":null,
                "environment":{"dotenv":[], "variables":{}}}),
            "cron.end" => serde_json::json!({"name":"daily", "generation":1, "reason":"test"}),
            _ => serde_json::json!({"state":"active", "limit":10, "cursor":null}),
        };
        serde_json::json!({"version":"1", "command":verb, "request":request})
    }

    #[cfg(feature = "cron-commands")]
    #[tokio::test(start_paused = true)]
    async fn uncertain_cron_mutations_reconcile_in_human_and_json_outputs() {
        use tokio::io::AsyncReadExt;
        let cases = [
            ("cron.start", false),
            ("cron.start", true),
            ("cron.end", false),
            ("cron.end", true),
            ("cron.list", false),
        ];
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("bind");
        let address = listener.local_addr().expect("address");
        // Prevent Tokio from auto-advancing while network I/O is in flight.
        let (guard_started_tx, guard_started_rx) = tokio::sync::oneshot::channel();
        let (guard_release_tx, guard_release_rx) = std::sync::mpsc::channel();
        let clock_guard = tokio::task::spawn_blocking(move || {
            let _ = guard_started_tx.send(());
            let _ = guard_release_rx.recv();
        });
        guard_started_rx.await.expect("clock guard started");
        let (entered_tx, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
        let server = tokio::spawn(async move {
            let mut streams = Vec::new();
            for _ in 0..cases.len() {
                let (mut stream, _) = listener.accept().await.expect("accept");
                let mut bytes = [0_u8; 1024];
                assert!(stream.read(&mut bytes).await.expect("request read") > 0);
                entered_tx.send(()).expect("request observed");
                streams.push(stream);
            }
            std::future::pending::<()>().await;
            drop(streams);
        });
        let mut reports = Vec::new();
        for (verb, json) in cases {
            let request = tokio::spawn(execute(Command::Cron {
                request: cron_timeout_request(verb),
                endpoint: Some(format!("tcp:{address}")),
                json,
            }));
            entered_rx.recv().await.expect("server received request");
            tokio::time::advance(std::time::Duration::from_secs(2)).await;
            reports.push(request.await.expect("command task"));
        }
        guard_release_tx.send(()).expect("release clock guard");
        clock_guard.await.expect("clock guard completed");
        server.abort();
        assert!(server.await.expect_err("aborted server").is_cancelled());
        for ((verb, json), (code, text)) in cases.into_iter().zip(reports) {
            assert_eq!(code, ExitCode::from(1));
            if verb == "cron.list" {
                assert!(text.contains("TRANSPORT.TIMED_OUT"), "{text}");
                assert!(text.contains("Retry the call"), "{text}");
                assert!(!text.contains("Completion is unknown"));
                continue;
            }
            if json {
                let envelope: Value = serde_json::from_str(&text).expect("envelope");
                assert_eq!(envelope["version"], "1");
                assert_eq!(envelope["ok"], false);
                assert_eq!(envelope["error"]["code"], "TRANSPORT.TIMED_OUT");
                assert_eq!(
                    envelope["error"]["details"]["endpoint"],
                    format!("tcp:{address}")
                );
                assert!(
                    !envelope["error"]["details"]["cause"]
                        .as_str()
                        .expect("cause")
                        .is_empty()
                );
                assert_eq!(
                    envelope["error"]["suggested_action"],
                    CRON_UNCERTAIN_RECOVERY
                );
            } else {
                assert!(text.contains("TRANSPORT.TIMED_OUT"), "{text}");
                assert!(text.contains(&address.to_string()), "{text}");
            }
            assert!(text.contains("Completion is unknown"), "{text}");
            assert!(text.contains("Do not replay"), "{text}");
            assert!(text.contains("separately authorized cron.list"), "{text}");
            assert!(!text.contains("Retry the call"), "{text}");
        }
    }

    #[test]
    fn unknown_flag_uses_the_usage_code() {
        let err = parse(&["--nope".into()]).expect_err("flag");
        assert_eq!(err.code, CODE_USAGE);
        assert_eq!(err.exit_code, 2);
        let text = err.to_string();
        assert!(text.starts_with("CLI.USAGE "));
        assert!(text.contains('—'));
    }

    #[test]
    fn daemon_start_records_json() {
        let plain = parse(&["daemon".into(), "start".into()]).expect("parse");
        assert_eq!(plain, Command::DaemonStart { json: false });
        let json = parse(&["--json".into(), "daemon".into(), "start".into()]).expect("json");
        assert_eq!(json, Command::DaemonStart { json: true });
    }

    #[test]
    fn missing_sibling_daemon_is_coded() {
        let path = PathBuf::from(format!("{APP_NAME}-daemon"));
        let error = DaemonExecError::missing(&path);
        let report = error.report(true);
        assert_eq!(report.code, ExitCode::from(1));
        assert!(report.stderr.starts_with(&format!("{CODE_DAEMON_EXEC} ")));
        assert!(report.stderr.contains('—'));
        assert!(report.stderr.contains(DAEMON_EXEC_RECOVERY));
        assert!(report.stderr.contains(&path.display().to_string()));
        let body: Value = serde_json::from_str(&report.stdout).expect("envelope");
        assert_eq!(body["ok"], false);
        assert!(body["data"].is_null());
        assert_eq!(body["version"], "1");
        assert_eq!(body["error"]["code"], CODE_DAEMON_EXEC);
        assert_eq!(body["error"]["kind"], "unavailable");
        assert_eq!(body["error"]["message"], DAEMON_EXEC_MESSAGE);
        assert_eq!(body["error"]["suggested_action"], DAEMON_EXEC_RECOVERY);
        assert_eq!(body["error"]["details"]["path"], path.display().to_string());
        let plain = DaemonExecError::missing(&path).report(false);
        assert!(plain.stdout.is_empty());
        assert_eq!(plain.stderr, report.stderr);
    }

    #[test]
    fn unresolved_daemon_path_has_null_path() {
        let report = DaemonExecError::unresolved().report(true);
        let body: Value = serde_json::from_str(&report.stdout).expect("envelope");
        assert!(body["error"]["details"]["path"].is_null());
        assert!(report.stderr.contains("could not locate this executable"));
    }

    #[test]
    fn this_process_has_no_sibling_daemon() {
        let error = prepare_daemon_path().expect_err("sibling daemon");
        assert_eq!(error.code, CODE_DAEMON_EXEC);
        assert!(error.cause.contains("is missing"));
    }

    #[cfg(not(feature = "general-db"))]
    #[test]
    fn general_db_off_omits_delete_commands() {
        let row = parse(&[
            "delete".into(),
            "row".into(),
            "widgets".into(),
            "widget-1".into(),
        ]);
        assert!(row.is_err(), "delete row is registered with general-db off");
        let widget = parse(&[
            "widget".into(),
            "delete".into(),
            "--id".into(),
            "widget-1".into(),
        ]);
        assert!(
            widget.is_err(),
            "widget delete is registered with general-db off"
        );
    }

    #[test]
    fn exec_io_error_names_the_path() {
        let path = PathBuf::from("missing-daemon");
        let io_error =
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "permission denied");
        let report = DaemonExecError::io(&path, &io_error).report(false);
        assert!(report.stderr.contains("permission denied"));
        assert!(report.stderr.contains("missing-daemon"));
        assert!(report.stdout.is_empty());
    }
}
