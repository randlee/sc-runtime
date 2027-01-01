//! Optional AI command extension, omitted entirely when AI is disabled.
use super::*;

sc_error::error_codes! {
    classes { UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.", }
    pub enum AiCliError;
    FOLLOW_FAILED wire "CLI.FOLLOW_FAILED"
        => UNAVAILABLE, Error, "the AI session event history could not be followed",
           "Check the event history and output destination, then resume from the last event cursor.";
}

#[derive(Subcommand, Debug)]
enum AiCommands {
    /// AI session commands.
    Ai {
        #[command(subcommand)]
        action: AiAction,
    },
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
    let AiCommands::Ai { action } = command;
    let (op, body) = match action {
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
    let limit = operation.body.get("limit").cloned().unwrap_or(Value::Null);
    follow_pages(
        cursor,
        std::time::Duration::from_millis(250),
        output,
        |cursor| {
            let client = client.clone();
            let limit = limit.clone();
            async move {
                let body = serde_json::json!({
                    "session_id": session,
                    "cursor": cursor,
                    "limit": limit,
                });
                client
                    .post("/ops/ai.events_after", &body)
                    .await
                    .map_err(|error| map_transport(&error))
            }
        },
    )
    .await
}

async fn follow_pages<F, Fut>(
    mut cursor: u64,
    interval: std::time::Duration,
    output: &mut (impl std::io::Write + ?Sized),
    mut events_after: F,
) -> Result<ExitCode, sc_error::Error>
where
    F: FnMut(u64) -> Fut,
    Fut: std::future::Future<Output = Result<Value, sc_error::Error>>,
{
    let mut ticker = tokio::time::interval(interval);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await;
    loop {
        let response = events_after(cursor).await?;
        if response.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(
                follow_failed().with_message(response.get("error").map_or_else(
                    || "events_after returned an error".to_owned(),
                    Value::to_string,
                )),
            );
        }
        let page = response.get("data").ok_or_else(follow_failed)?;
        let events = page
            .get("events")
            .and_then(Value::as_array)
            .ok_or_else(follow_failed)?;
        let next_cursor = page
            .get("next_cursor")
            .and_then(Value::as_u64)
            .ok_or_else(follow_failed)?;
        let has_more = page
            .get("has_more")
            .and_then(Value::as_bool)
            .ok_or_else(follow_failed)?;
        if next_cursor < cursor || (has_more && next_cursor == cursor) {
            return Err(follow_failed());
        }
        let mut last_seq = cursor;
        for event in events {
            let seq = event
                .get("seq")
                .and_then(Value::as_u64)
                .ok_or_else(follow_failed)?;
            if seq <= last_seq {
                return Err(follow_failed());
            }
            last_seq = seq;
            serde_json::to_writer(&mut *output, event)
                .map_err(|error| follow_failed().with_source(error))?;
            output
                .write_all(b"\n")
                .and_then(|()| output.flush())
                .map_err(|error| follow_failed().with_source(error))?;
            if matches!(
                event.get("kind").and_then(Value::as_str),
                Some("run_finished" | "outcome_unknown")
            ) {
                return Ok(ExitCode::SUCCESS);
            }
        }
        if next_cursor < last_seq {
            return Err(follow_failed());
        }
        cursor = next_cursor;
        if !has_more {
            ticker.tick().await;
        }
    }
}

#[cfg(test)]
#[path = "../tests/support/follow.rs"]
mod follow_tests;

#[cfg(test)]
#[path = "../tests/support/ai.rs"]
mod tests;
