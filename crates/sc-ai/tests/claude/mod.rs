//! Replays recorded Claude CLI transcripts through the adapter and fake child; synthetic edge
//! cases exercise the mapper and child deterministically.
use crate::claude::argv::{SessionFlag, spawn_args};
use crate::claude::{
    MIN_CLAUDE_VERSION,
    auth::{AuthState, parse_auth_status},
    map::{Mapper, Step, user_message},
};
use crate::{
    AiAdapter, AiSessionHandle, ApprovalKind, ApprovalResolution, BackendEvent, Decision,
    EventStream, PermissionMode, Profile, RunId, RunOutcome, RunStart, SessionBinding, SessionId,
    error, event_channel,
};
use serde_json::Value;

const ALLOW: &str = include_str!("fixtures/ask-allow.jsonl");
const DENY: &str = include_str!("fixtures/ask-deny.jsonl");
const AUTH_FAILURE: &str = include_str!("fixtures/auth-failure.jsonl");
// The Auto fixtures are selected frames from actual Claude Code 2.1.358 CLI captures. Their
// init records retain the version, mode, and session id; unrelated machine-specific init fields
// are omitted. Raw captures remain in the local Claude project logs for provenance.
const AUTO_NEW: &str = include_str!("fixtures/auto-new.jsonl");
const AUTO_RESUME: &str = include_str!("fixtures/auto-resume.jsonl");
const AUTO_TWO_TURN: &str = include_str!("fixtures/auto-two-turn.jsonl");
const RESUMED_ASK_TWO_TURN: &str = include_str!("fixtures/resumed-ask-two-turn.jsonl");

fn replay(mapper: &mut Mapper, transcript: &str) -> Vec<Step> {
    transcript
        .lines()
        .flat_map(|line| mapper.line(&parse(line)))
        .collect()
}

