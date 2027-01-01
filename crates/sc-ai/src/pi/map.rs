//! Pure pi RPC event to `BackendEvent` mapping with the `ask_request` round trip.
//! Shapes are taken from pi_agent_rust 0.9.0 source, not from a live binary.
use crate::{
    ApprovalKind, ApprovalResolution, BackendEvent, Decision, RunOutcome, adapter::bounded, error,
};
use serde_json::{Value, json};
use std::collections::HashMap;

/// What the actor does for one child line.
#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    /// Emit to the run's sink.
    Event(BackendEvent),
    /// Write this line to the child's stdin.
    Reply(String),
}

/// Per-child line interpreter. Holds only pending approvals.
#[derive(Default)]
pub(crate) struct Mapper {
    /// `ask_request` id to its approval question id.
    pending: HashMap<String, String>,
    interrupted: bool,
}

impl Mapper {
    /// Records that the adapter sent `abort` for the run.
    pub(crate) fn mark_interrupted(&mut self) {
        self.interrupted = true;
    }

    /// Maps one stdout line. Unparseable and unknown lines yield nothing.
    pub(crate) fn line(&mut self, raw: &str) -> Vec<Step> {
        let Ok(v) = serde_json::from_str::<Value>(raw) else {
            return Vec::new();
        };
        match v["type"].as_str() {
            Some("message_update") => text_delta(&v),
            Some("tool_execution_start") => vec![Step::Event(BackendEvent::ToolStarted {
                tool_id: v["toolCallId"].as_str().unwrap_or_default().into(),
                name: v["toolName"].as_str().unwrap_or_default().into(),
                input: bounded(&v["args"].to_string()),
            })],
            Some("tool_execution_end") => vec![Step::Event(BackendEvent::ToolFinished {
                tool_id: v["toolCallId"].as_str().unwrap_or_default().into(),
                ok: !v["isError"].as_bool().unwrap_or(false),
                output: bounded(&joined_text(&v["result"]["content"])),
            })],
            Some("ask_request") => self.ask(&v),
            Some("agent_end") => vec![Step::Event(BackendEvent::Finished(self.outcome(&v)))],
            _ => Vec::new(),
        }
    }

    fn outcome(&self, v: &Value) -> RunOutcome {
        if self.interrupted {
            RunOutcome::Interrupted
        } else if !v["error"].is_null() {
            RunOutcome::Failed {
                code: error::BACKEND_UNAVAILABLE,
            }
        } else {
            RunOutcome::Completed
        }
    }

    fn ask(&mut self, v: &Value) -> Vec<Step> {
        let (Some(id), Some(question)) = (v["id"].as_str(), v["questions"].get(0)) else {
            return Vec::new();
        };
        let qid = question["id"].as_str().unwrap_or_default();
        if !qid.starts_with("approval:") {
            return vec![Step::Reply(
                json!({"type": "ask_response", "requestId": id, "dismissed": true}).to_string(),
            )];
        }
        self.pending.insert(id.to_owned(), qid.to_owned());
        let text = question["question"].as_str().unwrap_or_default();
        vec![Step::Event(BackendEvent::ApprovalRequested {
            native_request: id.into(),
            kind: kind_of(text),
            summary: bounded(text),
        })]
    }

    /// The `ask_response` line answering a pending request, if it is pending.
    pub(crate) fn decide(&mut self, resolution: &ApprovalResolution) -> Option<String> {
        let qid = self.pending.remove(&resolution.native_request)?;
        let label = match resolution.decision {
            Decision::Approve => "Allow",
            Decision::Decline => "Deny",
        };
        Some(
            json!({"type": "ask_response", "requestId": resolution.native_request,
                "answers": [{"questionId": qid, "selected": [label]}]})
            .to_string(),
        )
    }
}

fn text_delta(v: &Value) -> Vec<Step> {
    let event = &v["assistantMessageEvent"];
    match (event["type"].as_str(), event["delta"].as_str()) {
        (Some("text_delta"), Some(text)) => {
            vec![Step::Event(BackendEvent::TextDelta { text: text.into() })]
        }
        _ => Vec::new(),
    }
}

fn joined_text(content: &Value) -> String {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| b["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Tool name from "Allow the `<tool>` tool to run?"; file tools are file changes.
fn kind_of(question: &str) -> ApprovalKind {
    let tool = question.split('`').nth(1).unwrap_or_default();
    match tool {
        "write" | "edit" | "multi_edit" | "notebook_edit" => ApprovalKind::FileChange,
        _ => ApprovalKind::Command,
    }
}

/// The stdin line starting one run.
pub(crate) fn prompt(text: &str) -> String {
    json!({"type": "prompt", "message": text}).to_string()
}

/// The stdin line stopping the current run.
pub(crate) fn abort() -> String {
    json!({"type": "abort"}).to_string()
}
