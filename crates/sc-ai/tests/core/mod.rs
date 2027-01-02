use super::*;
use crate::{FixtureAdapter, PermissionMode, SQLITE_SCHEMA};
use sc_command::Doctors;
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{StorageRow, Transactional};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

mod codex;
mod error_contract;
mod flush;
#[cfg(feature = "ollama")]
mod ollama;
mod profile;
mod session_id;

struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), Error> {
        Ok(())
    }
}
#[derive(Default)]
struct Host {
    clock: AtomicI64,
    tokens: AtomicU64,
}
impl AiHost for Host {
    fn now_ms(&self) -> i64 {
        self.clock.fetch_add(1, Ordering::SeqCst)
    }
    fn new_token(&self) -> DecisionToken {
        DecisionToken::new(format!(
            "fixture-only-{}",
            self.tokens.fetch_add(1, Ordering::SeqCst)
        ))
    }
}
fn database() -> (tempfile::TempDir, SharedDb) {
    let dir = tempfile::tempdir().unwrap();
    let db = SharedDb::new(
        dir.path().join("ai.sqlite"),
        Arc::new(Observer),
        SharedReadPoolConfig::default(),
    )
    .unwrap();
    db.apply_schema(SQLITE_SCHEMA).unwrap();
    (dir, db)
}
fn profile() -> Profile {
    Profile {
        backend: BackendName::new("consumer-backend"),
        model: None,
        launch: sc_invoke::LaunchSpec::default(),
        workspace: Some("fixture-workspace".into()),
        permission: PermissionMode::Ask,
    }
}
async fn service(db: SharedDb, fixture: FixtureAdapter) -> Ai<SharedDb> {
    Ai::new(
        db,
        BTreeMap::from([("local".into(), profile())]),
        AdapterRegistry::new().with(BackendName::new("consumer-backend"), Arc::new(fixture)),
        sc_invoke::EnvSources::new(),
        Arc::new(Host::default()),
    )
    .await
    .unwrap()
}
async fn create(ai: &Ai<SharedDb>) -> SessionSnapshot {
    ai.create(CreateRequest {
        request_id: RequestId::new("create"),
        profile: "local".into(),
        title: None,
    })
    .await
    .unwrap()
}
fn send(id: SessionId, request: &str, text: &str) -> SendRequest {
    SendRequest {
        session_id: id,
        request_id: RequestId::new(request),
        text: text.into(),
    }
}
async fn wait(
    ai: &Ai<SharedDb>,
    id: SessionId,
    ready: impl Fn(&SessionSnapshot) -> bool,
) -> SessionSnapshot {
    let changed = ai.slot(id).lock().await.changed.clone();
    loop {
        let notification = changed.notified();
        tokio::pin!(notification);
        notification.as_mut().enable();
        let snapshot = ai.snapshot(id).await.unwrap();
        if ready(&snapshot) {
            return snapshot;
        }
        notification.await;
    }
}
async fn events(ai: &Ai<SharedDb>, id: SessionId) -> Vec<Event> {
    ai.events_after(EventsAfterRequest {
        session_id: id,
        cursor: 0,
        limit: Some(MAX_PAGE),
    })
    .await
    .unwrap()
    .events
}

#[tokio::test]
async fn create_and_send_are_idempotent_and_history_pages_are_ordered() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::new(vec![
        BackendEvent::TextDelta {
            text: "answer".into(),
        },
        BackendEvent::Finished(RunOutcome::Completed),
    ]);
    let ai = service(db.clone(), fixture.clone()).await;
    let first = create(&ai).await;
    assert_eq!(create(&ai).await.session_id, first.session_id);
    let conflict = ai
        .create(CreateRequest {
            request_id: RequestId::new("create"),
            profile: "local".into(),
            title: Some("changed".into()),
        })
        .await
        .unwrap_err();
    assert_eq!(conflict.code().wire(), "AI.CONFLICT");
    let request = send(first.session_id, "message", "hello");
    let result = ai.send(request.clone()).await.unwrap();
    wait(&ai, first.session_id, |snapshot| {
        snapshot
            .runs
            .iter()
            .any(|run| run.state == RunState::Completed)
    })
    .await;
    let repeated = ai.send(request).await.unwrap();
    assert_eq!(result.run_id, repeated.run_id);
    assert!(repeated.replayed);
    assert_eq!(fixture.starts().len(), 1);
    assert_eq!(
        ai.send(send(first.session_id, "message", "changed"))
            .await
            .unwrap_err()
            .code()
            .wire(),
        "AI.CONFLICT"
    );
    let page = ai
        .events_after(EventsAfterRequest {
            session_id: first.session_id,
            cursor: 1,
            limit: Some(2),
        })
        .await
        .unwrap();
    assert_eq!(
        page.events
            .iter()
            .map(|event| event.seq)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    assert!(page.has_more);
    assert_eq!(page.next_cursor, 3);
    assert_eq!(
        Reader::<Session>::count(&db, &Filter::all()).await.unwrap(),
        1
    );
    let bad = ai
        .send(send(
            first.session_id,
            "huge",
            &"x".repeat(MAX_TEXT_BYTES + 1),
        ))
        .await
        .unwrap_err();
    assert_eq!(bad.code().wire(), "AI.TEXT_TOO_LONG");
    assert_eq!(Reader::<Run>::count(&db, &Filter::all()).await.unwrap(), 1);
}