fn events(steps: Vec<Step>) -> Vec<BackendEvent> {
    steps
        .into_iter()
        .filter_map(|s| match s {
            Step::Event(e) => Some(e),
            Step::InitAccepted | Step::InitRejectedVersion(_) | Step::InitRejectedMode => None,
            Step::RetryAsNew => None,
            Step::Send(_) => None,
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
    assert!(input.contains("fixture.txt") && input.contains("\"content\":\"fixture\""));
    let BackendEvent::ApprovalRequested {
        native_request,
        kind,
        summary,
    } = &got[1]
    else {
        panic!("second event: {:?}", got[1]);
    };
    assert_eq!(*kind, ApprovalKind::FileChange);
    assert!(summary.starts_with("Write: ") && summary.ends_with("/fixture.txt"));
    assert!(
        matches!(&got[2], BackendEvent::ToolFinished { tool_id: t, ok: true, .. } if t == tool_id)
    );
    assert_eq!(
        got[3],
        BackendEvent::TextDelta {
            text: "recorded".into()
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
        parse(
            ALLOW
                .lines()
                .find(|line| line.contains("can_use_tool"))
                .unwrap()
        )["request"]["input"]["file_path"]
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
fn tool_result_output_is_bounded() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    let raw = serde_json::json!({
        "type": "user",
        "message": {
            "content": [{
                "type": "tool_result",
                "tool_use_id": "tool-1",
                "content": "x".repeat(crate::MAX_TEXT_BYTES + 1),
                "is_error": false
            }]
        }
    })
    .to_string();
    let got = events(mapper.line(&parse(&raw)));
    let [BackendEvent::ToolFinished { output, .. }] = got.as_slice() else {
        panic!("tool result: {got:?}");
    };
    assert_eq!(output.len(), crate::MAX_TEXT_BYTES);
}

#[test]
fn drain_deny_answers_every_pending_request() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    let request = ALLOW.lines().find(|l| l.contains("can_use_tool")).unwrap();
    mapper.line(&parse(request));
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
    let init = r#"{"type":"system","subtype":"init","permissionMode":"default","claude_code_version":"2.1.358"}"#;
    assert_eq!(mapper.line(&parse(init)), [Step::InitRejectedMode]);
}

#[test]
fn init_requires_the_minimum_version_but_has_no_maximum() {
    assert_eq!(MIN_CLAUDE_VERSION, (2, 1, 358));
    for (version, supported) in [("2.1.357", false), ("2.1.358", true), ("99.0.0", true)] {
        let mut mapper = Mapper::new(PermissionMode::Ask);
        let init = format!(
            r#"{{"type":"system","subtype":"init","permissionMode":"default","claude_code_version":"{version}"}}"#
        );
        let steps = mapper.line(&parse(&init));
        if supported {
            assert_eq!(steps, [Step::InitAccepted], "{version}");
        } else {
            assert_eq!(
                steps,
                [Step::InitRejectedVersion(crate::version::Unsupported {
                    minimum: MIN_CLAUDE_VERSION,
                    found: version.into()
                })]
            );
        }
    }
    for init in [
        r#"{"type":"system","subtype":"init","permissionMode":"default"}"#,
        r#"{"type":"system","subtype":"init","permissionMode":"default","claude_code_version":"unknown"}"#,
        r#"{"type":"system","subtype":"init","permissionMode":"default","claude_code_version":"not-a-version"}"#,
    ] {
        let mut mapper = Mapper::new(PermissionMode::Ask);
        assert_eq!(
            mapper.line(&parse(init)),
            [Step::InitRejectedVersion(crate::version::Unsupported {
                minimum: MIN_CLAUDE_VERSION,
                found: "unknown".into()
            })]
        );
    }
}

#[test]
fn auto_approves_native_requests_without_a_panel_event() {
    let mut mapper = Mapper::new(PermissionMode::Auto);
    let request = r#"{"type":"control_request","request_id":"request-1","request":{"subtype":"can_use_tool","tool_name":"Write","input":{"file_path":"/work/note.txt"}}}"#;
    let steps = mapper.line(&parse(request));
    let [Step::Send(line)] = steps.as_slice() else {
        panic!("Auto must answer directly without creating an approval event");
    };
    let response = parse(line);
    assert_eq!(response["type"], "control_response");
    assert_eq!(response["response"]["request_id"], "request-1");
    assert_eq!(response["response"]["response"]["behavior"], "allow");
    assert_eq!(
        response["response"]["response"]["updatedInput"]["file_path"],
        "/work/note.txt"
    );
}

#[test]
fn auth_and_version_parsers_classify_cli_values() {
    assert_eq!(
        parse_auth_status(r#"{"loggedIn":true}"#, Some(0)),
        AuthState::SignedIn
    );
    assert_eq!(
        parse_auth_status(r#"{"loggedIn":false}"#, Some(1)),
        AuthState::SignedOut
    );
    assert_eq!(
        parse_auth_status(r#"{"loggedIn":false}"#, Some(2)),
        AuthState::Unreadable
    );
    assert_eq!(
        parse_auth_status("not-json", Some(0)),
        AuthState::Unreadable
    );
    assert_eq!(
        crate::version::parse("2.1.358 (Claude Code)"),
        Some((2, 1, 358))
    );
    assert_eq!(crate::version::parse("not-version"), None);
    assert!(crate::version::check("2.1.358", MIN_CLAUDE_VERSION).is_ok());
    assert!(crate::version::check("2.1.357", MIN_CLAUDE_VERSION).is_err());
}

#[test]
fn resume_target_not_found_asks_for_a_retry_as_new() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    let line = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"startup_failure_reason":"resume_target_not_found"}"#;
    assert_eq!(mapper.line(&parse(line)), vec![Step::RetryAsNew]);
}

#[test]
fn subagent_and_unknown_lines_are_ignored() {
    let mut mapper = Mapper::new(PermissionMode::Ask);
    let sub = r#"{"type":"stream_event","parent_tool_use_id":"toolu_1","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"x"}}}"#;
    assert!(mapper.line(&parse(sub)).is_empty());
    let unknown =
        r#"{"type":"control_request","request_id":"r","request":{"subtype":"hook_callback"}}"#;
    assert!(mapper.line(&parse(unknown)).is_empty());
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
         --include-partial-messages --resume ID --permission-mode bypassPermissions"
    );
}

#[test]
fn user_message_line_shape() {
    let v = parse(&user_message("hello"));
    assert_eq!(v["type"], "user");
    assert_eq!(v["message"]["role"], "user");
    assert_eq!(v["message"]["content"], "hello");
}

fn profile(mode: &str, permission: PermissionMode) -> Profile {
    Profile {
        backend: crate::BackendName::new("claude"),
        model: None,
        workspace: Some(
            std::env::current_dir()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
        ),
        launch: sc_invoke::LaunchSpec {
            program: Some(if cfg!(windows) { "python" } else { "python3" }.into()),
            args: vec![
                "-u".into(),
                "-c".into(),
                include_str!("child.py").into(),
                mode.into(),
            ],
            ..Default::default()
        },
        permission,
    }
}

async fn opened(mode: &str, permission: PermissionMode, native_ref: Option<&str>) -> crate::Opened {
    crate::ClaudeAdapter
        .open(SessionBinding {
            session_id: SessionId(1),
            profile: profile(mode, permission),
            native_ref: native_ref.map(str::to_owned),
            env: sc_invoke::JobEnv::default(),
        })
        .await
        .unwrap()
}

async fn opened_with_invocation_log(
    mode: &str,
    permission: PermissionMode,
    native_ref: Option<&str>,
    path: &std::path::Path,
) -> crate::Opened {
    let mut profile = profile(mode, permission);
    profile
        .launch
        .args
        .push(path.to_string_lossy().into_owned());
    crate::ClaudeAdapter
        .open(SessionBinding {
            session_id: SessionId(1),
            profile,
            native_ref: native_ref.map(str::to_owned),
            env: sc_invoke::JobEnv::default(),
        })
        .await
        .unwrap()
}

async fn opened_recording(
    recording: &str,
    permission: PermissionMode,
    native_ref: Option<&str>,
) -> crate::Opened {
    let mut profile = profile("replay", permission);
    profile.launch.args.push(format!(
        "{}/tests/claude/fixtures/{recording}",
        env!("CARGO_MANIFEST_DIR")
    ));
    crate::ClaudeAdapter
        .open(SessionBinding {
            session_id: SessionId(1),
            profile,
            native_ref: native_ref.map(str::to_owned),
            env: sc_invoke::JobEnv::default(),
        })
        .await
        .unwrap()
}

async fn start(handle: &mut dyn AiSessionHandle, id: i64) -> EventStream {
    let (result, stream) = start_result(handle, id).await;
    result.unwrap();
    stream
}

async fn start_result(
    handle: &mut dyn AiSessionHandle,
    id: i64,
) -> (Result<(), sc_error::Error>, EventStream) {
    let (sink, stream) = event_channel();
    let result = handle
        .start_run(
            RunStart {
                run_id: RunId(id),
                history: vec![],
                input: "hello".into(),
            },
            sink,
        )
        .await;
    (result, stream)
}

async fn terminal(stream: &mut EventStream) -> (Vec<BackendEvent>, RunOutcome) {
    let mut events = vec![];
    loop {
        match stream.recv().await.unwrap() {
            BackendEvent::Finished(outcome) => return (events, outcome),
            event => events.push(event),
        }
    }
}

#[tokio::test]
async fn check_uses_only_auth_status_and_accepts_both_auth_paths() {
    let _guard = hexide_testing::HangGuard::new();
    for mode in ["auth_api_key", "auth_login"] {
        crate::ClaudeAdapter
            .check(&profile(mode, PermissionMode::Ask), &sc_invoke::Env::new())
            .await
            .unwrap();
        let mut session = opened(mode, PermissionMode::Auto, None).await;
        let (_, outcome) = terminal(&mut start(&mut *session.handle, 5).await).await;
        assert_eq!(outcome, RunOutcome::Completed, "{mode}");
        session.handle.close().await.unwrap();
    }
    let error = crate::ClaudeAdapter
        .check(
            &profile("auth_signed_out", PermissionMode::Ask),
            &sc_invoke::Env::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), error::CLAUDE_UNAUTHENTICATED);
    let error = crate::ClaudeAdapter
        .check(
            &profile("auth_unreadable", PermissionMode::Ask),
            &sc_invoke::Env::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), error::BACKEND_UNAVAILABLE);
    let error = crate::ClaudeAdapter
        .check(
            &profile("auth_exit_two", PermissionMode::Ask),
            &sc_invoke::Env::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), error::BACKEND_UNAVAILABLE);
    let mut invalid_launch = profile("auth_api_key", PermissionMode::Ask);
    invalid_launch.launch.program = Some("/does/not/exist".into());
    let error = crate::ClaudeAdapter
        .check(&invalid_launch, &sc_invoke::Env::new())
        .await
        .unwrap_err();
    assert_eq!(error.code(), error::BACKEND_UNAVAILABLE);
}

