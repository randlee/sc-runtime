//! Same management verbs for every canonical Rust/Python/Monty target kind.
use clap::Subcommand;
use sc_cron_commands::{CronOperation, CronRequest};
use serde_json::Value;
use crate::ParseError;

/// Cron management subcommands, each taking the complete versioned JSON request.
#[derive(Subcommand)]
pub enum CronAction {
    /// Start an application-authorized schedule.
    Start { #[arg(long)] request: String },
    /// End the specified schedule generation.
    End { #[arg(long)] request: String },
    /// Query a bounded page of schedule views.
    List { #[arg(long)] request: String },
}

pub(crate) fn parse(action: CronAction) -> Result<Value, ParseError> {
    let (expected, body) = match action {
        CronAction::Start { request } => (api_types::CRON_START_VERB, request),
        CronAction::End { request } => (api_types::CRON_END_VERB, request),
        CronAction::List { request } => (api_types::CRON_LIST_VERB, request),
    };
    if body.len() > sc_cron_commands::contract::MAX_REQUEST_BYTES {
        return Err(ParseError::usage("cron request exceeds the documented JSON limit"));
    }
    let request: CronRequest = serde_json::from_str(&body)
        .map_err(|_| ParseError::usage("invalid versioned cron request"))?;
    if verb(&request) != expected {
        return Err(ParseError::usage("cron request command does not match the selected subcommand"));
    }
    serde_json::to_value(request).map_err(|_| ParseError::usage("invalid versioned cron request"))
}

pub(crate) fn verb(request: &CronRequest) -> &'static str {
    match &request.operation {
        CronOperation::Start(_) => api_types::CRON_START_VERB,
        CronOperation::End(_) => api_types::CRON_END_VERB,
        CronOperation::List(_) => api_types::CRON_LIST_VERB,
    }
}

impl std::fmt::Debug for CronAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let verb = match self { Self::Start { .. } => "Start", Self::End { .. } => "End", Self::List { .. } => "List" };
        f.debug_struct(verb).finish_non_exhaustive()
    }
}