#[tokio::test]
async fn stop_is_idempotent_and_retains_committed_partial_text() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::new(vec![
        BackendEvent::TextDelta {
            text: "partial".into(),
        },
        BackendEvent::ToolStarted {
            tool_id: "native-tool-id".into(),
            name: "read".into(),
            input: "summary".into(),
        },
    ]);
    let ai = service(db, fixture.clone()).await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "one", "hello"))
        .await
        .unwrap();
    wait(&ai, session.session_id, |snapshot| snapshot.last_seq >= 4).await;
    assert_eq!(
        ai.send(send(session.session_id, "two", "next"))
            .await
            .unwrap_err()
            .code()
            .wire(),
        "AI.CONFLICT"
    );
    ai.stop(StopRequest {
        session_id: session.session_id,
    })
    .await
    .unwrap();
    ai.stop(StopRequest {
        session_id: session.session_id,
    })
    .await
    .unwrap();
    wait(&ai, session.session_id, |snapshot| {
        snapshot
            .runs
            .iter()
            .any(|run| run.state == RunState::Interrupted)
    })
    .await;
    assert_eq!(fixture.interrupts().len(), 1);
    let transcript = events(&ai, session.session_id).await;
    assert!(transcript.iter().any(|event| event.payload
        == EventPayload::TextDelta {
            text: "partial".into()
        }));
    let encoded = serde_json::to_string(&transcript).unwrap();
    assert!(!encoded.contains("native-tool-id"));
    assert_eq!(
        transcript
            .iter()
            .filter(|event| matches!(event.payload, EventPayload::RunFinished { .. }))
            .count(),
        1
    );
}

#[tokio::test]
async fn approval_token_and_native_request_are_checked_and_forwarded_once() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::new(vec![BackendEvent::ApprovalRequested {
        native_request: "private-native-request".into(),
        kind: ApprovalKind::Command,
        summary: "Run a command?".into(),
    }]);
    let ai = service(db, fixture.clone()).await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "one", "hello"))
        .await
        .unwrap();
    let pending = wait(&ai, session.session_id, |snapshot| {
        !snapshot.pending_approvals.is_empty()
    })
    .await;
    let mut request = DecideRequest {
        session_id: session.session_id,
        approval_id: pending.pending_approvals[0].id,
        decision_token: DecisionToken::new("wrong"),
        decision: Decision::Approve,
    };
    assert_eq!(
        ai.decide(request.clone()).await.unwrap_err().code().wire(),
        "AI.DECISION_TOKEN_INVALID"
    );
    assert!(fixture.decisions().is_empty());
    request.decision_token = session.decision_token;
    let (a, b) = tokio::join!(ai.decide(request.clone()), ai.decide(request));
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    assert_eq!(fixture.decisions().len(), 1);
    assert_eq!(
        fixture.decisions()[0].native_request,
        "private-native-request"
    );
    assert!(
        !serde_json::to_string(&events(&ai, session.session_id).await)
            .unwrap()
            .contains("private-native-request")
    );
    fixture
        .emit(BackendEvent::Finished(RunOutcome::Completed))
        .unwrap();
    wait(&ai, session.session_id, |snapshot| {
        snapshot
            .runs
            .iter()
            .any(|run| run.state == RunState::Completed)
    })
    .await;
}