#[tokio::test]
async fn ask_approval_and_auto_approval_use_the_real_adapter_path() {
    let _guard = hexide_testing::HangGuard::new();
    let mut ask = opened("ask_allow", PermissionMode::Ask, None).await;
    assert!(ask.native_ref.as_deref().is_some_and(|id| id.len() == 36));
    let mut events = start(&mut *ask.handle, 1).await;
    assert!(matches!(
        events.recv().await.unwrap(),
        BackendEvent::ToolStarted { .. }
    ));
    let BackendEvent::ApprovalRequested {
        native_request,
        kind,
        ..
    } = events.recv().await.unwrap()
    else {
        panic!("Ask did not produce an approval");
    };
    assert_eq!(kind, ApprovalKind::Command);
    ask.handle
        .decide(ApprovalResolution {
            native_request,
            decision: Decision::Approve,
        })
        .await
        .unwrap();
    assert_eq!(terminal(&mut events).await.1, RunOutcome::Completed);
    ask.handle.close().await.unwrap();

    let mut auto = opened("auto", PermissionMode::Auto, None).await;
    let mut events = start(&mut *auto.handle, 2).await;
    let (events_seen, outcome) = terminal(&mut events).await;
    assert_eq!(outcome, RunOutcome::Completed);
    assert!(
        events_seen
            .iter()
            .any(|event| matches!(event, BackendEvent::ToolStarted { .. }))
    );
    assert!(
        events_seen
            .iter()
            .any(|event| matches!(event, BackendEvent::ToolFinished { ok: true, .. }))
    );
    assert!(
        !events_seen
            .iter()
            .any(|event| matches!(event, BackendEvent::ApprovalRequested { .. }))
    );
    auto.handle.close().await.unwrap();

    let mut deny = opened("ask_deny", PermissionMode::Ask, None).await;
    let mut events = start(&mut *deny.handle, 4).await;
    assert!(matches!(
        events.recv().await.unwrap(),
        BackendEvent::ToolStarted { .. }
    ));
    let BackendEvent::ApprovalRequested {
        native_request,
        kind,
        ..
    } = events.recv().await.unwrap()
    else {
        panic!("Ask did not produce an approval for Write");
    };
    assert_eq!(kind, ApprovalKind::FileChange);
    deny.handle
        .decide(ApprovalResolution {
            native_request,
            decision: Decision::Decline,
        })
        .await
        .unwrap();
    let (events, outcome) = terminal(&mut events).await;
    assert_eq!(outcome, RunOutcome::Completed);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, BackendEvent::ToolFinished { ok: false, .. })),
        "events: {events:?}"
    );
    deny.handle.close().await.unwrap();
}

