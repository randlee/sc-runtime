use super::*;

#[tokio::test]
async fn tool_output_is_persisted_with_public_ids_and_legacy_events_default_empty() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::new(vec![
        BackendEvent::ToolStarted {
            tool_id: "private-native-id".into(),
            name: "commandExecution".into(),
            input: "echo safe".into(),
        },
        BackendEvent::ToolFinished {
            tool_id: "private-native-id".into(),
            ok: true,
            output: "safe output".into(),
        },
        BackendEvent::Finished(RunOutcome::Completed),
    ]);
    let ai = service(db, fixture).await;
    let id = create(&ai).await.session_id;
    ai.send(send(id, "tool", "run tool")).await.unwrap();
    wait(&ai, id, |s| {
        s.runs
            .last()
            .is_some_and(|r| r.state == RunState::Completed)
    })
    .await;
    let rows = events(&ai, id).await;
    assert!(rows.iter().any(|row| row.payload
        == EventPayload::ToolFinished {
            tool_id: 1,
            ok: true,
            output: "safe output".into(),
        }));
    let legacy: EventPayload = serde_json::from_value(serde_json::json!({
        "kind":"tool_finished", "data":{"tool_id":1,"ok":true}
    }))
    .unwrap();
    assert_eq!(
        legacy,
        EventPayload::ToolFinished {
            tool_id: 1,
            ok: true,
            output: String::new()
        }
    );
    assert!(
        !serde_json::to_string(&rows)
            .unwrap()
            .contains("private-native-id")
    );
}

struct ProbeEnv {
    fixture: FixtureAdapter,
    seen: Arc<Mutex<Vec<sc_invoke::Env>>>,
}
#[async_trait::async_trait]
impl AiAdapter for ProbeEnv {
    fn capabilities(&self) -> Capabilities {
        self.fixture.capabilities()
    }
    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error> {
        self.seen.lock().unwrap().push(env.clone());
        self.fixture.check(profile, env).await
    }
    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        self.fixture.open(binding).await
    }
}

#[tokio::test]
async fn create_and_doctor_receive_resolved_named_source_map_and_passthrough() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let mut configured = profile();
    configured.launch.env_source = Some(sc_invoke::EnvSourceName::new("fixture-source").unwrap());
    configured.launch.cwd = Some(std::env::current_dir().unwrap());
    configured.launch.env_passthrough = vec!["PATH".into()];
    configured.launch.env = sc_invoke::JobEnv::new(BTreeMap::from([(
        "JOB_SECRET".into(),
        "fixture-value".into(),
    )]));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let adapter = ProbeEnv {
        fixture: FixtureAdapter::default(),
        seen: seen.clone(),
    };
    let mut sources = sc_invoke::EnvSources::new();
    sources.register(Box::new(Source)).unwrap();
    let ai = Ai::new(
        db,
        BTreeMap::from([("local".into(), configured)]),
        AdapterRegistry::new().with(BackendName::new("consumer-backend"), Arc::new(adapter)),
        sources,
        Arc::new(Host::default()),
    )
    .await
    .unwrap();
    create(&ai).await;
    let findings = Doctor::check(&ai).await;
    assert_eq!(findings[0].level, DoctorLevel::Ok);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    for env in seen.iter() {
        assert_eq!(env["JOB_SECRET"], "fixture-value");
        assert_eq!(env["SOURCE_SECRET"], "source-private-value");
        assert_eq!(env["PATH"], std::env::var("PATH").unwrap());
    }
}

async fn native_service(db: SharedDb, mode: &str) -> Ai<SharedDb> {
    native_service_with_argument(db, mode, None).await
}
async fn native_service_with_argument(
    db: SharedDb,
    mode: &str,
    argument: Option<String>,
) -> Ai<SharedDb> {
    let cwd = std::env::current_dir()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let configured = Profile {
        permission: crate::PermissionMode::Ask,
        backend: BackendName::new("codex"),
        model: None,
        workspace: Some(cwd.clone()),
        launch: sc_invoke::LaunchSpec {
            program: Some(if cfg!(windows) { "python" } else { "python3" }.into()),
            args: vec![
                "-u".into(),
                "-c".into(),
                include_str!("../codex/child.py").into(),
                mode.into(),
                argument.unwrap_or(cwd),
            ],
            env_source: Some(sc_invoke::EnvSourceName::new("fixture-source").unwrap()),
            env_passthrough: vec!["PATH".into()],
            env: sc_invoke::JobEnv::new(BTreeMap::from([(
                "JOB_SECRET".into(),
                "fixture-value".into(),
            )])),
            ..Default::default()
        },
    };
    let mut sources = sc_invoke::EnvSources::new();
    sources.register(Box::new(Source)).unwrap();
    Ai::new(
        db,
        BTreeMap::from([("local".into(), configured)]),
        AdapterRegistry::new().with(BackendName::new("codex"), Arc::new(crate::CodexAdapter)),
        sources,
        Arc::new(Host::default()),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn codex_child_receives_source_map_passthrough_args_and_public_tool_ids() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let ai = native_service(db, "env").await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "env", "hello"))
        .await
        .unwrap();
    let snapshot = wait(&ai, session.session_id, |s| {
        s.runs
            .last()
            .is_some_and(|r| r.state == RunState::Completed)
    })
    .await;
    assert_eq!(snapshot.runs.len(), 1);
    let rows = events(&ai, session.session_id).await;
    assert!(rows.iter().any(|row| row.payload
        == EventPayload::ToolFinished {
            tool_id: 1,
            ok: true,
            output: "safe output".into()
        }));
    let bytes = serde_json::to_string(&rows).unwrap();
    for private in [
        "native-thread",
        "native-turn",
        "native-tool",
        "SOURCE_SECRET",
        "fixture-value",
    ] {
        assert!(!bytes.contains(private));
    }
}