#[tokio::test]
async fn recovery_preserves_transcript_and_never_redispatches_unknown_work() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::default();
    let ai = service(db.clone(), fixture.clone()).await;
    let session = create(&ai).await;
    db.transaction(|tx| {
        Box::pin(async move {
            let mut run = Run {
                id: RunId(0),
                session_id: session.session_id,
                request_id: RequestId::new("before-crash"),
                input: "hello".into(),
                accepted_seq: 1,
                state: RunState::Running,
                started_ms: 1,
                ended_ms: None,
            };
            run.id = RunId(generated(&tx.insert(&run).await?).unwrap());
            append_in(
                tx,
                run.session_id,
                Some(run.id),
                EventPayload::TextDelta {
                    text: "saved".into(),
                },
                1,
            )
            .await?;
            tx.insert(&Approval {
                id: ApprovalId(0),
                session_id: run.session_id,
                run_id: run.id,
                native_request: "old-native-request".into(),
                kind: ApprovalKind::Command,
                summary: "Pending".into(),
                state: ApprovalState::Pending,
                requested_ms: 1,
                resolved_ms: None,
            })
            .await?;
            Ok(())
        })
    })
    .await
    .unwrap();
    drop(ai);
    let restarted = service(db.clone(), fixture.clone()).await;
    let snapshot = restarted.snapshot(session.session_id).await.unwrap();
    assert_eq!(snapshot.runs[0].state, RunState::Unknown);
    assert!(snapshot.pending_approvals.is_empty());
    let approvals = Reader::<Approval>::select(&db, &Query::new(Filter::all()))
        .await
        .unwrap();
    assert_eq!(approvals[0].state, ApprovalState::Unknown);
    assert!(fixture.starts().is_empty());
    assert!(fixture.decisions().is_empty());
    assert_eq!(
        restarted
            .send(send(session.session_id, "after-crash", "next"))
            .await
            .unwrap_err()
            .code()
            .wire(),
        "AI.OUTCOME_UNKNOWN"
    );
    assert!(
        events(&restarted, session.session_id)
            .await
            .iter()
            .any(|event| event.payload
                == EventPayload::TextDelta {
                    text: "saved".into()
                })
    );
}

#[tokio::test]
async fn append_retries_conflicts_atomically_with_gapless_sequence() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let ai = service(db.clone(), FixtureAdapter::default()).await;
    let session = create(&ai).await;
    let mut attempts = 0;
    db.transaction(|tx| {
        attempts += 1;
        let attempt = attempts;
        Box::pin(async move {
            append_in(
                tx,
                session.session_id,
                None,
                EventPayload::TextDelta {
                    text: "retried".into(),
                },
                1,
            )
            .await?;
            if attempt == 1 {
                Err(sc_storage::codes::write_conflict(
                    "controlled producer conflict",
                ))
            } else {
                Ok(())
            }
        })
    })
    .await
    .unwrap();
    assert_eq!(attempts, 2);
    let a = db.transaction(|tx| {
        Box::pin(append_in(
            tx,
            session.session_id,
            None,
            EventPayload::TextDelta { text: "a".into() },
            2,
        ))
    });
    let b = db.transaction(|tx| {
        Box::pin(append_in(
            tx,
            session.session_id,
            None,
            EventPayload::TextDelta { text: "b".into() },
            3,
        ))
    });
    let (a, b) = tokio::join!(a, b);
    a.unwrap();
    b.unwrap();
    let transcript = events(&ai, session.session_id).await;
    assert_eq!(
        transcript.iter().map(|event| event.seq).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(ai.snapshot(session.session_id).await.unwrap().last_seq, 3);
    for event in transcript {
        assert_eq!(Event::decode(event.encode().unwrap()).unwrap(), event);
    }
}

#[tokio::test]
async fn text_batches_before_queueing_and_full_sink_never_waits_for_writer() {
    let (sink, mut stream) = event_channel();
    for _ in 0..100 {
        sink.send(BackendEvent::TextDelta { text: "x".into() })
            .unwrap();
    }
    sink.send(BackendEvent::Finished(RunOutcome::Completed))
        .unwrap();
    assert_eq!(
        stream.recv().await.unwrap(),
        BackendEvent::TextDelta {
            text: "x".repeat(100)
        }
    );
    assert_eq!(
        stream.recv().await.unwrap(),
        BackendEvent::Finished(RunOutcome::Completed)
    );
    let (sink, _stream) = event_channel();
    for _ in 0..EVENT_CAPACITY {
        sink.send(BackendEvent::Finished(RunOutcome::Completed))
            .unwrap();
    }
    assert_eq!(
        sink.send(BackendEvent::Finished(RunOutcome::Completed))
            .unwrap_err()
            .code()
            .wire(),
        "AI.BACKPRESSURE"
    );
}

