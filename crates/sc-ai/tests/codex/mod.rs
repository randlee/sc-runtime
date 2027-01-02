use super::*;
use crate::{
    AiSessionHandle, ApprovalResolution, BackendEvent, BackendName, Decision, EventStream, RunId,
    RunOutcome, RunStart, SessionId, event_channel,
};

fn profile(mode: &str, argument: Option<&str>) -> Profile {
    profile_with_permission(mode, argument, crate::PermissionMode::Ask)
}

fn profile_with_permission(
    mode: &str,
    argument: Option<&str>,
    permission: crate::PermissionMode,
) -> Profile {
    let mut args = vec![
        "-u".into(),
        "-c".into(),
        include_str!("child.py").into(),
        mode.into(),
    ];
    args.extend(argument.map(str::to_owned));
    Profile {
        backend: BackendName::new("codex"),
        model: None,
        workspace: Some(
            std::env::current_dir()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
        ),
        launch: sc_invoke::LaunchSpec {
            program: Some(if cfg!(windows) { "python" } else { "python3" }.into()),
            args,
            ..Default::default()
        },
        permission,
    }
}
async fn opened(mode: &str, argument: Option<&str>, native_ref: Option<String>) -> Opened {
    CodexAdapter
        .open(SessionBinding {
            session_id: SessionId(1),
            profile: profile(mode, argument),
            native_ref,
            env: sc_invoke::JobEnv::default(),
        })
        .await
        .unwrap()
}

async fn opened_with_permission(
    mode: &str,
    permission: crate::PermissionMode,
    native_ref: Option<String>,
) -> Opened {
    CodexAdapter
        .open(SessionBinding {
            session_id: SessionId(1),
            profile: profile_with_permission(mode, None, permission),
            native_ref,
            env: sc_invoke::JobEnv::default(),
        })
        .await
        .unwrap()
}
async fn start(handle: &mut dyn AiSessionHandle, id: i64, input: &str) -> EventStream {
    let (sink, stream) = event_channel();
    handle
        .start_run(
            RunStart {
                run_id: RunId(id),
                history: vec![],
                input: input.into(),
            },
            sink,
        )
        .await
        .unwrap();
    stream
}
async fn terminal(stream: &mut EventStream) -> (Vec<BackendEvent>, RunOutcome) {
    let mut events = vec![];
    loop {
        let event = stream.recv().await.unwrap();
        if let BackendEvent::Finished(outcome) = event {
            return (events, outcome);
        }
        events.push(event);
    }
}

#[tokio::test]
async fn native_thread_is_reused_and_resumed_with_allocated_request_ids_and_bounded_tools() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("bounded", None, None).await;
    assert_eq!(session.native_ref.as_deref(), Some("native-thread"));
    for id in 1..=2 {
        let mut stream = start(&mut *session.handle, id, "hello").await;
        let (events, outcome) = terminal(&mut stream).await;
        assert_eq!(outcome, RunOutcome::Completed);
        assert_eq!(
            events[0],
            BackendEvent::TextDelta {
                text: "hello".into()
            }
        );
        let BackendEvent::ToolFinished { output, ok, .. } = &events[2] else {
            panic!("tool output missing")
        };
        assert!(*ok);
        assert!(output.len() <= crate::MAX_TEXT_BYTES);
        assert_eq!(output, &"é".repeat(2000));
        assert_eq!(events.len(), 5);
        assert!(
            matches!(&events[4], BackendEvent::ToolFinished { tool_id, ok: true, output } if tool_id == "second-tool" && output == "second output")
        );
    }
    session.handle.close().await.unwrap();
    let mut resumed = opened("normal", None, session.native_ref).await;
    assert_eq!(
        terminal(&mut start(&mut *resumed.handle, 3, "later").await)
            .await
            .1,
        RunOutcome::Completed
    );
    resumed.handle.close().await.unwrap();
}

