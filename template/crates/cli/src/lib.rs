//! Report-only CLI. `daemon start` is the one command that execs the daemon.

#[cfg(feature = "scripts")]
pub mod scripts {
    include!("scripts.rs");
}

use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

use api_types::{CreateWidget, GetWidget};
#[cfg(feature = "general-db")]
use api_types::{DeleteRow, DeleteWidget};
use clap::{CommandFactory, Parser, Subcommand};
use sc_command::Envelope;
use sc_transport::{Client, Endpoint, TransportConfig, TransportError};
use serde_json::Value;

mod codes;

/// Generated application name. cargo-generate fills this from `--name`.
pub const APP_NAME: &str = "{{project-name}}";

/// Stable code for argv that does not match a command.
pub const CODE_USAGE: &str = "CLI.USAGE";

/// Stable code when `daemon start` cannot exec the sibling daemon binary.
pub const CODE_DAEMON_EXEC: &str = "DAEMON.EXEC_FAILED";

/// Recovery line for [`CODE_DAEMON_EXEC`].
const DAEMON_EXEC_RECOVERY: &str = "build the sibling daemon binary and run daemon start again";

/// Parsed argv, excluding the program name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Exec the daemon binary. Report-only commands never produce this.
    DaemonStart {
        /// `--json` was present.
        json: bool,
    },
    /// A report-only operation.
    Op(Operation),
}

/// An HTTP operation prepared from its typed command-line arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    path: String,
    body: Value,
    endpoint: Option<String>,
    json: bool,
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
        formatter.write_str(&api_types::agent_line(
            self.code,
            &self.cause,
            self.recovery,
        ))
    }
}