#[tokio::test]
async fn malformed_child_stdout_is_skipped_and_run_completes() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("malformed_stdout", PermissionMode::Ask, None).await;
    let mut events = start(&mut *session.handle, 17).await;
    let (observed, outcome) = terminal(&mut events).await;
    assert_eq!(outcome, RunOutcome::Completed);
    assert!(observed.is_empty(), "events: {observed:?}");
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn child_read_error_finishes_active_run_and_reaps_child() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("oversized_stdout", PermissionMode::Ask, None).await;
    let (result, mut events) = start_result(&mut *session.handle, 18).await;
    assert!(result.is_err());
    assert_eq!(
        events.recv().await,
        Some(BackendEvent::Finished(RunOutcome::Unknown))
    );
}

#[tokio::test]
async fn recorded_transcripts_replay_through_the_fake_child_and_adapter() {
    let _guard = hexide_testing::HangGuard::new();

    for (fixture, expected_kind, decision) in [
        (
            "ask-allow.jsonl",
            ApprovalKind::FileChange,
            Decision::Approve,
        ),
        (
            "ask-deny.jsonl",
            ApprovalKind::FileChange,
            Decision::Decline,
        ),
    ] {
        let mut session = opened_recording(fixture, PermissionMode::Ask, None).await;
        let mut events = start(&mut *session.handle, 11).await;
        assert!(matches!(
            events.recv().await.unwrap(),
            BackendEvent::ToolStarted { .. }
        ));
        let BackendEvent::ApprovalRequested {
            native_request,
            kind,
            ..
        } = events.recv().await.unwrap()
        else {
            panic!("recorded {fixture} did not request an approval");
        };
        assert_eq!(kind, expected_kind, "{fixture}");
        session
            .handle
            .decide(ApprovalResolution {
                native_request,
                decision,
            })
            .await
            .unwrap();
        assert_eq!(
            terminal(&mut events).await.1,
            RunOutcome::Completed,
            "{fixture}"
        );
        session.handle.close().await.unwrap();
    }

    let mut auth = opened_recording("auth-failure.jsonl", PermissionMode::Ask, None).await;
    let mut events = start(&mut *auth.handle, 12).await;
    assert_eq!(
        terminal(&mut events).await.1,
        RunOutcome::Failed {
            code: error::CLAUDE_UNAUTHENTICATED
        }
    );
    auth.handle.close().await.unwrap();

    let auto_session = "0462e92d-c355-41c1-9a2b-257b6bb8241b";
    for (fixture, native_ref) in [
        ("auto-new.jsonl", None),
        ("auto-resume.jsonl", Some(auto_session)),
    ] {
        let transcript = if fixture == "auto-new.jsonl" {
            AUTO_NEW
        } else {
            AUTO_RESUME
        };
        let frames: Vec<Value> = transcript.lines().map(parse).collect();
        assert!(
            !frames
                .iter()
                .any(|frame| frame["type"] == "control_request")
        );
        assert!(frames.iter().any(|frame| {
            frame["type"] == "system"
                && frame["subtype"] == "init"
                && frame["permissionMode"] == "bypassPermissions"
                && frame["claude_code_version"] == "2.1.358"
        }));
        assert!(frames.iter().any(|frame| {
            frame["type"] == "assistant"
                && frame["message"]["content"]
                    .as_array()
                    .is_some_and(|content| content.iter().any(|block| block["type"] == "tool_use"))
        }));
        let mut auto = opened_recording(fixture, PermissionMode::Auto, native_ref).await;
        let mut events = start(&mut *auto.handle, 13).await;
        let (observed, outcome) = terminal(&mut events).await;
        assert_eq!(outcome, RunOutcome::Completed, "{fixture}");
        assert!(
            observed
                .iter()
                .any(|event| matches!(event, BackendEvent::ToolStarted { .. }))
        );
        assert!(
            observed
                .iter()
                .any(|event| matches!(event, BackendEvent::ToolFinished { ok: true, .. }))
        );
        assert!(
            !observed
                .iter()
                .any(|event| matches!(event, BackendEvent::ApprovalRequested { .. }))
        );
        auto.handle.close().await.unwrap();
    }
}