#[tokio::test]
async fn check_probes_authentication_and_launch_defaults_require_an_explicit_workspace() {
    let _guard = hexide_testing::HangGuard::new();
    CodexAdapter
        .check(&profile("normal", None), &sc_invoke::Env::new())
        .await
        .unwrap();
    let error = CodexAdapter
        .check(&profile("unauth", None), &sc_invoke::Env::new())
        .await
        .unwrap_err();
    assert_eq!(error.code(), crate::error::CODEX_UNAUTHENTICATED);
    let mut p = profile("normal", None);
    p.launch = Default::default();
    let spec = launch(&p).unwrap();
    assert_eq!(spec.program.as_deref(), Some("codex"));
    assert_eq!(spec.args, ["app-server"]);
    p.workspace = None;
    assert!(CodexAdapter.validate_profile(&p).is_err());
    p.workspace = Some("relative".into());
    assert!(CodexAdapter.validate_profile(&p).is_err());
}

#[tokio::test]
async fn start_and_resume_send_policy_for_ask_and_auto() {
    let _guard = hexide_testing::HangGuard::new();
    for (permission, native_ref) in [
        (crate::PermissionMode::Ask, None),
        (crate::PermissionMode::Ask, Some("native-thread".into())),
        (crate::PermissionMode::Auto, None),
        (crate::PermissionMode::Auto, Some("native-thread".into())),
    ] {
        let mode = if permission == crate::PermissionMode::Auto {
            "policy_auto"
        } else {
            "policy_ask"
        };
        let mut session = opened_with_permission(mode, permission, native_ref).await;
        session.handle.close().await.unwrap();
    }
}

#[tokio::test]
async fn codex_minimum_version_is_read_from_initialize_user_agent() {
    let _guard = hexide_testing::HangGuard::new();
    for (mode, expected) in [
        ("version_below", Some("0.179.9")),
        ("version_equal", None),
        ("version_equal_with_terminal", None),
        ("version_below_with_terminal", Some("0.179.9")),
        ("version_missing_with_terminal", Some("unknown")),
        ("version_above", None),
        ("version_malformed", Some("unknown")),
        ("version_missing", Some("unknown")),
    ] {
        let result = CodexAdapter
            .check(&profile(mode, None), &sc_invoke::Env::new())
            .await;
        if let Some(found) = expected {
            let error = result.unwrap_err();
            assert_eq!(error.code(), crate::error::BACKEND_VERSION_UNSUPPORTED);
            assert_eq!(
                error.fields().details,
                [
                    ("backend", "codex".into()),
                    ("minimum", "0.180.0".into()),
                    ("found", found.into()),
                ]
            );
        } else {
            result.unwrap();
        }
    }
}

#[tokio::test]
async fn auto_approval_is_answered_without_emitting_a_panel_request() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session =
        opened_with_permission("auto_approval", crate::PermissionMode::Auto, None).await;
    let (events, outcome) = terminal(&mut start(&mut *session.handle, 1, "auto").await).await;
    assert_eq!(outcome, RunOutcome::Completed);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, BackendEvent::ToolStarted { .. }))
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, BackendEvent::ToolFinished { .. }))
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, BackendEvent::ApprovalRequested { .. }))
    );
    session.handle.close().await.unwrap();
}