struct GatedAdapter {
    fixture: FixtureAdapter,
    db: SharedDb,
    gate: Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>,
}
#[async_trait::async_trait]
impl AiAdapter for GatedAdapter {
    fn capabilities(&self) -> Capabilities {
        self.fixture.capabilities()
    }
    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error> {
        self.fixture.check(profile, env).await
    }
    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        let rows =
            Reader::<Event>::select(&self.db, &Query::new(by_session(binding.session_id))).await?;
        assert!(
            rows.iter()
                .any(|row| matches!(row.payload, EventPayload::UserMessage { .. })),
            "user message commits before backend open"
        );
        let gate = self.gate.lock().unwrap().take();
        if let Some((entered, released)) = gate {
            entered.send(()).unwrap();
            released.await.unwrap();
        }
        self.fixture.open(binding).await
    }
}
#[tokio::test]
async fn disconnected_client_cannot_cancel_accepted_run() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::new(vec![BackendEvent::Finished(RunOutcome::Completed)]);
    let (entered, opened) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let adapter = GatedAdapter {
        fixture: fixture.clone(),
        db: db.clone(),
        gate: Mutex::new(Some((entered, released))),
    };
    let ai = Ai::new(
        db,
        BTreeMap::from([("local".into(), profile())]),
        AdapterRegistry::new().with(BackendName::new("consumer-backend"), Arc::new(adapter)),
        sc_invoke::EnvSources::new(),
        Arc::new(Host::default()),
    )
    .await
    .unwrap();
    let session = create(&ai).await;
    let request = send(session.session_id, "disconnect", "hello");
    let for_client = ai.clone();
    let first = request.clone();
    let client = tokio::spawn(async move { for_client.send(first).await });
    opened.await.unwrap();
    client.abort();
    assert!(client.await.unwrap_err().is_cancelled());
    release.send(()).unwrap();
    let snapshot = wait(&ai, session.session_id, |snapshot| {
        snapshot
            .runs
            .iter()
            .any(|run| run.state == RunState::Completed)
    })
    .await;
    let replay = ai.send(request).await.unwrap();
    assert_eq!(replay.run_id, snapshot.runs[0].id);
    assert!(replay.replayed);
    assert_eq!(fixture.starts().len(), 1);
}

#[tokio::test]
async fn stop_and_completion_orders_preserve_one_terminal_transition() {
    let _guard = hexide_testing::HangGuard::new();
    for completion_first in [true, false] {
        let (_dir, db) = database();
        let fixture = FixtureAdapter::default();
        let ai = service(db, fixture.clone()).await;
        let session = create(&ai).await;
        let accepted = ai
            .send(send(session.session_id, "one", "hello"))
            .await
            .unwrap();
        let expected = if completion_first {
            fixture
                .emit(BackendEvent::Finished(RunOutcome::Completed))
                .unwrap();
            wait(&ai, session.session_id, |snapshot| {
                snapshot.runs[0].state == RunState::Completed
            })
            .await;
            ai.stop(StopRequest {
                session_id: session.session_id,
            })
            .await
            .unwrap();
            RunState::Completed
        } else {
            ai.stop(StopRequest {
                session_id: session.session_id,
            })
            .await
            .unwrap();
            wait(&ai, session.session_id, |snapshot| {
                snapshot.runs[0].state == RunState::Interrupted
            })
            .await;
            // Drive a late completion directly through the same transition function.
            ai.finish(
                session.session_id,
                accepted.run_id,
                RunState::Completed,
                None,
            )
            .await
            .unwrap();
            RunState::Interrupted
        };
        assert_eq!(
            ai.snapshot(session.session_id).await.unwrap().runs[0].state,
            expected
        );
        assert_eq!(
            events(&ai, session.session_id)
                .await
                .iter()
                .filter(|event| matches!(event.payload, EventPayload::RunFinished { .. }))
                .count(),
            1
        );
    }
}

struct Source;
impl sc_invoke::EnvSource for Source {
    fn name(&self) -> &str {
        "fixture-source"
    }
    fn source(&self, _: &std::path::Path) -> Result<sc_invoke::Env, Error> {
        Ok(BTreeMap::from([(
            "SOURCE_SECRET".into(),
            "source-private-value".into(),
        )]))
    }
}
#[tokio::test]
async fn profiles_use_ai_job_kind_default_when_opening_backend() {
    let _guard = hexide_testing::HangGuard::new();
    let (directory, db) = database();
    let fixture = FixtureAdapter::new(vec![BackendEvent::Finished(RunOutcome::Completed)]);
    let mut configured = profile();
    configured.launch.cwd = Some(directory.path().to_owned());
    let mut sources = sc_invoke::EnvSources::new();
    sources.register(Box::new(Source)).unwrap();
    sources
        .set_default(
            sc_invoke::JobKind::new(crate::AI_JOB_KIND).unwrap(),
            sc_invoke::EnvSourceName::new("fixture-source").unwrap(),
        )
        .unwrap();
    sources
        .set_default(
            sc_invoke::JobKind::new("process").unwrap(),
            sc_invoke::EnvSourceName::new("map").unwrap(),
        )
        .unwrap();
    let ai = Ai::new(
        db,
        BTreeMap::from([("local".into(), configured)]),
        AdapterRegistry::new().with(
            BackendName::new("consumer-backend"),
            Arc::new(fixture.clone()),
        ),
        sources,
        Arc::new(Host::default()),
    )
    .await
    .unwrap();
    let session = create(&ai).await;
    ai.send(send(session.session_id, "one", "hello"))
        .await
        .unwrap();
    wait(&ai, session.session_id, |snapshot| {
        snapshot.runs[0].state == RunState::Completed
    })
    .await;
    let bindings = fixture.bindings();
    assert_eq!(bindings.len(), 1);
    assert_eq!(
        bindings[0]
            .env
            .expose()
            .get("SOURCE_SECRET")
            .map(String::as_str),
        Some("source-private-value")
    );
}