#[tokio::test]
async fn a_real_two_turn_auto_process_reports_init_and_completes_each_run() {
    let _guard = hexide_testing::HangGuard::new();
    let frames: Vec<Value> = AUTO_TWO_TURN.lines().map(parse).collect();
    let inits: Vec<_> = frames
        .iter()
        .filter(|frame| frame["type"] == "system" && frame["subtype"] == "init")
        .collect();
    assert_eq!(inits.len(), 2);
    assert!(inits.iter().all(|frame| {
        frame["permissionMode"] == "bypassPermissions" && frame["claude_code_version"] == "2.1.358"
    }));
    assert_eq!(
        frames
            .iter()
            .filter(|frame| frame["type"] == "result")
            .count(),
        2
    );
    assert!(
        !frames
            .iter()
            .any(|frame| frame["type"] == "control_request")
    );

    let mut session = opened_recording("auto-two-turn.jsonl", PermissionMode::Auto, None).await;
    for run_id in [21, 22] {
        let mut events = start(&mut *session.handle, run_id).await;
        let (observed, outcome) = terminal(&mut events).await;
        assert_eq!(outcome, RunOutcome::Completed, "run {run_id}");
        assert!(
            observed
                .iter()
                .any(|event| matches!(event, BackendEvent::ToolStarted { .. }))
        );
        assert!(
            observed
                .iter()
                .any(|event| matches!(event, BackendEvent::ToolFinished { ok: true, .. }))
        );
        assert!(
            !observed
                .iter()
                .any(|event| matches!(event, BackendEvent::ApprovalRequested { .. }))
        );
    }
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn unauthenticated_run_does_not_start_the_stream_session() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("auth_signed_out", PermissionMode::Ask, None).await;
    let (sink, _stream) = event_channel();
    let error = session
        .handle
        .start_run(
            RunStart {
                run_id: RunId(1),
                history: vec![],
                input: "must not start".into(),
            },
            sink,
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), error::CLAUDE_UNAUTHENTICATED);
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn auth_probe_spawn_failure_replies_without_stopping_the_actor() {
    let _guard = hexide_testing::HangGuard::new();
    let dir = tempfile::tempdir().unwrap();
    let mut profile = profile("unused", PermissionMode::Ask);
    profile.launch.program = Some(
        dir.path()
            .join("missing-claude")
            .to_string_lossy()
            .into_owned(),
    );
    let mut session = crate::ClaudeAdapter
        .open(SessionBinding {
            session_id: SessionId(1),
            profile,
            native_ref: None,
            env: sc_invoke::JobEnv::default(),
        })
        .await
        .unwrap();

    for run_id in [1, 2] {
        let (result, _) = start_result(&mut *session.handle, run_id).await;
        assert_eq!(result.unwrap_err().code(), error::BACKEND_UNAVAILABLE);
    }
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn signed_out_start_records_auth_probe_without_spawning_run_child() {
    let _guard = hexide_testing::HangGuard::new();
    let dir = tempfile::tempdir().unwrap();
    let invocation_log = dir.path().join("invocations.jsonl");
    let mut session = opened_with_invocation_log(
        "record_signed_out",
        PermissionMode::Ask,
        None,
        &invocation_log,
    )
    .await;

    let (result, _) = start_result(&mut *session.handle, 1).await;
    assert_eq!(result.unwrap_err().code(), error::CLAUDE_UNAUTHENTICATED);
    let calls: Vec<Vec<String>> = std::fs::read_to_string(&invocation_log)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(calls, [vec!["auth".to_owned(), "status".to_owned()]]);
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn api_retry_auth_failure_reaps_child_before_next_run() {
    let _guard = hexide_testing::HangGuard::new();
    let dir = tempfile::tempdir().unwrap();
    let invocation_log = dir.path().join("invocations.jsonl");
    let mut session =
        opened_with_invocation_log("api_retry_wait", PermissionMode::Ask, None, &invocation_log)
            .await;

    let mut first = start(&mut *session.handle, 1).await;
    assert_eq!(
        terminal(&mut first).await.1,
        RunOutcome::Failed {
            code: error::CLAUDE_UNAUTHENTICATED
        }
    );

    let mut second = start(&mut *session.handle, 2).await;
    let (events, outcome) = terminal(&mut second).await;
    assert_eq!(outcome, RunOutcome::Completed);
    assert!(events.iter().any(|event| matches!(
        event,
        BackendEvent::TextDelta { text } if text == "fresh child"
    )));

    let calls: Vec<Vec<String>> = std::fs::read_to_string(&invocation_log)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.first().is_some_and(|arg| arg == "-p"))
            .count(),
        2,
        "run child argv records: {calls:?}"
    );
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn old_or_missing_init_version_fails_and_newer_version_runs() {
    let _guard = hexide_testing::HangGuard::new();
    for mode in ["version_below", "version_missing", "version_malformed"] {
        let mut session = opened(mode, PermissionMode::Ask, None).await;
        let (result, _events) = start_result(&mut *session.handle, 1).await;
        let error = result.unwrap_err();
        assert_eq!(error.code(), error::BACKEND_VERSION_UNSUPPORTED);
        let fields = error.fields();
        let found = if mode == "version_below" {
            "2.1.357"
        } else {
            "unknown"
        };
        assert_eq!(
            fields.message,
            format!(
                "the `claude` backend version `{found}` is below the supported minimum `2.1.358`"
            )
        );
        assert_eq!(fields.hints, ["install claude >= 2.1.358"]);
        let details: std::collections::HashMap<_, _> = fields.details.into_iter().collect();
        assert_eq!(details["backend"], sc_error::Field::Text("claude".into()));
        assert_eq!(details["minimum"], sc_error::Field::Text("2.1.358".into()));
        assert_eq!(details["found"], sc_error::Field::Text(found.into()));
        session.handle.close().await.unwrap();
    }
    let mut session = opened(
        "version_above",
        PermissionMode::Ask,
        Some("stored-native-id"),
    )
    .await;
    let mut events = start(&mut *session.handle, 3).await;
    assert!(matches!(
        events.recv().await.unwrap(),
        BackendEvent::ToolStarted { .. }
    ));
    let BackendEvent::ApprovalRequested { native_request, .. } = events.recv().await.unwrap()
    else {
        panic!("resumed Ask run did not emit approval");
    };
    session
        .handle
        .decide(ApprovalResolution {
            native_request,
            decision: Decision::Approve,
        })
        .await
        .unwrap();
    assert_eq!(terminal(&mut events).await.1, RunOutcome::Completed);
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn missing_resume_retries_once_as_new_with_the_stored_id() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("resume_missing", PermissionMode::Ask, Some("stored-id")).await;
    let mut events = start(&mut *session.handle, 1).await;
    let (events, outcome) = terminal(&mut events).await;
    assert_eq!(outcome, RunOutcome::Completed);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, BackendEvent::TextDelta { text } if text == "done")),
        "events: {events:?}"
    );
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn resumed_ask_process_accepts_write_approval_on_its_second_turn() {
    let _guard = hexide_testing::HangGuard::new();
    const NATIVE_REF: &str = "d8104d9e-7a71-4cd0-8b5f-85eab5031b0a";

    // Captured from real Claude Code 2.1.358. A first process created the session;
    // this transcript is the second process, launched with --resume, completing a
    // read-only turn and then requesting a Write approval in the same process.
    let frames: Vec<Value> = RESUMED_ASK_TWO_TURN.lines().map(parse).collect();
    let inits: Vec<_> = frames
        .iter()
        .filter(|frame| frame["type"] == "system" && frame["subtype"] == "init")
        .collect();
    assert_eq!(inits.len(), 2);
    assert!(inits.iter().all(|frame| {
        frame["session_id"] == NATIVE_REF
            && frame["permissionMode"] == "default"
            && frame["claude_code_version"] == "2.1.358"
    }));
    assert!(frames.iter().any(|frame| {
        frame["type"] == "control_request"
            && frame["request"]["subtype"] == "can_use_tool"
            && frame["request"]["tool_name"] == "Write"
    }));

    let mut session = opened_recording(
        "resumed-ask-two-turn.jsonl",
        PermissionMode::Ask,
        Some(NATIVE_REF),
    )
    .await;
    let mut first = start(&mut *session.handle, 31).await;
    let (_, first_outcome) = terminal(&mut first).await;
    assert_eq!(first_outcome, RunOutcome::Completed);

    let mut second = start(&mut *session.handle, 32).await;
    let mut before_finished = Vec::new();
    let approval = loop {
        match second.recv().await.unwrap() {
            BackendEvent::ApprovalRequested {
                native_request,
                kind,
                summary,
            } => {
                assert_eq!(kind, ApprovalKind::FileChange);
                assert!(summary.contains("note.txt"), "summary: {summary}");
                break native_request;
            }
            BackendEvent::Finished(outcome) => {
                panic!("resumed approval turn finished early: {outcome:?}; {before_finished:?}");
            }
            event => before_finished.push(event),
        }
    };
    session
        .handle
        .decide(ApprovalResolution {
            native_request: approval,
            decision: Decision::Approve,
        })
        .await
        .unwrap();
    let (events, outcome) = terminal(&mut second).await;
    assert_eq!(outcome, RunOutcome::Completed);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, BackendEvent::ToolFinished { ok: true, .. })),
        "events: {events:?}"
    );
    session.handle.close().await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn interrupt_terminates_once_and_rejects_a_new_run_while_the_child_lives() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("ignore_term", PermissionMode::Ask, None).await;
    let mut stream = start(&mut *session.handle, 1).await;
    assert_eq!(
        stream.recv().await.unwrap(),
        BackendEvent::TextDelta {
            text: "partial".into()
        }
    );
    assert!(matches!(
        stream.recv().await.unwrap(),
        BackendEvent::ApprovalRequested { .. }
    ));
    session.handle.interrupt(RunId(1)).await.unwrap();
    let (events, outcome) = terminal(&mut stream).await;
    assert_eq!(outcome, RunOutcome::Interrupted);
    assert!(events.is_empty());
    session.handle.interrupt(RunId(1)).await.unwrap();
    let (sink, _) = event_channel();
    let error = session
        .handle
        .start_run(
            RunStart {
                run_id: RunId(2),
                history: vec![],
                input: "blocked".into(),
            },
            sink,
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), error::COMMAND_CONFLICT);
    session.handle.close().await.unwrap();
    assert!(
        stream.recv().await.is_none(),
        "only one terminal event is emitted"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn result_before_interrupt_keeps_one_completed_terminal() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("result_then_wait", PermissionMode::Ask, None).await;
    let mut stream = start(&mut *session.handle, 1).await;
    let (_, outcome) = terminal(&mut stream).await;
    assert_eq!(outcome, RunOutcome::Completed);
    session.handle.interrupt(RunId(1)).await.unwrap();
    session.handle.close().await.unwrap();
    assert!(
        stream.recv().await.is_none(),
        "only one terminal event is emitted"
    );
}