#[test]
fn effective_cwd_prefers_launch_and_falls_back_to_workspace() {
    let explicit = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut configured = profile("normal", None);
    configured.workspace = Some(workspace.path().to_string_lossy().into_owned());
    configured.launch.cwd = Some(explicit.path().to_owned());
    assert_eq!(configured.effective_cwd(), Some(explicit.path()));
    assert_eq!(
        launch(&configured).unwrap().cwd.as_deref(),
        Some(explicit.path())
    );
    configured.launch.cwd = None;
    assert_eq!(configured.effective_cwd(), Some(workspace.path()));
    assert_eq!(
        launch(&configured).unwrap().cwd.as_deref(),
        Some(workspace.path())
    );
    configured.workspace = None;
    assert!(configured.effective_cwd().is_none());
    assert!(launch(&configured).is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn approvals_are_one_time_native_replies_acknowledged_only_on_item_completed() {
    let _guard = hexide_testing::HangGuard::new();
    for decision in [Decision::Approve, Decision::Decline] {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("control");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let mut session = opened("approval", socket.to_str(), None).await;
        let mut stream = start(&mut *session.handle, 1, "approval").await;
        assert!(matches!(
            stream.recv().await.unwrap(),
            BackendEvent::ToolStarted { .. }
        ));
        let BackendEvent::ApprovalRequested { native_request, .. } = stream.recv().await.unwrap()
        else {
            panic!("approval missing")
        };
        let resolution = ApprovalResolution {
            native_request,
            decision,
        };
        let repeated = resolution.clone();
        let task = tokio::spawn(async move {
            let result = session.handle.decide(resolution).await;
            (session, result)
        });
        let (mut control, _) = listener.accept().await.unwrap();
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut evidence = [0; 8];
        control.read_exact(&mut evidence).await.unwrap();
        assert_eq!(&evidence, b"resolved");
        assert!(
            !task.is_finished(),
            "resolved is not item/completed acknowledgement"
        );
        control.write_all(b"!").await.unwrap();
        let (mut session, result) = task.await.unwrap();
        result.unwrap();
        assert!(session.handle.decide(repeated.clone()).await.is_err());
        let (events, outcome) = terminal(&mut stream).await;
        assert_eq!(outcome, RunOutcome::Completed);
        assert_eq!(events.len(), 1); // unsupported request made no card
        assert!(matches!(events[0], BackendEvent::ToolFinished { .. }));
        session.handle.close().await.unwrap();
        let mut next_generation = opened("approval", socket.to_str(), session.native_ref).await;
        let mut fresh = start(&mut *next_generation.handle, 2, "fresh").await;
        assert!(matches!(
            fresh.recv().await.unwrap(),
            BackendEvent::ToolStarted { .. }
        ));
        let BackendEvent::ApprovalRequested { native_request, .. } = fresh.recv().await.unwrap()
        else {
            panic!("fresh approval missing")
        };
        assert_ne!(native_request, repeated.native_request);
        assert!(next_generation.handle.decide(repeated).await.is_err());
        let task = tokio::spawn(async move {
            let result = next_generation
                .handle
                .decide(ApprovalResolution {
                    native_request,
                    decision,
                })
                .await;
            (next_generation, result)
        });
        let (mut control, _) = listener.accept().await.unwrap();
        control.read_exact(&mut evidence).await.unwrap();
        control.write_all(b"!").await.unwrap();
        let (mut next_generation, result) = task.await.unwrap();
        result.unwrap();
        assert_eq!(terminal(&mut fresh).await.1, RunOutcome::Completed);
        next_generation.handle.close().await.unwrap();
    }
}

#[tokio::test]
async fn native_stop_preserves_partial_events_and_known_rejection_allows_a_later_turn() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("stop", None, None).await;
    let mut stream = start(&mut *session.handle, 1, "hello").await;
    assert_eq!(
        stream.recv().await.unwrap(),
        BackendEvent::TextDelta {
            text: "partial".into()
        }
    );
    session.handle.interrupt(RunId(1)).await.unwrap();
    assert_eq!(terminal(&mut stream).await.1, RunOutcome::Interrupted);
    session.handle.close().await.unwrap();
    let mut session = opened("normal", None, None).await;
    assert_eq!(
        terminal(&mut start(&mut *session.handle, 2, "reject").await)
            .await
            .1,
        RunOutcome::Failed {
            code: crate::error::BACKEND_UNAVAILABLE
        }
    );
    assert_eq!(
        terminal(&mut start(&mut *session.handle, 3, "accepted").await)
            .await
            .1,
        RunOutcome::Completed
    );
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn child_exit_mid_turn_or_approval_is_unknown_without_redispatch() {
    let _guard = hexide_testing::HangGuard::new();
    for mode in ["exit_turn", "exit_approval"] {
        let mut session = opened(mode, None, None).await;
        let (events, outcome) = terminal(&mut start(&mut *session.handle, 1, "hello").await).await;
        assert_eq!(outcome, RunOutcome::Unknown);
        if mode == "exit_approval" {
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, BackendEvent::ApprovalRequested { .. }))
            );
        }
        let error = session.handle.close().await.unwrap_err();
        assert_eq!(error.code(), crate::error::BACKEND_UNAVAILABLE);
        let (sink, _) = event_channel();
        assert!(
            session
                .handle
                .start_run(
                    RunStart {
                        run_id: RunId(2),
                        history: vec![],
                        input: "no resend".into()
                    },
                    sink
                )
                .await
                .is_err()
        );
    }
}

#[test]
fn output_truncation_preserves_utf8_and_marks_the_bound() {
    let output = crate::adapter::bounded(&"é".repeat(crate::MAX_TEXT_BYTES));
    assert!(output.len() <= crate::MAX_TEXT_BYTES);
    assert!(output.ends_with("\n[truncated]"));
}