#[tokio::test]
async fn profiles_validate_sources_and_pass_redacted_launch_settings_to_adapter() {
    let _guard = hexide_testing::HangGuard::new();
    assert!(serde_json::from_str::<Profile>("{}").is_err());
    let (_dir, db) = database();
    let fixture = FixtureAdapter::new(vec![BackendEvent::Finished(RunOutcome::Completed)]);
    let mut configured = profile();
    configured.launch.env_source = Some(sc_invoke::EnvSourceName::new("fixture-source").unwrap());
    configured.launch.args = vec!["argument-private-value".into()];
    configured.launch.cwd = Some(std::env::current_dir().unwrap());
    configured.launch.env_passthrough = vec!["PATH".into()];
    configured.launch.env = sc_invoke::JobEnv::new(BTreeMap::from([(
        "JOB_SECRET".into(),
        "job-private-value".into(),
    )]));
    let profiles = BTreeMap::from([("local".into(), configured.clone())]);
    let adapters = AdapterRegistry::new().with(
        BackendName::new("consumer-backend"),
        Arc::new(fixture.clone()),
    );
    let invalid = Ai::new(
        db.clone(),
        profiles.clone(),
        adapters.clone(),
        sc_invoke::EnvSources::new(),
        Arc::new(Host::default()),
    )
    .await;
    assert!(matches!(invalid, Err(error) if error.code().wire() == "INVOKE.UNKNOWN_ENV_SOURCE"));
    let mut sources = sc_invoke::EnvSources::new();
    sources.register(Box::new(Source)).unwrap();
    let ai = Ai::new(db, profiles, adapters, sources, Arc::new(Host::default()))
        .await
        .unwrap();
    let session = create(&ai).await;
    ai.send(send(session.session_id, "one", "hello"))
        .await
        .unwrap();
    wait(&ai, session.session_id, |snapshot| {
        snapshot.runs[0].state == RunState::Completed
    })
    .await;
    let bindings = fixture.bindings();
    assert_eq!(bindings[0].profile.launch.args, configured.launch.args);
    assert_eq!(bindings[0].env.expose()["JOB_SECRET"], "job-private-value");
    assert_eq!(
        bindings[0].env.expose()["SOURCE_SECRET"],
        "source-private-value"
    );
    assert_eq!(
        bindings[0].env.expose()["PATH"],
        std::env::var("PATH").unwrap()
    );
    let rendered = format!("{:?}", bindings[0]);
    for secret in [
        "argument-private-value",
        "job-private-value",
        "source-private-value",
    ] {
        assert!(!rendered.contains(secret));
    }
}

#[tokio::test]
async fn doctor_and_profile_list_use_registered_backend_capabilities() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let profiles = BTreeMap::from([
        ("up".into(), profile()),
        (
            "down".into(),
            Profile {
                backend: BackendName::new("unreachable"),
                ..profile()
            },
        ),
    ]);
    let adapters = AdapterRegistry::new()
        .with(
            BackendName::new("consumer-backend"),
            Arc::new(FixtureAdapter::default()),
        )
        .with(
            BackendName::new("unreachable"),
            Arc::new(FixtureAdapter::default().unavailable()),
        );
    let ai = Ai::new(
        db,
        profiles,
        adapters,
        sc_invoke::EnvSources::new(),
        Arc::new(Host::default()),
    )
    .await
    .unwrap();
    let doctors = Doctors::default();
    doctors.register(ai.clone());
    let findings = doctors.run(sc_command::DoctorRequest::default()).await;
    assert_eq!(findings.len(), 2);
    let failed = findings
        .iter()
        .find(|finding| finding.level == DoctorLevel::Error)
        .unwrap();
    let expected_error = crate::error::backend_unavailable("fixture");
    let expected = expected_error.fields();
    assert_eq!(
        failed.message,
        "Profile down: backend unreachable not reachable"
    );
    assert_eq!(failed.hint, expected.hints.join("\n"));
    assert_eq!(
        findings
            .iter()
            .filter(|finding| finding.level == DoctorLevel::Ok)
            .count(),
        1
    );
    assert_eq!(
        findings
            .iter()
            .filter(|finding| finding.level == DoctorLevel::Error)
            .count(),
        1
    );
    let profiles = ai.profiles(()).await.unwrap();
    assert_eq!(profiles.len(), 2);
    assert!(profiles.iter().all(|profile| profile.capabilities.stop));
}