impl ParseError {
    /// The request validation envelope for `--json`. Usage and help remain text.
    #[must_use]
    pub fn input_envelope(&self) -> Option<Envelope<Value>> {
        (self.code == sc_command::codes::INPUT_INVALID.wire())
            .then(|| Envelope::from(Err::<Value, _>(api_types::input_error(&self.cause))))
    }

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
        if err.kind() == clap::error::ErrorKind::ValueValidation {
            let cause = std::error::Error::source(&err)
                .map(ToString::to_string)
                .unwrap_or_else(|| err.to_string());
            return Self {
                code: sc_command::codes::INPUT_INVALID.wire(),
                ..Self::usage(cause)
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
    #[cfg(feature = "scripts")]
    Script {
        #[command(subcommand)]
        action: scripts::ScriptAction,
    },
    /// Daemon process commands.
    Daemon {
        #[command(subcommand)]
        action: DaemonAction,
    },
    /// Widget commands.
    #[command(name = word(api_types::WIDGET_CREATE, true))]
    Widget {
        #[command(subcommand)]
        action: WidgetAction,
    },
    /// General database commands. Absent when the feature is off.
    #[cfg(feature = "general-db")]
    #[command(name = word(api_types::DELETE_ROW, true))]
    Delete {
        #[command(subcommand)]
        action: DeleteAction,
    },
    /// Cron schedule commands.
    #[cfg(feature = "cron")]
    #[command(name = word(api_types::CRON_ADD, true))]
    Cron {
        #[command(subcommand)]
        action: CronAction,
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
    #[command(name = word(api_types::WIDGET_CREATE, false))]
    Create(CreateWidget),
    /// Get one widget by id.
    #[command(name = word(api_types::WIDGET_GET, false))]
    Get(GetWidget),
    /// Delete one widget.
    #[cfg(feature = "general-db")]
    #[command(name = word(api_types::WIDGET_DELETE, false))]
    Delete(DeleteWidget),
}

#[cfg(feature = "general-db")]
#[derive(Subcommand, Debug)]
enum DeleteAction {
    /// Delete one row by table and id.
    #[command(name = word(api_types::DELETE_ROW, false))]
    Row(DeleteRow),
}

#[cfg(feature = "cron")]
#[derive(Subcommand, Debug)]
enum CronAction {
    /// Add a schedule.
    #[command(name = word(api_types::CRON_ADD, false))]
    Add(Box<api_types::CronAdd>),
    /// List schedules.
    #[command(name = word(api_types::CRON_LIST, false))]
    List(api_types::CronList),
    /// Remove one schedule by id.
    #[command(name = word(api_types::CRON_REMOVE, false))]
    Remove(api_types::CronId),
    /// Enable one schedule by id.
    #[command(name = word(api_types::CRON_ENABLE, false))]
    Enable(api_types::CronId),
    /// Disable one schedule by id.
    #[command(name = word(api_types::CRON_DISABLE, false))]
    Disable(api_types::CronId),
    /// Trigger one schedule by id.
    #[command(name = word(api_types::CRON_TRIGGER, false))]
    Trigger(api_types::CronId),
}

fn word(name: sc_command::OpName, group: bool) -> &'static str {
    let name = name.as_str();
    name.split_once('.')
        .map_or(name, |(first, rest)| if group { first } else { rest })
}

/// Builds the CLI command tree without parsing process arguments.
#[must_use]
pub fn command() -> clap::Command {
    CliArgs::command()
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
    let (op, body) = match parsed.command {
        #[cfg(feature = "scripts")]
        CliCommand::Script { action } => action.request(),
        CliCommand::Daemon {
            action: DaemonAction::Start,
        } => {
            return Ok(Command::DaemonStart { json: parsed.json });
        }
        CliCommand::Widget { action } => match action {
            WidgetAction::Create(request) => {
                (api_types::WIDGET_CREATE, serde_json::to_value(request))
            }
            WidgetAction::Get(request) => (api_types::WIDGET_GET, serde_json::to_value(request)),
            #[cfg(feature = "general-db")]
            WidgetAction::Delete(request) => {
                (api_types::WIDGET_DELETE, serde_json::to_value(request))
            }
        },
        #[cfg(feature = "general-db")]
        CliCommand::Delete {
            action: DeleteAction::Row(request),
        } => (api_types::DELETE_ROW, serde_json::to_value(request)),
        #[cfg(feature = "cron")]
        CliCommand::Cron { action } => match action {
            CronAction::Add(request) => (api_types::CRON_ADD, serde_json::to_value(request)),
            CronAction::List(request) => (api_types::CRON_LIST, serde_json::to_value(request)),
            CronAction::Remove(request) => (api_types::CRON_REMOVE, serde_json::to_value(request)),
            CronAction::Enable(request) => (api_types::CRON_ENABLE, serde_json::to_value(request)),
            CronAction::Disable(request) => {
                (api_types::CRON_DISABLE, serde_json::to_value(request))
            }
            CronAction::Trigger(request) => {
                (api_types::CRON_TRIGGER, serde_json::to_value(request))
            }
        },
    };
    Ok(Command::Op(Operation {
        path: sc_command::op_path(op.as_str())
            .ok_or_else(|| ParseError::usage("invalid operation name"))?,
        body: body.map_err(|error| ParseError::usage(error.to_string()))?,
        endpoint: parsed.endpoint,
        json: parsed.json,
    }))
}

/// Maps one transport failure into the CLI envelope error.
///
/// `DAEMON.NOT_RUNNING` uses `run <app> daemon start` from this application's
/// name. Transport does not carry that string. This mapping has no operation
/// context.
#[must_use]
pub fn map_transport(error: &sc_error::Error) -> sc_error::Error {
    let (endpoint, cause) = transport_fields(error);
    let action = if matches!(TransportError::of(error), Some(TransportError::DaemonNotRunning { .. })) {
        Some(format!("run {APP_NAME} daemon start"))
    } else {
        None
    };
    let message = if action.is_some() {
        "the daemon is not running".to_owned()
    } else {
        format!(
            "transport failure {} at {}: {cause}",
            error.code(),
            endpoint.as_deref().unwrap_or_default()
        )
    };
    let mut mapped = error
        .clone()
        .with_field("endpoint", endpoint)
        .with_field("cause", cause)
        .with_message(message);
    if let Some(action) = action {
        mapped = mapped.with_field("action", action.clone()).with_hint(action);
    }
    mapped
}

// REQ-RUN-0202/0203: both transport projections retain the same occurrence facts.
fn transport_fields(error: &sc_error::Error) -> (Option<String>, String) {
    let fields = error.fields();
    let text = |key| fields.details.iter().find_map(|(name, value)| {
        if *name == key && let sc_error::Field::Text(text) = value { Some(text.as_str()) } else { None }
    });
    let endpoint = text("name").or_else(|| text("source")).or_else(|| text("endpoint"))
        .map(str::to_owned).or_else(|| fields.details.iter().find_map(|(key, value)| {
            (*key == "status").then(|| format!("http {}", value.to_json()))
        }));
    let mut cause = text("detail").map(str::to_owned).unwrap_or_else(|| {
        std::error::Error::source(error).map(ToString::to_string)
            .unwrap_or_else(|| fields.message.to_string())
    });
    if let Some(preview) = text("body_preview").filter(|preview| !preview.is_empty()) {
        cause.push_str(": ");
        cause.push_str(preview);
    }
    (endpoint, cause)
}

/// Runs a report-only operation.
///
/// # Errors
///
/// The returned status is non-zero when the command fails. The string is the
/// JSON envelope when `--json` is set.
pub async fn execute(operation: Operation) -> (ExitCode, String) {
    execute_inner(operation, post_widget)
        .await
        .unwrap_or_else(|error| (ExitCode::from(1), config_error(&error)))
}

/// Runs a report-only command, printing configuration failures to stderr.
pub async fn run(operation: Operation) -> ExitCode {
    match execute_inner(operation, post_widget).await {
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

fn config_error(error: &sc_error::Error) -> String {
    api_types::agent_line(error.code().wire(), error, error.code().hint())
}

async fn execute_inner(
    Operation {
        path,
        body,
        endpoint,
        json,
    }: Operation,
    post: impl AsyncFnOnce(Option<&str>, &str, &Value, bool) -> Result<Reply, sc_error::Error>,
) -> Result<(ExitCode, String), sc_error::Error> {
    match post(endpoint.as_deref(), &path, &body, json).await? {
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

fn transport_report(error: &sc_error::Error, json: bool) -> (ExitCode, String) {
    let text = if json {
        let envelope: Envelope<Value> = Err(map_transport(error)).into();
        serde_json::to_string(&envelope).unwrap_or_else(|_| "{}".to_owned())
    } else {
        let (subject, detail) = transport_fields(error);
        let fact = match subject {
            Some(subject) => format!("{subject}: {detail}"),
            None => detail,
        };
        let line = format!("{}: {fact}", error.code());
        let recovery = error.fields().hints.join(" ");
        if recovery.is_empty() || line.contains(&recovery) { line } else { format!("{line}; {recovery}") }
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
    path: Option<String>,
}

impl fmt::Display for DaemonExecError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&api_types::agent_line(
            self.code,
            &self.cause,
            self.recovery,
        ))
    }
}

impl DaemonExecError {
    fn unresolved() -> Self {
        Self {
            code: CODE_DAEMON_EXEC,
            cause: "could not locate this executable or its directory".to_owned(),
            recovery: DAEMON_EXEC_RECOVERY,
            path: None,
        }
    }

    fn missing(path: &Path) -> Self {
        Self {
            code: CODE_DAEMON_EXEC,
            cause: format!("daemon binary {} is missing", path.display()),
            recovery: DAEMON_EXEC_RECOVERY,
            path: Some(path.display().to_string()),
        }
    }

    fn io(path: &Path, error: &std::io::Error) -> Self {
        Self {
            code: CODE_DAEMON_EXEC,
            cause: format!("could not exec {}: {error}", path.display()),
            recovery: DAEMON_EXEC_RECOVERY,
            path: Some(path.display().to_string()),
        }
    }

    #[cfg(not(unix))]
    fn status(path: &Path, status: &std::process::ExitStatus) -> Self {
        Self {
            code: CODE_DAEMON_EXEC,
            cause: format!("daemon binary {} exited {status}", path.display()),
            recovery: DAEMON_EXEC_RECOVERY,
            path: Some(path.display().to_string()),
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
        let envelope: Envelope<Value> = Err(operation).into();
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

fn exec_operation(error: &DaemonExecError) -> sc_error::Error {
    codes::daemon_exec_failed()
        .with_field("path", error.path.clone())
        .with_field("cause", error.cause.clone())
        .with_hint(error.recovery)
}

enum Reply {
    Value(Value),
    Report(ExitCode, String),
}

async fn post_widget(
    endpoint_flag: Option<&str>,
    path: &str,
    body: &Value,
    json: bool,
) -> Result<Reply, sc_error::Error> {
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
            let (code, text) = transport_report(&error, json);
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
    Transport(sc_error::Error),
    Config(sc_error::Error),
}

impl From<sc_error::Error> for RequestError {
    fn from(error: sc_error::Error) -> Self {
        Self::Transport(error)
    }
}

fn resolve(endpoint_flag: Option<&str>) -> Result<Endpoint, RequestError> {
    let app = sc_transport::AppName::new(APP_NAME)?;
    let transport = load_transport().map_err(RequestError::Config)?;
    let flag = endpoint_flag.map(OsStr::new);
    sc_transport::resolve_endpoint_from_env(&app, flag, &transport).map_err(RequestError::Transport)
}

fn load_transport() -> Result<TransportConfig, sc_error::Error> {
    let Ok(config_name) = sc_config::AppName::new(APP_NAME) else {
        return Ok(TransportConfig::default());
    };
    match sc_config::load::<CliConfig>(config_name) {
        Ok(config) => Ok(config.transport),
        Err(error) if error.code() == sc_config::codes::MISSING_DEFAULT => Ok(TransportConfig::default()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[path = "../tests/support/report_only.rs"]
mod report_only_tests;

#[cfg(test)]
mod tests {
    use super::*;

    // REQ-RUN-0202: shared Error's Display alone omits the stable code.
    #[test]
    fn plain_transport_report_keeps_code_input_detail_and_recovery() {
        let error = "invalid-endpoint".parse::<Endpoint>().expect_err("invalid endpoint");
        let (status, text) = transport_report(&error, false);
        assert_eq!(status, ExitCode::from(1));
        assert_eq!(text, "TRANSPORT.INVALID_ENDPOINT: invalid-endpoint: endpoint must start with uds: or tcp:; Use uds:<path> or tcp:<socket-addr>.");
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
        assert_eq!(body["error"]["class"], "UNAVAILABLE");
        assert_eq!(body["error"]["message"], codes::daemon_exec_failed().to_string());
        assert_eq!(body["error"]["hints"][0], DAEMON_EXEC_RECOVERY);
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

#[cfg(test)]
mod operation_tests {
    use super::*;

    #[test]
    fn every_name_constant_has_a_command() {
        let command = command();
        let names = [
            #[cfg(feature = "scripts")]
            api_types::scripts::SCRIPT_MONTY_EXAMPLE,
            #[cfg(all(feature = "scripts", feature = "python"))]
            api_types::scripts::SCRIPT_PYTHON_EXAMPLE,
            api_types::WIDGET_CREATE,
            api_types::WIDGET_GET,
            #[cfg(feature = "general-db")]
            api_types::WIDGET_DELETE,
            #[cfg(feature = "general-db")]
            api_types::DELETE_ROW,
            #[cfg(feature = "cron")]
            api_types::CRON_ADD,
            #[cfg(feature = "cron")]
            api_types::CRON_LIST,
            #[cfg(feature = "cron")]
            api_types::CRON_REMOVE,
            #[cfg(feature = "cron")]
            api_types::CRON_ENABLE,
            #[cfg(feature = "cron")]
            api_types::CRON_DISABLE,
            #[cfg(feature = "cron")]
            api_types::CRON_TRIGGER,
        ];
        let actual: std::collections::BTreeSet<_> = command
            .get_subcommands()
            .filter(|group| group.get_name() != "daemon")
            .flat_map(|group| {
                group
                    .get_subcommands()
                    .map(move |leaf| format!("{}.{}", group.get_name(), leaf.get_name()))
            })
            .collect();
        assert_eq!(
            actual,
            names
                .map(|name| name.as_str().to_owned())
                .into_iter()
                .collect()
        );
    }

    #[cfg(feature = "cron")]
    #[test]
    fn cron_add_parses_json_flags() {
        let args = [
            "cron",
            "add",
            "--name",
            "test",
            "--cron",
            "0 * * * * *",
            "--kind",
            "monty",
            "--spec-json",
            r#"{"source":"[]"}"#,
        ];
        let parsed = parse(&args.map(String::from)).expect("cron command");
        let Command::Op(Operation { path, body, .. }) = parsed else {
            panic!("expected cron command")
        };
        assert_eq!(
            path,
            sc_command::op_path(api_types::CRON_ADD.as_str()).unwrap()
        );
        assert_eq!(body["job"]["spec"], serde_json::json!({"source": "[]"}));
        assert_eq!(
            body["job"]["timeout"],
            serde_json::json!({"secs": 60, "nanos": 0})
        );
        assert_eq!(body["input"], serde_json::json!({}));
    }

    #[test]
    fn help_openapi_mcp_descriptions_equal() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api");
        let openapi: Value = serde_json::from_slice(
            &std::fs::read(root.join("openapi.json")).expect("run just api-bless"),
        )
        .expect("OpenAPI");
        let command = command();
        let group = command
            .find_subcommand(word(api_types::WIDGET_CREATE, true))
            .expect("group");
        let create = group
            .find_subcommand(word(api_types::WIDGET_CREATE, false))
            .expect("create");
        let name = create
            .get_arguments()
            .find(|arg| arg.get_long() == Some("name"))
            .expect("name flag");
        let help = name
            .get_long_help()
            .or_else(|| name.get_help())
            .expect("name description")
            .to_string();
        let description =
            openapi["components"]["schemas"]["CreateWidget"]["properties"]["name"]["description"]
                .as_str()
                .expect("OpenAPI name description");
        assert_eq!(
            help.split_whitespace().collect::<Vec<_>>(),
            description.split_whitespace().collect::<Vec<_>>()
        );
        let tools = root.join("mcp-tools.json");
        if tools.exists() {
            let tools: Vec<Value> =
                serde_json::from_slice(&std::fs::read(tools).expect("tools")).expect("MCP tools");
            let create = tools
                .iter()
                .find(|tool| tool["name"] == sc_command::tool_name(&api_types::WIDGET_CREATE))
                .expect("create tool");
            assert_eq!(
                create["inputSchema"]["properties"]["name"]["description"],
                description
            );
        }
    }
}
