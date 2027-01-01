//! Optional AI command extension, omitted entirely when AI is disabled.
use super::*;

sc_error::error_codes! {
    classes { UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.", }
    pub enum AiCliError;
    FOLLOW_FAILED wire "CLI.FOLLOW_FAILED"
        => UNAVAILABLE, Error, "the AI event stream could not be followed",
           "Check the stream and output destination, then resume from the last event cursor.";
}

#[derive(Subcommand, Debug)]
enum AiCommands {
    /// AI session commands.
    Ai {
        #[command(subcommand)]
        action: AiAction,
    },
    /// Run the generated daemon's registered diagnostic checks.
    Doctor(api_types::ai::DoctorRequest),
}

pub(super) fn extend(mut extensions: Vec<Extension>) -> Vec<Extension> {
    let command = AiCommands::augment_subcommands(clap::Command::new(APP_NAME));
    for command in command.get_subcommands() {
        extensions.push(Extension {
            command: command.clone(),
            handler: handle,
        });
    }
    extensions
}

fn handle<'a>(
    matches: &'a clap::ArgMatches,
    output: &'a mut dyn std::io::Write,
) -> ExtensionResult<'a> {
    Box::pin(async move {
        let (operation, follow) = request(matches)?;
        if follow {
            return follow_operation(&operation, output).await;
        }
        let (code, text) = execute_inner(operation, post_widget).await?;
        if !text.is_empty() {
            writeln!(output, "{text}")
                .and_then(|()| output.flush())
                .map_err(|error| follow_failed().with_source(error))?;
        }
        Ok(code)
    })
}

fn request(matches: &clap::ArgMatches) -> Result<(Operation, bool), sc_error::Error> {
    let command = AiCommands::from_arg_matches(matches).map_err(|error| {
        sc_error::Error::from(ParseError::UnknownCommand {}).with_message(error.to_string())
    })?;
    let mut follow = false;
    let (op, body) = match command {
        AiCommands::Doctor(request) => {
            (api_types::ai::SYSTEM_DOCTOR, serde_json::to_value(request))
        }
        AiCommands::Ai { action } => match action {
            AiAction::Create(request) => (api_types::ai::AI_CREATE, serde_json::to_value(request)),
            AiAction::Send(request) => (api_types::ai::AI_SEND, serde_json::to_value(request)),
            AiAction::Stop(request) => (api_types::ai::AI_STOP, serde_json::to_value(request)),
            AiAction::Decide(request) => (api_types::ai::AI_DECIDE, serde_json::to_value(request)),
            AiAction::Profiles => (api_types::ai::AI_PROFILES, Ok(Value::Null)),
            AiAction::EventsAfter {
                request,
                follow: requested,
            } => {
                follow = requested;
                (
                    api_types::ai::AI_EVENTS_AFTER,
                    serde_json::to_value(request),
                )
            }
        },
    };
    let operation = Operation {
        path: sc_command::op_path(op.as_str())
            .ok_or_else(|| sc_error::Error::from(ParseError::UnknownCommand {}))?,
        body: body.map_err(|error| sc_error::standard::err_internal(error.to_string()))?,
        endpoint: matches.get_one::<String>("endpoint").cloned(),
        json: matches.get_flag("json"),
        extension: None,
    };

    Ok((operation, follow))
}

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

async fn follow_operation(
    operation: &Operation,
    output: &mut (impl std::io::Write + ?Sized),
) -> Result<ExitCode, sc_error::Error> {
    let endpoint = resolve(operation.endpoint.as_deref()).map_err(|error| match error {
        RequestError::Transport(error) => map_transport(&error),
        RequestError::Config(error) => error,
    })?;
    let client = Client::new(endpoint)
        .and_then(|client| client.with_header("x-request-id", &correlation_id()))
        .map_err(|error| map_transport(&error))?;
    let session = operation
        .body
        .get("session_id")
        .and_then(Value::as_i64)
        .ok_or_else(follow_failed)?;
    let cursor = operation
        .body
        .get("cursor")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let path = format!("/ai/sessions/{session}/events?cursor={cursor}");
    let lines = client
        .get_lines(&path)
        .await
        .map_err(|error| map_transport(&error))?;
    follow_events(lines, cursor, output).await
}

#[derive(Default)]
struct EventFrame {
    name: String,
    id: String,
    data: String,
    has_data: bool,
}

impl EventFrame {
    fn push(&mut self, line: &str) -> Result<(), sc_error::Error> {
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => self.name = value.into(),
            "id" => self.id = value.into(),
            "data" => {
                if self
                    .data
                    .len()
                    .saturating_add(value.len())
                    .saturating_add(1)
                    > 1024 * 1024
                {
                    return Err(follow_failed().with_source(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "SSE event exceeds 1 MiB",
                    )));
                }
                if self.has_data {
                    self.data.push('\n');
                }
                self.has_data = true;
                self.data.push_str(value);
            }
            _ => {} // SSE comments and extension fields carry no application event.
        }
        Ok(())
    }

    fn emit(
        &mut self,
        cursor: &mut u64,
        output: &mut (impl std::io::Write + ?Sized),
    ) -> Result<bool, sc_error::Error> {
        let frame = std::mem::take(self);
        if !frame.has_data || (!frame.name.is_empty() && frame.name != "ai.event") {
            return Ok(false);
        }
        let event: Value = serde_json::from_str(&frame.data)
            .map_err(|error| follow_failed().with_source(error))?;
        let seq = event
            .get("seq")
            .and_then(Value::as_u64)
            .ok_or_else(follow_failed)?;
        if !frame.id.is_empty() && frame.id != seq.to_string() {
            return Err(follow_failed());
        }
        if seq <= *cursor {
            return Ok(false);
        }
        serde_json::to_writer(&mut *output, &event)
            .map_err(|error| follow_failed().with_source(error))?;
        output
            .write_all(b"\n")
            .and_then(|()| output.flush())
            .map_err(|error| follow_failed().with_source(error))?;
        *cursor = seq;
        Ok(matches!(
            event.get("kind").and_then(Value::as_str),
            Some("run_finished" | "outcome_unknown")
        ))
    }
}

async fn follow_events(
    lines: impl futures_util::Stream<Item = Result<String, sc_error::Error>>,
    mut cursor: u64,
    output: &mut (impl std::io::Write + ?Sized),
) -> Result<ExitCode, sc_error::Error> {
    use futures_util::StreamExt;
    let mut lines = std::pin::pin!(lines);
    let mut frame = EventFrame::default();
    while let Some(line) = lines.next().await {
        let line = line.map_err(|error| map_transport(&error))?;
        if line.is_empty() {
            if frame.emit(&mut cursor, output)? {
                return Ok(ExitCode::SUCCESS);
            }
        } else {
            frame.push(&line)?;
        }
    }
    Err(follow_failed().with_source(std::io::Error::new(
        std::io::ErrorKind::UnexpectedEof,
        "SSE ended before a terminal outcome",
    )))
}

#[cfg(test)]
#[path = "../tests/support/follow.rs"]
mod follow_tests;

#[cfg(test)]
#[path = "../tests/support/ai.rs"]
mod tests;