#[tokio::test]
async fn streamed_text_uses_fewer_event_writes_than_deltas() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let mut script = vec![BackendEvent::TextDelta { text: "x".into() }; 100];
    script.push(BackendEvent::Finished(RunOutcome::Completed));
    let ai = service(db, FixtureAdapter::new(script)).await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "one", "hello"))
        .await
        .unwrap();
    wait(&ai, session.session_id, |snapshot| {
        snapshot.runs[0].state == RunState::Completed
    })
    .await;
    let transcript = events(&ai, session.session_id).await;
    let text_events = transcript
        .iter()
        .filter(|event| matches!(event.payload, EventPayload::TextDelta { .. }))
        .count();
    assert_eq!(text_events, 1);
    assert_eq!(transcript.len(), 4);
}

#[tokio::test]
async fn concurrent_create_keeps_one_session_and_registry_lists_six_operations() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let ai = service(db.clone(), FixtureAdapter::default()).await;
    let request = CreateRequest {
        request_id: RequestId::new("concurrent"),
        profile: "local".into(),
        title: None,
    };
    let (a, b) = tokio::join!(ai.create(request.clone()), ai.create(request));
    assert_eq!(a.unwrap().session_id, b.unwrap().session_id);
    assert_eq!(
        Reader::<Session>::count(&db, &Filter::all()).await.unwrap(),
        1
    );
    let mut ops = sc_command::Ops::<()>::new();
    register(&mut ops, sc_command::Surfaces::ALL, ai).unwrap();
    let built = ops.build().unwrap();
    let tools = built.tools.list_all();
    let mut names = tools
        .iter()
        .map(|tool| tool.name.as_ref())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(
        names,
        [
            "ai_create",
            "ai_decide",
            "ai_events_after",
            "ai_profiles",
            "ai_send",
            "ai_stop"
        ]
    );
    for tool in tools {
        let read_only = matches!(tool.name.as_ref(), "ai_events_after" | "ai_profiles");
        assert_eq!(tool.annotations.unwrap().read_only_hint, Some(read_only));
    }
}

#[tokio::test]
async fn describe_matches_live_operations_and_refuses_invocation() {
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;
    let (_dir, db) = database();
    let ai = service(db, FixtureAdapter::default()).await;
    let mut live = sc_command::Ops::<()>::new();
    register(&mut live, sc_command::Surfaces::ALL, ai).unwrap();
    let live = live.build().unwrap();
    let mut described = sc_command::Ops::<()>::new();
    crate::describe(&mut described, sc_command::Surfaces::ALL).unwrap();
    let described = described.build().unwrap();
    assert_eq!(
        serde_json::to_value(live.http.get_openapi()).unwrap(),
        serde_json::to_value(described.http.get_openapi()).unwrap()
    );
    let mut live_tools: Vec<_> = live
        .tools
        .list_all()
        .into_iter()
        .map(|tool| {
            (
                tool.name.to_string(),
                tool.annotations.and_then(|a| a.read_only_hint),
            )
        })
        .collect();
    let mut described_tools: Vec<_> = described
        .tools
        .list_all()
        .into_iter()
        .map(|tool| {
            (
                tool.name.to_string(),
                tool.annotations.and_then(|a| a.read_only_hint),
            )
        })
        .collect();
    live_tools.sort();
    described_tools.sort();
    assert_eq!(live_tools, described_tools);
    let (router, _) = described.http.split_for_parts();
    let response = router
        .with_state(())
        .oneshot(
            Request::post("/ops/ai.profiles")
                .header("content-type", "application/json")
                .body(Body::from("null"))
                .unwrap(),
        )
        .await
        .unwrap();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let envelope: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(envelope["ok"], false);
    assert_eq!(envelope["error"]["code"], "AI.BACKEND_UNAVAILABLE");
}

#[tokio::test]
async fn stop_during_backend_open_prevents_later_dispatch() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::default();
    let (entered, opened) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let adapter = GatedAdapter {
        fixture: fixture.clone(),
        db: db.clone(),
        gate: Mutex::new(Some((entered, released))),
    };
    let ai = Ai::new(
        db,
        BTreeMap::from([("local".into(), profile())]),
        AdapterRegistry::new().with(BackendName::new("consumer-backend"), Arc::new(adapter)),
        sc_invoke::EnvSources::new(),
        Arc::new(Host::default()),
    )
    .await
    .unwrap();
    let session = create(&ai).await;
    let sender = ai.clone();
    let pending = tokio::spawn(async move {
        sender
            .send(send(session.session_id, "opening", "hello"))
            .await
    });
    opened.await.unwrap();
    let stopped = ai
        .stop(StopRequest {
            session_id: session.session_id,
        })
        .await
        .unwrap();
    assert_eq!(stopped.state, Some(RunState::Interrupted));
    release.send(()).unwrap();
    pending.await.unwrap().unwrap();
    assert!(fixture.starts().is_empty());
    assert_eq!(
        ai.snapshot(session.session_id).await.unwrap().runs[0].state,
        RunState::Interrupted
    );
}

