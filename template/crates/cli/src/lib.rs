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
    /// Clap rendered help or version text.
    Help { text: String, exit_code: u8 },
}

/// An HTTP operation prepared from its typed command-line arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    path: String,
    body: Value,
    endpoint: Option<String>,
    json: bool,
    follow: bool,
}

sc_error::error_codes! {
    classes {
        USAGE = "The invocation violates the tool's usage contract.",
        INVALID_INPUT = "The command line contains an invalid value.",
    }
    pub enum ParseError;

    UNKNOWN_COMMAND wire "CLI.USAGE"
        => USAGE, Error, "invalid command line", "run with --help";
    INVALID_ARGUMENT wire "INPUT.INVALID"
        => INVALID_INPUT, Error, "invalid argument", "correct the invalid argument";
}

impl ParseError {
    fn from_clap(err: clap::Error) -> Result<Command, sc_error::Error> {
        if matches!(
            err.kind(),
            clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
        ) {
            let exit_code = u8::try_from(err.exit_code()).unwrap_or(0);
            return Ok(Command::Help {
                text: err.to_string(),
                exit_code,
            });
        }
        let cause = if err.kind() == clap::error::ErrorKind::ValueValidation {
            std::error::Error::source(&err)
                .map(ToString::to_string)
                .unwrap_or_else(|| err.to_string())
        } else {
            err.to_string()
                .lines()
                .find(|line| !line.is_empty())
                .unwrap_or("invalid arguments")
                .to_owned()
        };
        let (base, hint): (sc_error::Error, &str) =
            if err.kind() == clap::error::ErrorKind::ValueValidation {
                (
                    ParseError::InvalidArgument {}.into(),
                    "correct the invalid argument",
                )
            } else {
                (ParseError::UnknownCommand {}.into(), "run with --help")
            };
        let error = base.with_message(cause).with_hint(hint);
        Err(error)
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
    {% if ai %}
    /// AI session commands.
    #[cfg(feature = "ai")]
    #[command(name = word(api_types::ai::AI_CREATE, true))]
    Ai {
        #[command(subcommand)]
        action: AiAction,
    },
    /// Run the generated daemon's registered diagnostic checks.
    #[cfg(feature = "ai")]
    Doctor(api_types::ai::DoctorRequest),
    {% endif %}
}

{% if ai %}
#[cfg(feature = "ai")]
#[derive(Subcommand, Debug)]
enum AiAction {
    /// Create a session.
    Create(api_types::ai::CreateRequest),
    /// Send a message to a session.
    Send(api_types::ai::SendRequest),
    /// Stop a session.
    Stop(api_types::ai::SessionRequest),
    /// Approve or decline a pending action.
    Decide(api_types::ai::DecideRequest),
    /// List configured profiles.
    Profiles,
    /// Read session events after a cursor.
    EventsAfter {
        #[command(flatten)]
        request: api_types::ai::EventsAfterRequest,
        #[arg(long)]
        follow: bool,
    },
}
{% endif %}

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
/// Returns an `sc_error::Error` when the arguments do not match a command.
pub fn parse(args: &[String]) -> Result<Command, sc_error::Error> {
    let parsed = match CliArgs::try_parse_from(
        std::iter::once(APP_NAME.to_owned()).chain(args.iter().cloned()),
    ) {
        Ok(parsed) => parsed,
        Err(error) => return ParseError::from_clap(error),
    };
    let follow = std::cell::Cell::new(false);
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
        {% if ai %}
        #[cfg(feature = "ai")]
        CliCommand::Ai { action } => match action {
            AiAction::Create(request) => (api_types::ai::AI_CREATE, serde_json::to_value(request)),
            AiAction::Send(request) => (api_types::ai::AI_SEND, serde_json::to_value(request)),
            AiAction::Stop(request) => (api_types::ai::AI_STOP, serde_json::to_value(request)),
            AiAction::Decide(request) => (api_types::ai::AI_DECIDE, serde_json::to_value(request)),
            AiAction::Profiles => (api_types::ai::AI_PROFILES, Ok(Value::Null)),
            AiAction::EventsAfter { request, follow: should_follow } => {
                follow.set(should_follow);
                (api_types::ai::AI_EVENTS_AFTER, serde_json::to_value(request))
            }
        },
        #[cfg(feature = "ai")]
        CliCommand::Doctor(request) => {
            (api_types::ai::SYSTEM_DOCTOR, serde_json::to_value(request))
        }
        {% endif %}
    };
    Ok(Command::Op(Operation {
        path: sc_command::op_path(op.as_str()).ok_or_else(|| {
            let error: sc_error::Error = ParseError::UnknownCommand {}.into();
            error.with_message("invalid operation name")
        })?,
        body: body.map_err(|serde_error| {
            let error: sc_error::Error = ParseError::UnknownCommand {}.into();
            error.with_message(serde_error.to_string())
        })?,
        endpoint: parsed.endpoint,
        json: parsed.json,
        follow: follow.get(),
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
    let action = if matches!(
        TransportError::of(error),
        Some(TransportError::DaemonNotRunning { .. })
    ) {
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
        mapped = mapped
            .with_field("action", action.clone())
            .with_hint(action);
    }
    mapped
}

// REQ-RUN-0202/0203: both transport projections retain the same occurrence facts.
fn transport_fields(error: &sc_error::Error) -> (Option<String>, String) {
    let fields = error.fields();
    let text = |key| {
        fields.details.iter().find_map(|(name, value)| {
            if *name == key
                && let sc_error::Field::Text(text) = value
            {
                Some(text.as_str())
            } else {
                None
            }
        })
    };
    let endpoint = text("name")
        .or_else(|| text("source"))
        .or_else(|| text("endpoint"))
        .map(str::to_owned)
        .or_else(|| {
            fields.details.iter().find_map(|(key, value)| {
                (*key == "status").then(|| format!("http {}", value.to_json()))
            })
        });
    let mut cause = text("detail").map(str::to_owned).unwrap_or_else(|| {
        std::error::Error::source(error)
            .map(ToString::to_string)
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
/// The returned status is non-zero when the command fails. An operation's
/// returned string is its JSON envelope when `--json` is set. Configuration
/// failures are reported to stderr and return an empty string.
pub async fn execute(operation: Operation) -> (ExitCode, String) {
    let json = operation.json;
    {% if ai %}
    #[cfg(feature = "ai")]
    if operation.follow {
        let mut output = Vec::new();
        return match follow_operation(&operation, &mut output).await {
            Ok(code) => (code, String::from_utf8_lossy(&output).into_owned()),
            Err(error) => (sc_error_cli::report_exit(&error, json, sc_error_cli::DEFAULT_EXIT), String::new()),
        };
    }
    {% endif %}
    execute_inner(operation, post_widget)
        .await
        .unwrap_or_else(|error| {
            (
                sc_error_cli::report_exit(&error, json, sc_error_cli::DEFAULT_EXIT),
                String::new(),
            )
        })
}

/// Runs a report-only command, printing configuration failures to stderr.
pub async fn run(operation: Operation) -> ExitCode {
    let json = operation.json;
    {% if ai %}
    #[cfg(feature = "ai")]
    if operation.follow {
        return match follow_operation(&operation, &mut std::io::stdout()).await {
            Ok(code) => code,
            Err(error) => sc_error_cli::report_exit(&error, json, sc_error_cli::DEFAULT_EXIT),
        };
    }
    {% endif %}
    match execute_inner(operation, post_widget).await {
        Ok((code, text)) => {
            if !text.is_empty() {
                println!("{text}");
            }
            code
        }
        Err(error) => sc_error_cli::report_exit(&error, json, sc_error_cli::DEFAULT_EXIT),
    }
}

async fn execute_inner(
    Operation {
        path,
        body,
        endpoint,
        json,
        follow,
    }: Operation,
    mut post: impl AsyncFnMut(Option<&str>, &str, &Value, bool) -> Result<Reply, sc_error::Error>,
) -> Result<(ExitCode, String), sc_error::Error> {
    if follow {
        return Err(sc_error::Error::from(ParseError::UnknownCommand {}).with_message("AI following requires streaming command execution"));
    }
    match post(endpoint.as_deref(), &path, &body, json).await? {
        Reply::Value(value) => {
            let failed = value.get("ok").and_then(Value::as_bool) != Some(true);
            let text = if json {
                serde_json::to_string(&value).unwrap_or_else(|_| "{}".to_owned())
            } else {
                String::new()
            };
            let code = if failed {
                let class = value
                    .get("error")
                    .and_then(|error| error.get("class"))
                    .and_then(Value::as_str);
                ExitCode::from(class.map_or(1, |class| {
                    sc_error_cli::exit_code_for_class(class, sc_error_cli::DEFAULT_EXIT)
                }))
            } else {
                ExitCode::SUCCESS
            };
            Ok((code, text))
        }
        Reply::Report(code, text) => Ok((code, text)),
    }
}

{% if ai %}
#[cfg(feature = "ai")]
async fn follow_operation(operation: &Operation, output: &mut impl std::io::Write) -> Result<ExitCode, sc_error::Error> {
    let endpoint = resolve(operation.endpoint.as_deref()).map_err(|error| match error {
        RequestError::Transport(error) => map_transport(&error),
        RequestError::Config(error) => error,
    })?;
    let client = Client::new(endpoint)
        .and_then(|client| client.with_header("x-request-id", &correlation_id()))
        .map_err(|error| map_transport(&error))?;
    let session = operation.body.get("session_id").and_then(Value::as_i64)
        .ok_or_else(codes::follow_failed)?;
    let cursor = operation.body.get("cursor").and_then(Value::as_u64).unwrap_or(0);
    let path = format!("/ai/sessions/{session}/events?cursor={cursor}");
    let lines = client.get_lines(&path).await.map_err(|error| map_transport(&error))?;
    follow_events(lines, cursor, output).await
}

#[cfg(feature = "ai")]
#[derive(Default)]
struct EventFrame { name: String, id: String, data: String, has_data: bool }

#[cfg(feature = "ai")]
impl EventFrame {
    fn push(&mut self, line: &str) -> Result<(), sc_error::Error> {
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => self.name = value.into(),
            "id" => self.id = value.into(),
            "data" => {
                if self.data.len().saturating_add(value.len()).saturating_add(1) > 1024 * 1024 {
                    return Err(codes::follow_failed().with_source(std::io::Error::new(std::io::ErrorKind::InvalidData, "SSE event exceeds 1 MiB")));
                }
                if self.has_data { self.data.push('\n'); }
                self.has_data = true;
                self.data.push_str(value);
            }
            _ => {}, // SSE comments and extension fields carry no application event.
        }
        Ok(())
    }

    fn emit(&mut self, cursor: &mut u64, output: &mut impl std::io::Write) -> Result<bool, sc_error::Error> {
        let frame = std::mem::take(self);
        if !frame.has_data || (!frame.name.is_empty() && frame.name != "ai.event") { return Ok(false); }
        let event: Value = serde_json::from_str(&frame.data)
            .map_err(|error| codes::follow_failed().with_source(error))?;
        let seq = event.get("seq").and_then(Value::as_u64).ok_or_else(codes::follow_failed)?;
        if !frame.id.is_empty() && frame.id != seq.to_string() { return Err(codes::follow_failed()); }
        if seq <= *cursor { return Ok(false); }
        serde_json::to_writer(&mut *output, &event).map_err(|error| codes::follow_failed().with_source(error))?;
        output.write_all(b"\n").and_then(|()| output.flush())
            .map_err(|error| codes::follow_failed().with_source(error))?;
        *cursor = seq;
        Ok(matches!(event.get("kind").and_then(Value::as_str), Some("run_finished" | "outcome_unknown")))
    }
}

#[cfg(feature = "ai")]
async fn follow_events(
    lines: impl futures_util::Stream<Item = Result<String, sc_error::Error>>,
    mut cursor: u64,
    output: &mut impl std::io::Write,
) -> Result<ExitCode, sc_error::Error> {
    use futures_util::StreamExt;
    let mut lines = std::pin::pin!(lines);
    let mut frame = EventFrame::default();
    while let Some(line) = lines.next().await {
        let line = line.map_err(|error| map_transport(&error))?;
        if line.is_empty() {
            if frame.emit(&mut cursor, output)? { return Ok(ExitCode::SUCCESS); }
        } else {
            frame.push(&line)?;
        }
    }
    Err(codes::follow_failed().with_source(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "SSE ended before a terminal outcome")))
}
{% endif %}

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
        if recovery.is_empty() || line.contains(&recovery) {
            line
        } else {
            format!("{line}; {recovery}")
        }
    };
    (
        ExitCode::from(sc_error_cli::exit_code(error, sc_error_cli::DEFAULT_EXIT)),
        text,
    )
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
        Err(error) if error.code() == sc_config::codes::MISSING_DEFAULT => {
            Ok(TransportConfig::default())
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[path = "../tests/support/report_only.rs"]
mod report_only_tests;

{% if ai %}
#[cfg(all(test, feature = "ai"))]
#[path = "../tests/support/follow.rs"]
mod follow_tests;
{% endif %}

#[cfg(test)]
mod tests {
    use super::*;

    // REQ-RUN-0202: shared Error's Display alone omits the stable code.
    #[test]
    fn plain_transport_report_keeps_code_input_detail_and_recovery() {
        let error = "invalid-endpoint"
            .parse::<Endpoint>()
            .expect_err("invalid endpoint");
        let (status, text) = transport_report(&error, false);
        assert_eq!(status, ExitCode::from(1));
        assert_eq!(
            text,
            "TRANSPORT.INVALID_ENDPOINT: invalid-endpoint: endpoint must start with uds: or tcp:; Use uds:<path> or tcp:<socket-addr>."
        );
    }

    #[test]
    fn unknown_flag_uses_the_usage_code() {
        let err = parse(&["--nope".into()]).expect_err("flag");
        assert_eq!(err.code().wire(), "CLI.USAGE");
        assert_eq!(err.class().name(), "USAGE");
        assert!(err.fields().hints.contains(&"run with --help".to_owned()));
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
        assert_eq!(
            body["error"]["message"],
            codes::daemon_exec_failed().to_string()
        );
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

    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    #[test]
    fn ai_help_describes_each_action() {
        let help = CliArgs::try_parse_from(["app", "ai", "--help"]).expect_err("help").to_string();
        assert!(help.contains("Create a session"));
        assert!(help.contains("Read session events after a cursor"));
    }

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
        let ai_commands: &[&str] = &[
        {% if ai %}
        #[cfg(feature = "ai")]
        "ai.create",
        #[cfg(feature = "ai")]
        "ai.send",
        #[cfg(feature = "ai")]
        "ai.stop",
        #[cfg(feature = "ai")]
        "ai.decide",
        #[cfg(feature = "ai")]
        "ai.profiles",
        #[cfg(feature = "ai")]
        "ai.events-after",
        {% endif %}
        ];
        let expected: std::collections::BTreeSet<_> = names
            .map(|name| name.as_str().to_owned())
            .into_iter()
            .chain(ai_commands.iter().map(|name| (*name).to_owned()))
            .collect();
        assert_eq!(actual, expected);
    }

    {% if ai %}
    #[cfg(feature = "ai")]
    #[test]
    fn ai_commands_dispatch_to_their_operation_names() {
        let cases: &[(&[&str], sc_command::OpName)] = &[
            (&["ai", "create", "--request-id", "r", "--profile", "p"], api_types::ai::AI_CREATE),
            (&["ai", "send", "--request-id", "r", "--session-id", "1", "--text", "hello"], api_types::ai::AI_SEND),
            (&["ai", "stop", "--session-id", "1"], api_types::ai::AI_STOP),
            (&["ai", "decide", "--session-id", "1", "--approval-id", "2", "--decision-token", "t", "--decision", "approve"], api_types::ai::AI_DECIDE),
            (&["ai", "profiles"], api_types::ai::AI_PROFILES),
            (&["ai", "events-after", "--session-id", "1"], api_types::ai::AI_EVENTS_AFTER),
            (&["doctor"], api_types::ai::SYSTEM_DOCTOR),
        ];

        for (args, expected_name) in cases {
            let args = args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
            let Command::Op(operation) = parse(&args).expect("AI CLI command") else {
                panic!("AI CLI command did not produce an operation")
            };
            assert_eq!(
                operation.path,
                sc_command::op_path(expected_name.as_str()).expect("operation path")
            );
        }
    }
    {% endif %}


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
