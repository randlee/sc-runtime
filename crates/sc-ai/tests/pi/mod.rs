//! Replays a source-derived pi RPC transcript (not recorded live: the pi binary was
//! unavailable) through the pure mapper. No child, no timing.
use crate::pi::argv::spawn_args;
use crate::pi::map::{Mapper, Step, abort, prompt};
use crate::{ApprovalKind, ApprovalResolution, BackendEvent, Decision, PermissionMode, RunOutcome};
use serde_json::Value;

const ALLOW: &str = include_str!("fixtures/ask-allow.jsonl");

fn parse(line: &str) -> Value {
    serde_json::from_str(line).unwrap()
}

#[test]
fn approval_round_trip_and_model_questions_are_dismissed() {
    let mut mapper = Mapper::default();
    let steps: Vec<Step> = ALLOW.lines().flat_map(|l| mapper.line(l)).collect();
    let events: Vec<&BackendEvent> = steps
        .iter()
        .filter_map(|s| match s {
            Step::Event(e) => Some(e),
            Step::Reply(_) => None,
        })
        .collect();
    assert_eq!(events[0], &BackendEvent::TextDelta { text: "ok".into() });
    assert!(matches!(events[1], BackendEvent::ToolStarted { name, .. } if name == "write"));
    let BackendEvent::ApprovalRequested {
        native_request,
        kind,
        ..
    } = events[2]
    else {
        panic!("{:?}", events[2]);
    };
    assert_eq!(native_request, "ask-1");
    assert_eq!(*kind, ApprovalKind::FileChange);
    assert!(
        matches!(events[3], BackendEvent::ToolFinished { ok: true, output, .. } if output == "wrote 2 bytes")
    );
    assert_eq!(events[4], &BackendEvent::Finished(RunOutcome::Completed));
    assert_eq!(events.len(), 5);

    let replies: Vec<&String> = steps
        .iter()
        .filter_map(|s| match s {
            Step::Reply(l) => Some(l),
            Step::Event(_) => None,
        })
        .collect();
    assert_eq!(replies.len(), 1);
    let dismissed = parse(replies[0]);
    assert_eq!(dismissed["requestId"], "ask-2");
    assert_eq!(dismissed["dismissed"], true);

    let line = mapper
        .decide(&ApprovalResolution {
            native_request: "ask-1".into(),
            decision: Decision::Decline,
        })
        .unwrap();
    let v = parse(&line);
    assert_eq!(v["type"], "ask_response");
    assert_eq!(v["requestId"], "ask-1");
    assert_eq!(v["answers"][0]["questionId"], "approval:u1");
    assert_eq!(v["answers"][0]["selected"][0], "Deny");
}

#[test]
fn abort_marks_the_run_interrupted() {
    let mut mapper = Mapper::default();
    mapper.mark_interrupted();
    let got = mapper.line(r#"{"type":"agent_end","sessionId":"s","messages":[]}"#);
    assert_eq!(
        got,
        vec![Step::Event(BackendEvent::Finished(RunOutcome::Interrupted))]
    );
}

#[test]
fn spawn_argument_vectors_and_command_lines_are_exact() {
    assert_eq!(
        spawn_args(Some("m"), "/w/s.jsonl", PermissionMode::Ask).join(" "),
        "--mode rpc --approval-mode always-ask --session /w/s.jsonl --model m"
    );
    assert_eq!(
        spawn_args(None, "/w/s.jsonl", PermissionMode::Auto).join(" "),
        "--mode rpc --approval-mode yolo --session /w/s.jsonl"
    );
    assert_eq!(parse(&prompt("hi"))["message"], "hi");
    assert_eq!(parse(&abort())["type"], "abort");
}
