//! Fixtures are real pi_agent_rust 0.9.0 RPC output; the upstream model was scripted via a
//! local endpoint. No live model was used. Each JSONL file has a provenance header followed by
//! captured stdout frames; the fake child replays them with deterministic stdin coordination.

use super::*;
use crate::{
    AiSessionHandle, ApprovalKind, ApprovalResolution, BackendEvent, BackendName, Decision,
    EventStream, PermissionMode, RunId, RunOutcome, RunStart, SessionId, event_channel,
};
use std::path::Path;

fn profile(root: &Path, mode: &str, permission: PermissionMode) -> Profile {
    let fixture = match mode {
        "ignore" => "abort",
        "below" | "above" | "malformed" => "allow",
        _ => mode,
    };
    Profile {
        backend: BackendName::new("pi"),
        model: None,
        workspace: Some(root.to_string_lossy().into_owned()),
        launch: sc_invoke::LaunchSpec {
            program: Some(if cfg!(windows) { "python" } else { "python3" }.into()),
            args: vec![
                "-u".into(),
                "-c".into(),
                include_str!("child.py").into(),
                mode.into(),
                format!(
                    "{}/tests/pi/fixtures/{fixture}.jsonl",
                    env!("CARGO_MANIFEST_DIR")
                ),
            ],
            ..Default::default()
        },
        permission,
    }
}
async fn open(
    root: &Path,
    mode: &str,
    permission: PermissionMode,
    native_ref: Option<String>,
) -> Opened {
    PiAdapter
        .open(SessionBinding {
            session_id: SessionId(1),
            profile: profile(root, mode, permission),
            native_ref,
            env: sc_invoke::JobEnv::default(),
        })
        .await
        .unwrap()
}
async fn start(handle: &mut dyn AiSessionHandle) -> EventStream {
    let (sink, stream) = event_channel();
    handle
        .start_run(
            RunStart {
                run_id: RunId(1),
                history: vec![],
                input: "Use the bash tool.".into(),
            },
            sink,
        )
        .await
        .unwrap();
    stream
}
async fn approval(stream: &mut EventStream) -> String {
    loop {
        match stream.recv().await.unwrap() {
            BackendEvent::ApprovalRequested {
                native_request,
                kind,
                summary,
            } => {
                assert_eq!(kind, ApprovalKind::Command);
                assert!(summary.contains("bash"));
                return native_request;
            }
            BackendEvent::Finished(result) => panic!("unexpected terminal: {result:?}"),
            _ => {}
        }
    }
}
async fn finish(stream: &mut EventStream) -> (Vec<BackendEvent>, RunOutcome) {
    let mut events = vec![];
    loop {
        match stream.recv().await.unwrap() {
            BackendEvent::Finished(outcome) => return (events, outcome),
            event => events.push(event),
        }
    }
}
#[tokio::test]
async fn recorded_state_and_approval_round_trips() {
    assert!(PiAdapter.capabilities().approvals && PiAdapter.capabilities().stop);
    let _guard = hexide_testing::HangGuard::new();
    let root = tempfile::tempdir().unwrap();
    PiAdapter
        .check(
            &profile(root.path(), "allow", PermissionMode::Ask),
            &sc_invoke::Env::new(),
        )
        .await
        .unwrap();
    PiAdapter
        .check(
            &profile(root.path(), "above", PermissionMode::Ask),
            &sc_invoke::Env::new(),
        )
        .await
        .unwrap();
    for mode in ["below", "malformed"] {
        assert_eq!(
            PiAdapter
                .check(
                    &profile(root.path(), mode, PermissionMode::Ask),
                    &sc_invoke::Env::new()
                )
                .await
                .unwrap_err()
                .code(),
            crate::error::BACKEND_VERSION_UNSUPPORTED
        );
    }
    for (mode, decision) in [("allow", Decision::Approve), ("deny", Decision::Decline)] {
        let mut session = open(root.path(), mode, PermissionMode::Ask, None).await;
        let native_ref = session.native_ref.clone().unwrap();
        let mut stream = start(&mut *session.handle).await;
        let request = approval(&mut stream).await;
        let expected = root
            .path()
            .join(".sc/pi-sessions")
            .join(format!("{native_ref}.jsonl"));
        assert_eq!(
            std::fs::read_to_string(root.path().join("observed-session")).unwrap(),
            expected.to_string_lossy()
        );
        session
            .handle
            .decide(ApprovalResolution {
                native_request: request.clone(),
                decision,
            })
            .await
            .unwrap();
        assert!(
            session
                .handle
                .decide(ApprovalResolution {
                    native_request: request,
                    decision
                })
                .await
                .is_err()
        );
        let (events, outcome) = finish(&mut stream).await;
        assert_eq!(outcome, RunOutcome::Completed);
        assert!(events.iter().any(
            |e| matches!(e, BackendEvent::ToolFinished { ok, .. } if *ok == (mode == "allow"))
        ));
        assert!(events.iter().any(
            |e| matches!(e, BackendEvent::TextDelta { text } if text.contains("recorded response"))
        ));
        session.handle.close().await.unwrap();
        let mut resumed = open(
            root.path(),
            mode,
            PermissionMode::Ask,
            Some(native_ref.clone()),
        )
        .await;
        assert_eq!(resumed.native_ref.as_deref(), Some(native_ref.as_str()));
        let mut resumed_stream = start(&mut *resumed.handle).await;
        let request = approval(&mut resumed_stream).await;
        assert_eq!(
            std::fs::read_to_string(root.path().join("observed-session")).unwrap(),
            expected.to_string_lossy()
        );
        resumed
            .handle
            .decide(ApprovalResolution {
                native_request: request,
                decision,
            })
            .await
            .unwrap();
        assert_eq!(finish(&mut resumed_stream).await.1, RunOutcome::Completed);
        resumed.handle.interrupt(RunId(1)).await.unwrap();
        assert!(resumed_stream.recv().await.is_none());
        resumed.handle.close().await.unwrap();
    }
}
#[tokio::test]
async fn recorded_auto_approves_and_bounds_large_tool_output() {
    let _guard = hexide_testing::HangGuard::new();
    let root = tempfile::tempdir().unwrap();
    let mut session = open(root.path(), "large", PermissionMode::Auto, None).await;
    let mut stream = start(&mut *session.handle).await;
    let (events, outcome) = finish(&mut stream).await;
    assert_eq!(outcome, RunOutcome::Completed);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, BackendEvent::ApprovalRequested { .. }))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, BackendEvent::ToolStarted { name, .. } if name == "bash"))
    );
    let output = events
        .iter()
        .find_map(|e| match e {
            BackendEvent::ToolFinished { output, .. } => Some(output),
            _ => None,
        })
        .unwrap();
    assert!(output.len() <= crate::MAX_TEXT_BYTES);
    assert!(output.contains("truncated"));
    session.handle.close().await.unwrap();
}
#[tokio::test]
async fn abort_is_terminal_once_even_when_child_ignores_it() {
    let _guard = hexide_testing::HangGuard::new();
    let root = tempfile::tempdir().unwrap();
    for mode in ["abort", "ignore"] {
        let mut session = open(root.path(), mode, PermissionMode::Ask, None).await;
        let mut stream = start(&mut *session.handle).await;
        let _ = approval(&mut stream).await;
        session.handle.interrupt(RunId(1)).await.unwrap();
        session.handle.interrupt(RunId(1)).await.unwrap();
        assert_eq!(finish(&mut stream).await.1, RunOutcome::Interrupted);
        assert!(stream.recv().await.is_none());
        session.handle.close().await.unwrap();
    }
}

#[test]
fn idle_asks_are_dismissed_and_agent_end_is_distinct() {
    use super::map::{Mapper, Step};
    let transcript = include_str!("fixtures/allow.jsonl");
    let ask = transcript
        .lines()
        .find(|line| line.contains(r#""type":"ask_request""#))
        .unwrap();
    let request: serde_json::Value = serde_json::from_str(ask).unwrap();
    let dismissed = serde_json::json!({
        "type": "ask_response", "requestId": request["id"], "dismissed": true
    })
    .to_string();
    let mut mapper = Mapper::new(PermissionMode::Ask);
    assert_eq!(mapper.line(ask, false), [Step::Reply(dismissed.clone())]);
    assert!(mapper.dismiss_all().is_empty());
    assert!(matches!(
        mapper.line(ask, true).as_slice(),
        [Step::Event(BackendEvent::ApprovalRequested { .. })]
    ));
    assert_eq!(mapper.dismiss_all(), [dismissed]);
    let end = transcript.lines().next_back().unwrap();
    assert_eq!(
        mapper.line(end, false),
        [Step::AgentEnd(RunOutcome::Completed)]
    );
}