#[tokio::test]
async fn codex_child_loss_persists_unknown_approvals_and_blocks_later_sends() {
    let _guard = hexide_testing::HangGuard::new();
    for mode in ["exit_turn", "exit_approval"] {
        let (_dir, db) = database();
        let ai = native_service(db.clone(), mode).await;
        let session = create(&ai).await;
        ai.send(send(session.session_id, "first", "hello"))
            .await
            .unwrap();
        let snapshot = wait(&ai, session.session_id, |s| {
            s.runs.last().is_some_and(|r| r.state == RunState::Unknown)
        })
        .await;
        assert_eq!(snapshot.runs.len(), 1);
        assert!(snapshot.pending_approvals.is_empty());
        let approvals = Reader::<Approval>::select(&db, &Query::new(Filter::all()))
            .await
            .unwrap();
        if mode == "exit_approval" {
            assert_eq!(approvals.len(), 1);
            assert!(matches!(
                approvals[0].state,
                ApprovalState::Unknown | ApprovalState::Expired
            ));
        }
        assert_eq!(
            ai.send(send(session.session_id, "later", "no resend"))
                .await
                .unwrap_err()
                .code(),
            crate::error::OUTCOME_UNKNOWN
        );
        assert_eq!(ai.snapshot(session.session_id).await.unwrap().runs.len(), 1);
    }
}

#[tokio::test]
async fn codex_admits_one_run_and_native_stop_retains_partial_transcript() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let ai = native_service(db, "stop").await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "first", "hello"))
        .await
        .unwrap();
    let stream = ai.event_stream(
        session.session_id,
        0,
        tokio_util::sync::CancellationToken::new(),
    );
    use futures::StreamExt;
    futures::pin_mut!(stream);
    while stream.next().await.unwrap().unwrap().payload
        != (EventPayload::TextDelta {
            text: "partial".into(),
        })
    {}
    assert_eq!(
        ai.send(send(session.session_id, "second", "overlap"))
            .await
            .unwrap_err()
            .code(),
        crate::error::COMMAND_CONFLICT
    );
    ai.stop(StopRequest {
        session_id: session.session_id,
    })
    .await
    .unwrap();
    wait(&ai, session.session_id, |s| {
        s.runs
            .last()
            .is_some_and(|r| r.state == RunState::Interrupted)
    })
    .await;
    assert!(
        events(&ai, session.session_id)
            .await
            .iter()
            .any(|row| row.payload
                == EventPayload::TextDelta {
                    text: "partial".into()
                })
    );
}

#[tokio::test]
async fn codex_child_loss_after_submitted_decision_never_acknowledges_it() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let ai = native_service(db.clone(), "exit_decision").await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "first", "hello"))
        .await
        .unwrap();
    let snapshot = wait(&ai, session.session_id, |s| !s.pending_approvals.is_empty()).await;
    let error = ai
        .decide(DecideRequest {
            session_id: session.session_id,
            approval_id: snapshot.pending_approvals[0].id,
            decision_token: snapshot.decision_token,
            decision: Decision::Approve,
        })
        .await
        .unwrap_err();
    assert_eq!(error.code(), crate::error::OUTCOME_UNKNOWN);
    wait(&ai, session.session_id, |s| {
        s.runs.last().is_some_and(|r| r.state == RunState::Unknown)
    })
    .await;
    let approvals = Reader::<Approval>::select(&db, &Query::new(Filter::all()))
        .await
        .unwrap();
    assert_eq!(approvals[0].state, ApprovalState::Unknown);
}

#[cfg(unix)]
#[tokio::test]
async fn codex_refresh_and_two_tabs_forward_one_matching_native_decision() {
    let _guard = hexide_testing::HangGuard::new();
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (dir, db) = database();
    let socket = dir.path().join("control");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    let ai =
        native_service_with_argument(db, "approval", Some(socket.to_string_lossy().into_owned()))
            .await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "first", "approval"))
        .await
        .unwrap();
    let pending = wait(&ai, session.session_id, |s| !s.pending_approvals.is_empty()).await;
    let refreshed = ai.snapshot(session.session_id).await.unwrap();
    assert_eq!(
        refreshed.pending_approvals[0].id,
        pending.pending_approvals[0].id
    );
    let request = DecideRequest {
        session_id: session.session_id,
        approval_id: pending.pending_approvals[0].id,
        decision_token: refreshed.decision_token,
        decision: Decision::Approve,
    };
    let first = ai.clone();
    let second = ai.clone();
    let left = request.clone();
    let right = request.clone();
    let tabs = tokio::spawn(async move { tokio::join!(first.decide(left), second.decide(right)) });
    let (mut control, _) = listener.accept().await.unwrap();
    let mut evidence = [0; 8];
    control.read_exact(&mut evidence).await.unwrap();
    assert_eq!(&evidence, b"resolved");
    control.write_all(b"!").await.unwrap();
    let (a, b) = tabs.await.unwrap();
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    wait(&ai, session.session_id, |s| {
        s.runs
            .last()
            .is_some_and(|r| r.state == RunState::Completed)
    })
    .await;
    assert!(ai.decide(request).await.is_err());
    // The peer expects a turn/start next. An extra decision would fail its wire assertion.
    ai.send(send(session.session_id, "second", "reject"))
        .await
        .unwrap();
    wait(&ai, session.session_id, |s| {
        s.runs.last().is_some_and(|r| r.state == RunState::Failed)
    })
    .await;
    assert_eq!(ai.snapshot(session.session_id).await.unwrap().runs.len(), 2);
}