#[tokio::test]
async fn turn_started_before_response_releases_native_interrupt() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("early", None, None).await;
    let mut stream = start(&mut *session.handle, 1, "hello").await;
    assert_eq!(
        stream.recv().await.unwrap(),
        BackendEvent::TextDelta {
            text: "partial".into()
        }
    );
    session.handle.interrupt(RunId(1)).await.unwrap();
    assert_eq!(terminal(&mut stream).await.1, RunOutcome::Interrupted);
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn withdrawn_native_request_is_never_answered() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("clear", None, None).await;
    let mut stream = start(&mut *session.handle, 1, "hello").await;
    assert!(matches!(
        stream.recv().await.unwrap(),
        BackendEvent::ToolStarted { .. }
    ));
    let BackendEvent::ApprovalRequested { native_request, .. } = stream.recv().await.unwrap()
    else {
        panic!("approval missing")
    };
    assert_eq!(
        stream.recv().await.unwrap(),
        BackendEvent::TextDelta {
            text: "cleared".into()
        }
    );
    assert!(
        session
            .handle
            .decide(ApprovalResolution {
                native_request,
                decision: Decision::Approve
            })
            .await
            .is_err()
    );
    session.handle.interrupt(RunId(1)).await.unwrap();
    assert_eq!(terminal(&mut stream).await.1, RunOutcome::Interrupted);
    session.handle.close().await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn a_profile_without_env_settings_or_arguments_launches_and_is_reaped() {
    let _guard = hexide_testing::HangGuard::new();
    let mut configured = profile("normal", None);
    configured.launch = sc_invoke::LaunchSpec {
        program: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/codex/child.py").into()),
        ..Default::default()
    };
    let mut session = CodexAdapter
        .open(SessionBinding {
            session_id: SessionId(1),
            profile: configured,
            native_ref: None,
            env: sc_invoke::JobEnv::default(),
        })
        .await
        .unwrap();
    assert_eq!(
        terminal(&mut start(&mut *session.handle, 1, "hello").await)
            .await
            .1,
        RunOutcome::Completed
    );
    session.handle.close().await.unwrap();
}