struct FaultAdapter {
    fixture: FixtureAdapter,
    open_failure: bool,
}
#[async_trait::async_trait]
impl AiAdapter for FaultAdapter {
    fn capabilities(&self) -> Capabilities {
        self.fixture.capabilities()
    }
    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error> {
        self.fixture.check(profile, env).await
    }
    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        if self.open_failure {
            return Err(backend_unavailable("fixture").with_message("RAW_PRIVATE_DIAGNOSTIC"));
        }
        let opened = self.fixture.open(binding).await?;
        Ok(Opened {
            native_ref: opened.native_ref,
            handle: Box::new(FaultHandle(opened.handle)),
        })
    }
}
struct FaultHandle(Box<dyn AiSessionHandle>);
#[async_trait::async_trait]
impl AiSessionHandle for FaultHandle {
    async fn start_run(&mut self, start: RunStart, sink: EventSink) -> Result<(), Error> {
        self.0.start_run(start, sink).await
    }
    async fn interrupt(&mut self, run_id: RunId) -> Result<(), Error> {
        self.0.interrupt(run_id).await
    }
    async fn decide(&mut self, decision: ApprovalResolution) -> Result<(), Error> {
        self.0.decide(decision).await?;
        Err(outcome_unknown().with_message("RAW_PRIVATE_DIAGNOSTIC"))
    }
    async fn close(&mut self) -> Result<(), Error> {
        self.0.close().await
    }
}
async fn fault_service(db: SharedDb, fixture: FixtureAdapter, open_failure: bool) -> Ai<SharedDb> {
    let adapter = FaultAdapter {
        fixture,
        open_failure,
    };
    Ai::new(
        db,
        BTreeMap::from([("local".into(), profile())]),
        AdapterRegistry::new().with(BackendName::new("consumer-backend"), Arc::new(adapter)),
        sc_invoke::EnvSources::new(),
        Arc::new(Host::default()),
    )
    .await
    .unwrap()
}
#[tokio::test]
async fn backend_diagnostics_never_enter_public_events() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let ai = fault_service(db, FixtureAdapter::default(), true).await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "one", "hello"))
        .await
        .unwrap();
    let snapshot = ai.snapshot(session.session_id).await.unwrap();
    assert_eq!(snapshot.runs[0].state, RunState::Failed);
    let public = serde_json::to_string(&(snapshot, events(&ai, session.session_id).await)).unwrap();
    assert!(!public.contains("RAW_PRIVATE_DIAGNOSTIC"));
    assert!(public.contains("AI.BACKEND_UNAVAILABLE"));
}
#[tokio::test]
async fn unconfirmed_decision_becomes_unknown_and_is_never_forwarded_twice() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::new(vec![BackendEvent::ApprovalRequested {
        native_request: "private-native-request".into(),
        kind: ApprovalKind::Command,
        summary: "Proceed?".into(),
    }]);
    let ai = fault_service(db.clone(), fixture.clone(), false).await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "one", "hello"))
        .await
        .unwrap();
    let pending = wait(&ai, session.session_id, |snapshot| {
        !snapshot.pending_approvals.is_empty()
    })
    .await;
    let request = DecideRequest {
        session_id: session.session_id,
        approval_id: pending.pending_approvals[0].id,
        decision_token: session.decision_token,
        decision: Decision::Approve,
    };
    assert_eq!(
        ai.decide(request.clone()).await.unwrap_err().code().wire(),
        "AI.OUTCOME_UNKNOWN"
    );
    assert!(ai.decide(request).await.is_err());
    assert_eq!(fixture.decisions().len(), 1);
    assert_eq!(
        ai.snapshot(session.session_id).await.unwrap().runs[0].state,
        RunState::Unknown
    );
    assert_eq!(
        Reader::<Approval>::select(&db, &Query::new(Filter::all()))
            .await
            .unwrap()[0]
            .state,
        ApprovalState::Unknown
    );
    let public = serde_json::to_string(&events(&ai, session.session_id).await).unwrap();
    assert!(!public.contains("RAW_PRIVATE_DIAGNOSTIC"));
    assert!(!public.contains("private-native-request"));
    assert_eq!(
        ai.send(send(session.session_id, "two", "next"))
            .await
            .unwrap_err()
            .code()
            .wire(),
        "AI.OUTCOME_UNKNOWN"
    );
}

