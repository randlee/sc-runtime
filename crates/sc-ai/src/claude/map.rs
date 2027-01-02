//! Pure stream-json to `BackendEvent` mapping with the `can_use_tool` round trip.
use crate::{
    ApprovalKind, ApprovalResolution, BackendEvent, Decision, PermissionMode, RunOutcome,
    adapter::bounded, error,
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// What the actor does for one child line.
#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    /// The child accepted the configured mode and minimum version.
    InitAccepted,
    /// The init line reported an unsupported Claude Code version.
    InitRejectedVersion { found: String },
    /// The init line reported a different permission mode.
    InitRejectedMode,
    /// Emit to the run's sink.
    Event(BackendEvent),
    /// The child asked to be resumed by id because nothing was persisted.
    RetryAsNew,
    /// A native approval response the adapter can send without a panel event.
    Send(String),
}

/// Per-child line interpreter. Holds only ids and pending approvals.
pub(crate) struct Mapper {
    mode: PermissionMode,
    init_seen: bool,
    started: HashSet<String>,
    pending: HashMap<String, Value>,
    interrupted: bool,
}

impl Mapper {
    pub(crate) fn new(mode: PermissionMode) -> Self {
        Self {
            mode,
            init_seen: false,
            started: HashSet::new(),
            pending: HashMap::new(),
            interrupted: false,
        }
    }

    /// Records that the adapter asked the child to stop the run.
    pub(crate) fn mark_interrupted(&mut self) {
        self.interrupted = true;
    }

    /// Outcome for a child exit that produced no `result` line.
    pub(crate) fn exit_without_result(&self) -> RunOutcome {
        if self.interrupted {
            RunOutcome::Interrupted
        } else {
            RunOutcome::Unknown
        }
    }

    /// Maps one stdout line. Unparseable and unknown lines yield nothing.
    pub(crate) fn line(&mut self, raw: &str) -> Vec<Step> {
        let Ok(v) = serde_json::from_str::<Value>(raw) else {
            return Vec::new();
        };
        if !v["parent_tool_use_id"].is_null() {
            return Vec::new();
        }
        match v["type"].as_str() {
            Some("system") => self.system(&v),
            Some("stream_event") => text_delta(&v),
            Some("assistant") => self.assistant(&v),
            Some("user") => tool_results(&v),
            Some("control_request") => self.control(&v),
            Some("result") => self.result(&v),
            _ => Vec::new(),
        }
    }

    fn system(&mut self, v: &Value) -> Vec<Step> {
        match v["subtype"].as_str() {
            Some("init") => {
                let want = super::argv::expected_init_mode(self.mode);
                if v["permissionMode"].as_str() != Some(want) {
                    return vec![Step::InitRejectedMode];
                }
                let raw_found = v["claude_code_version"].as_str().unwrap_or("unknown");
                let parsed = super::auth::parse_version(raw_found);
                let found = if parsed.is_some() {
                    raw_found
                } else {
                    "unknown"
                };
                if !parsed.is_some_and(|version| {
                    super::auth::version_at_least(version, super::MIN_CLAUDE_VERSION)
                }) {
                    return vec![Step::InitRejectedVersion {
                        found: found.to_owned(),
                    }];
                }
                if self.init_seen {
                    Vec::new()
                } else {
                    self.init_seen = true;
                    vec![Step::InitAccepted]
                }
            }
            Some("api_retry") if v["error"].as_str() == Some("authentication_failed") => {
                vec![finished(RunOutcome::Failed {
                    code: error::CLAUDE_UNAUTHENTICATED,
                })]
            }
            _ => Vec::new(),
        }
    }

    fn assistant(&mut self, v: &Value) -> Vec<Step> {
        let mut out = Vec::new();
        for block in v["message"]["content"].as_array().into_iter().flatten() {
            let (Some("tool_use"), Some(id)) = (block["type"].as_str(), block["id"].as_str())
            else {
                continue;
            };
            if self.started.insert(id.to_owned()) {
                out.push(Step::Event(BackendEvent::ToolStarted {
                    tool_id: id.into(),
                    name: block["name"].as_str().unwrap_or_default().into(),
                    input: bounded(&block["input"].to_string()),
                }));
            }
        }
        out
    }

