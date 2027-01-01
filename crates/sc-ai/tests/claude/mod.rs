//! Replays recorded Claude Code transcripts through the pure mapper. No child, no timing.
use crate::claude::argv::{SessionFlag, spawn_args};
use crate::claude::map::{Mapper, Step, user_message};
use crate::{
    ApprovalKind, ApprovalResolution, BackendEvent, Decision, PermissionMode, RunOutcome, error,
};
use serde_json::Value;

const ALLOW: &str = include_str!("fixtures/ask-allow.jsonl");
const DENY: &str = include_str!("fixtures/ask-deny.jsonl");
const AUTH_FAILURE: &str = include_str!("fixtures/auth-failure.jsonl");

fn replay(mapper: &mut Mapper, transcript: &str) -> Vec<Step> {
    transcript.lines().flat_map(|l| mapper.line(l)).collect()
}

fn events(steps: Vec<Step>) -> Vec<BackendEvent> {
    steps
        .into_iter()
        .filter_map(|s| match s {
            Step::Event(e) => Some(e),
            Step::RetryAsNew => None,
        })
        .collect()
}

fn parse(line: &str) -> Value {
    serde_json::from_str(line).unwrap()
}

#[test]
fn ask_allow_round_trip() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    let got = events(replay(&mut mapper, ALLOW));
    let BackendEvent::ToolStarted {
        tool_id,
        name,
        input,
    } = &got[0]
    else {
        panic!("first event: {:?}", got[0]);
    };
    assert_eq!(name, "Write");
    assert!(input.contains("/work/note.txt") && input.contains("\"content\":\"hi\""));
    let BackendEvent::ApprovalRequested {
        native_request,
        kind,
        summary,
    } = &got[1]
    else {
        panic!("second event: {:?}", got[1]);
    };
    assert_eq!(*kind, ApprovalKind::FileChange);
    assert_eq!(summary, "Write: /work/note.txt");
    assert!(
        matches!(&got[2], BackendEvent::ToolFinished { tool_id: t, ok: true, .. } if t == tool_id)
    );
    assert_eq!(
        got[3],
        BackendEvent::TextDelta {
            text: "done".into()
        }
    );
    assert_eq!(got[4], BackendEvent::Finished(RunOutcome::Completed));
    assert_eq!(got.len(), 5);

    let line = mapper
        .decide(&ApprovalResolution {
            native_request: native_request.clone(),
            decision: Decision::Approve,
        })
        .unwrap();
    let v = parse(&line);
    assert_eq!(v["type"], "control_response");
    assert_eq!(v["response"]["subtype"], "success");
    assert_eq!(v["response"]["request_id"], native_request.as_str());
    assert_eq!(v["response"]["response"]["behavior"], "allow");
    assert_eq!(
        v["response"]["response"]["updatedInput"]["file_path"],
        "/work/note.txt"
    );
    assert!(
        mapper
            .decide(&ApprovalResolution {
                native_request: native_request.clone(),
                decision: Decision::Approve,
            })
            .is_none(),
        "a request is answered once"
    );
}

#[test]
fn ask_deny_reports_failed_tool_and_deny_reply() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    let got = events(replay(&mut mapper, DENY));
    let id = got
        .iter()
        .find_map(|e| match e {
            BackendEvent::ApprovalRequested { native_request, .. } => Some(native_request.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        got.iter()
            .any(|e| matches!(e, BackendEvent::ToolFinished { ok: false, .. }))
    );
    assert_eq!(
        got.last(),
        Some(&BackendEvent::Finished(RunOutcome::Completed))
    );
    let line = mapper
        .decide(&ApprovalResolution {
            native_request: id,
            decision: Decision::Decline,
        })
        .unwrap();
    assert_eq!(parse(&line)["response"]["response"]["behavior"], "deny");
}

#[test]
fn drain_deny_answers_every_pending_request() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    let request = ALLOW.lines().find(|l| l.contains("can_use_tool")).unwrap();
    mapper.line(request);
    let lines = mapper.drain_deny();
    assert_eq!(lines.len(), 1);
    assert_eq!(parse(&lines[0])["response"]["response"]["behavior"], "deny");
    assert!(mapper.drain_deny().is_empty());
}

#[test]
fn auth_failure_result_maps_to_unauthenticated() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    let got = events(replay(&mut mapper, AUTH_FAILURE));
    assert_eq!(
        got.last(),
        Some(&BackendEvent::Finished(RunOutcome::Failed {
            code: error::CLAUDE_UNAUTHENTICATED
        }))
    );
}

#[test]
fn init_permission_mode_mismatch_fails_the_run() {
    let mut mapper = Mapper::new(PermissionMode::Auto);
    let init = ALLOW.lines().next().unwrap();
    let got = events(mapper.line(init));
    assert_eq!(
        got,
        vec![BackendEvent::Finished(RunOutcome::Failed {
            code: error::BACKEND_UNAVAILABLE
        })]
    );
}

#[test]
fn resume_target_not_found_asks_for_a_retry_as_new() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    let line = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"startup_failure_reason":"resume_target_not_found"}"#;
    assert_eq!(mapper.line(line), vec![Step::RetryAsNew]);
}

#[test]
fn subagent_and_unknown_lines_are_ignored() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    let sub = r#"{"type":"stream_event","parent_tool_use_id":"toolu_1","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"x"}}}"#;
    assert!(mapper.line(sub).is_empty());
    assert!(mapper.line("not json").is_empty());
    let unknown =
        r#"{"type":"control_request","request_id":"r","request":{"subtype":"hook_callback"}}"#;
    assert!(mapper.line(unknown).is_empty());
}

#[test]
fn exit_without_result_is_unknown_unless_interrupted() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    assert_eq!(mapper.exit_without_result(), RunOutcome::Unknown);
    mapper.mark_interrupted();
    assert_eq!(mapper.exit_without_result(), RunOutcome::Interrupted);
}

#[test]
fn spawn_argument_vectors_are_exact() {
    let ask = spawn_args(Some("haiku"), SessionFlag::New("ID"), PermissionMode::Ask);
    assert_eq!(
        ask.join(" "),
        "-p --input-format stream-json --output-format stream-json --verbose \
         --include-partial-messages --model haiku --session-id ID \
         --permission-mode default --permission-prompt-tool stdio"
    );
    let auto = spawn_args(None, SessionFlag::Resume("ID"), PermissionMode::Auto);
    assert_eq!(
        auto.join(" "),
        "-p --input-format stream-json --output-format stream-json --verbose \
         --include-partial-messages --resume ID --permission-mode auto"
    );
}

#[test]
fn user_message_line_shape() {
    let v = parse(&user_message("hello"));
    assert_eq!(v["type"], "user");
    assert_eq!(v["message"]["role"], "user");
    assert_eq!(v["message"]["content"], "hello");
}