type AckGate = Arc<Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>>;
struct AckGateAdapter {
    fixture: FixtureAdapter,
    gate: AckGate,
    stop: bool,
}
struct AckGateHandle {
    inner: Box<dyn AiSessionHandle>,
    gate: AckGate,
    stop: bool,
}
async fn acknowledge(gate: &AckGate) {
    let gate = gate.lock().unwrap().take();
    if let Some((entered, released)) = gate {
        entered.send(()).unwrap();
        released.await.unwrap();
    }
}
#[async_trait::async_trait]
impl AiAdapter for AckGateAdapter {
    fn capabilities(&self) -> Capabilities {
        self.fixture.capabilities()
    }
    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error> {
        self.fixture.check(profile, env).await
    }
    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        let opened = self.fixture.open(binding).await?;
        Ok(Opened {
            native_ref: opened.native_ref,
            handle: Box::new(AckGateHandle {
                inner: opened.handle,
                gate: Arc::clone(&self.gate),
                stop: self.stop,
            }),
        })
    }
}
#[async_trait::async_trait]
impl AiSessionHandle for AckGateHandle {
    async fn start_run(&mut self, start: RunStart, sink: EventSink) -> Result<(), Error> {
        self.inner.start_run(start, sink).await
    }
    async fn interrupt(&mut self, run: RunId) -> Result<(), Error> {
        if self.stop {
            acknowledge(&self.gate).await;
        }
        self.inner.interrupt(run).await
    }
    async fn decide(&mut self, decision: ApprovalResolution) -> Result<(), Error> {
        self.inner.decide(decision).await?;
        if !self.stop {
            acknowledge(&self.gate).await;
        }
        Ok(())
    }
    async fn close(&mut self) -> Result<(), Error> {
        self.inner.close().await
    }
}
async fn ack_service(
    db: SharedDb,
    fixture: FixtureAdapter,
    stop: bool,
    gate: AckGate,
) -> Ai<SharedDb> {
    let adapter = AckGateAdapter {
        fixture,
        gate,
        stop,
    };
    Ai::new(
        db,
        BTreeMap::from([("local".into(), profile())]),
        AdapterRegistry::new().with(BackendName::new("consumer-backend"), Arc::new(adapter)),
        sc_invoke::EnvSources::new(),
        Arc::new(Host::default()),
    )
    .await
    .unwrap()
}
#[tokio::test]
async fn disconnected_decider_does_not_abandon_an_accepted_decision() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::new(vec![BackendEvent::ApprovalRequested {
        native_request: "decision-native".into(),
        kind: ApprovalKind::Command,
        summary: "Proceed?".into(),
    }]);
    let (entered, deciding) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let ai = ack_service(
        db.clone(),
        fixture.clone(),
        false,
        Arc::new(Mutex::new(Some((entered, released)))),
    )
    .await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "one", "hello"))
        .await
        .unwrap();
    let pending = wait(&ai, session.session_id, |snapshot| {
        !snapshot.pending_approvals.is_empty()
    })
    .await;
    let request = DecideRequest {
        session_id: session.session_id,
        approval_id: pending.pending_approvals[0].id,
        decision_token: session.decision_token,
        decision: Decision::Approve,
    };
    let caller = ai.clone();
    let client = tokio::spawn(async move { caller.decide(request).await });
    deciding.await.unwrap();
    client.abort();
    assert!(client.await.unwrap_err().is_cancelled());
    release.send(()).unwrap();
    // The owner still holds the turn lock until its confirmed decision commits.
    let slot = ai.slot(session.session_id);
    let guard = slot.lock().await;
    drop(guard);
    let approvals = Reader::<Approval>::select(&db, &Query::new(Filter::all()))
        .await
        .unwrap();
    assert_eq!(approvals[0].state, ApprovalState::Approved);
    assert_eq!(fixture.decisions().len(), 1);
    fixture
        .emit(BackendEvent::Finished(RunOutcome::Completed))
        .unwrap();
    wait(&ai, session.session_id, |snapshot| {
        snapshot.runs[0].state == RunState::Completed
    })
    .await;
}
#[tokio::test]
async fn disconnected_stopper_does_not_abandon_an_accepted_interrupt() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::default();
    let (entered, stopping) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let ai = ack_service(
        db,
        fixture.clone(),
        true,
        Arc::new(Mutex::new(Some((entered, released)))),
    )
    .await;
    let session = create(&ai).await;
    ai.send(send(session.session_id, "one", "hello"))
        .await
        .unwrap();
    let caller = ai.clone();
    let client = tokio::spawn(async move {
        caller
            .stop(StopRequest {
                session_id: session.session_id,
            })
            .await
    });
    stopping.await.unwrap();
    client.abort();
    assert!(client.await.unwrap_err().is_cancelled());
    release.send(()).unwrap();
    wait(&ai, session.session_id, |snapshot| {
        snapshot.runs[0].state == RunState::Interrupted
    })
    .await;
    ai.stop(StopRequest {
        session_id: session.session_id,
    })
    .await
    .unwrap();
    assert_eq!(fixture.interrupts().len(), 1);
}