    fn control(&mut self, v: &Value) -> Vec<Step> {
        let req = &v["request"];
        let (Some("can_use_tool"), Some(id), Some(tool)) = (
            req["subtype"].as_str(),
            v["request_id"].as_str(),
            req["tool_name"].as_str(),
        ) else {
            return Vec::new();
        };
        let input = req["input"].clone();
        if self.mode == PermissionMode::Auto {
            return vec![Step::Send(reply(id, &Decision::Approve, input))];
        }
        self.pending.insert(id.to_owned(), input.clone());
        vec![Step::Event(BackendEvent::ApprovalRequested {
            native_request: id.into(),
            kind: kind_of(tool),
            summary: bounded(&summary(tool, &req["input"])),
        })]
    }

    fn result(&mut self, v: &Value) -> Vec<Step> {
        if v["startup_failure_reason"].as_str() == Some("resume_target_not_found") {
            return vec![Step::RetryAsNew];
        }
        let outcome = if !v["is_error"].as_bool().unwrap_or(false) {
            RunOutcome::Completed
        } else if v["api_error_status"].as_i64() == Some(401)
            || v["api_error_type"].as_str() == Some("authentication_error")
        {
            RunOutcome::Failed {
                code: error::CLAUDE_UNAUTHENTICATED,
            }
        } else if self.interrupted {
            RunOutcome::Interrupted
        } else {
            RunOutcome::Failed {
                code: error::BACKEND_UNAVAILABLE,
            }
        };
        vec![finished(outcome)]
    }

    /// The `control_response` line answering a pending request, if it is pending.
    pub(crate) fn decide(&mut self, resolution: &ApprovalResolution) -> Option<String> {
        let input = self.pending.remove(&resolution.native_request)?;
        Some(reply(
            &resolution.native_request,
            &resolution.decision,
            input,
        ))
    }

    /// Deny lines for every pending request, sent before closing stdin.
    pub(crate) fn drain_deny(&mut self) -> Vec<String> {
        self.pending
            .drain()
            .map(|(id, input)| reply(&id, &Decision::Decline, input))
            .collect()
    }
}

fn finished(outcome: RunOutcome) -> Step {
    Step::Event(BackendEvent::Finished(outcome))
}

fn text_delta(v: &Value) -> Vec<Step> {
    let delta = &v["event"]["delta"];
    match (v["event"]["type"].as_str(), delta["type"].as_str()) {
        (Some("content_block_delta"), Some("text_delta")) => delta["text"]
            .as_str()
            .map(|t| vec![Step::Event(BackendEvent::TextDelta { text: t.to_owned() })])
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn tool_results(v: &Value) -> Vec<Step> {
    let mut out = Vec::new();
    for block in v["message"]["content"].as_array().into_iter().flatten() {
        if block["type"].as_str() != Some("tool_result") {
            continue;
        }
        let output = match &block["content"] {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        out.push(Step::Event(BackendEvent::ToolFinished {
            tool_id: block["tool_use_id"].as_str().unwrap_or_default().into(),
            ok: !block["is_error"].as_bool().unwrap_or(false),
            output: bounded(&output),
        }));
    }
    out
}

fn kind_of(tool: &str) -> ApprovalKind {
    match tool {
        "Bash" => ApprovalKind::Command,
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => ApprovalKind::FileChange,
        _ => ApprovalKind::Tool,
    }
}

fn summary(tool: &str, input: &Value) -> String {
    let key = if tool == "Bash" {
        Some("command")
    } else {
        ["file_path", "pattern", "url", "query"]
            .into_iter()
            .find(|k| input[*k].is_string())
    };
    match key.and_then(|k| input[k].as_str()) {
        Some(text) => format!("{tool}: {text}"),
        None => format!("{tool}: {input}"),
    }
}

fn reply(request_id: &str, decision: &Decision, input: Value) -> String {
    let inner = match decision {
        Decision::Approve => json!({"behavior": "allow", "updatedInput": input}),
        Decision::Decline => json!({"behavior": "deny", "message": "declined by sc-ai"}),
    };
    json!({"type": "control_response", "response": {
        "subtype": "success", "request_id": request_id, "response": inner}})
    .to_string()
}

/// The stdin line carrying one user message.
pub(crate) fn user_message(text: &str) -> String {
    json!({"type": "user", "message": {"role": "user", "content": text}}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_kind_matches_tool_class() {
        assert_eq!(kind_of("Bash"), ApprovalKind::Command);
        for tool in ["Write", "Edit", "MultiEdit", "NotebookEdit"] {
            assert_eq!(kind_of(tool), ApprovalKind::FileChange, "{tool}");
        }
        assert_eq!(kind_of("Read"), ApprovalKind::Tool);
        assert_eq!(kind_of("CustomTool"), ApprovalKind::Tool);
    }
}