#[tokio::test]
#[ignore = "requires an authenticated Codex app-server installation"]
async fn live_codex_two_turns_share_native_thread_and_persist_history() {
    let _guard = hexide_testing::HangGuard::new();
    let dir = tempfile::tempdir().unwrap();
    let configured = Profile {
        backend: BackendName::new("codex"),
        model: None,
        launch: sc_invoke::LaunchSpec::default(),
        workspace: Some(dir.path().to_string_lossy().into_owned()),
        permission: crate::PermissionMode::Ask,
    };
    let env = hexide_testing::declared_env(&[
        "HOME",
        "PATH",
        "CODEX_HOME",
        "USERPROFILE",
        "APPDATA",
        "SYSTEMROOT",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NO_PROXY",
        "SSL_CERT_FILE",
    ]);
    let mut session = CodexAdapter
        .open(SessionBinding {
            session_id: SessionId(1),
            profile: configured.clone(),
            native_ref: None,
            env: sc_invoke::JobEnv::new(env.clone()),
        })
        .await
        .expect("live probe requires a reachable authenticated Codex installation");
    let thread = session.native_ref.as_ref().unwrap().clone();
    for id in 1..=2 {
        let mut stream = start(
            &mut *session.handle,
            id,
            "Reply with a brief greeting. Do not use tools or read files.",
        )
        .await;
        loop {
            match stream.recv().await.expect("live event stream") {
                BackendEvent::Finished(outcome) => {
                    assert_eq!(outcome, RunOutcome::Completed);
                    break;
                }
                BackendEvent::ApprovalRequested { .. } => {
                    panic!("live greeting unexpectedly requested approval")
                }
                _ => {}
            }
        }
        assert_eq!(session.native_ref.as_ref(), Some(&thread));
    }
    // Read the real persisted history through a second supervised app-server.
    let mut inspector =
        wire::Wire::connect(&launch(&configured).unwrap(), env, CancellationToken::new())
            .await
            .unwrap();
    let history = inspector
        .call(
            "thread/read",
            serde_json::json!({"threadId":thread,"includeTurns":true}),
        )
        .await
        .unwrap();
    assert_eq!(
        history
            .pointer("/thread/id")
            .and_then(serde_json::Value::as_str),
        Some(thread.as_str())
    );
    let turns = history
        .pointer("/thread/turns")
        .and_then(serde_json::Value::as_array)
        .expect("native turn history");
    assert_eq!(turns.len(), 2);
    assert_ne!(turns[0]["id"], turns[1]["id"]);
    assert!(turns.iter().all(|turn| turn["status"] == "completed"));
    eprintln!("live Codex thread={thread} turns={}", turns.len());
    inspector.close().await.unwrap();
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn actor_returns_first_wire_or_receive_error_after_unknown_and_reaping() {
    let _guard = hexide_testing::HangGuard::new();
    for mode in ["malformed", "bad_delta"] {
        let mut session = opened(mode, None, None).await;
        let mut stream = start(&mut *session.handle, 1, "hello").await;
        assert_eq!(terminal(&mut stream).await.1, RunOutcome::Unknown);
        let error = session.handle.close().await.unwrap_err();
        assert_eq!(error.code(), crate::error::BACKEND_UNAVAILABLE);
        let source = std::error::Error::source(&error);
        if mode == "malformed" {
            assert!(source.unwrap().to_string().contains("EOF while parsing"));
        } else {
            assert!(source.is_none());
        }
    }
}

#[tokio::test]
async fn bound_turn_rejects_overlapping_start_and_keeps_original_sink() {
    let _guard = hexide_testing::HangGuard::new();
    let mut session = opened("stop", None, None).await;
    let mut original = start(&mut *session.handle, 1, "hello").await;
    // The peer emits this only after the turn/start reply and turn/started.
    assert_eq!(
        original.recv().await.unwrap(),
        BackendEvent::TextDelta {
            text: "partial".into()
        }
    );
    let (sink, mut rejected) = event_channel();
    let error = session
        .handle
        .start_run(
            RunStart {
                run_id: RunId(2),
                history: vec![],
                input: "overlap".into(),
            },
            sink,
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), crate::error::COMMAND_CONFLICT);
    assert!(rejected.recv().await.is_none());
    session.handle.interrupt(RunId(1)).await.unwrap();
    assert_eq!(terminal(&mut original).await.1, RunOutcome::Interrupted);
    session.handle.close().await.unwrap();
}

#[tokio::test]
async fn check_and_open_keep_the_initialize_error_after_supervised_cleanup() {
    let _guard = hexide_testing::HangGuard::new();
    for mode in ["unauth", "bad_initialize"] {
        let check = CodexAdapter
            .check(&profile(mode, None), &sc_invoke::Env::new())
            .await
            .unwrap_err();
        let open = CodexAdapter
            .open(SessionBinding {
                session_id: SessionId(1),
                profile: profile(mode, None),
                native_ref: None,
                env: sc_invoke::JobEnv::default(),
            })
            .await
            .err()
            .expect("initialization must fail");
        for error in [check, open] {
            if mode == "unauth" {
                assert_eq!(error.code(), crate::error::CODEX_UNAUTHENTICATED);
            } else {
                assert_eq!(error.code(), crate::error::BACKEND_UNAVAILABLE);
                assert!(
                    std::error::Error::source(&error)
                        .unwrap()
                        .to_string()
                        .contains("EOF while parsing")
                );
            }
        }
    }
}

#[tokio::test]
async fn open_keeps_thread_error_when_cleanup_also_fails() {
    let _guard = hexide_testing::HangGuard::new();
    for native_ref in [None, Some("native-thread".to_owned())] {
        let binding = SessionBinding {
            session_id: SessionId(1),
            profile: profile("bad_open", None),
            native_ref,
            env: sc_invoke::JobEnv::default(),
        };
        let error = open_with_close(binding, async |wire| {
            wire.close().await.unwrap();
            Err(sc_invoke::codes::invalid_spec("private cleanup message"))
        })
        .await
        .err()
        .expect("malformed thread response");
        assert_eq!(error.code(), crate::error::BACKEND_UNAVAILABLE);
        assert!(
            std::error::Error::source(&error)
                .unwrap()
                .is::<serde_json::Error>()
        );
        assert!(
            error
                .fields()
                .details
                .contains(&("close_error", sc_invoke::codes::INVALID_SPEC.wire().into()))
        );
    }
}
