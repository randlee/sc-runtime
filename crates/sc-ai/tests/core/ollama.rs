use super::*;
use crate::ollama::tests::{Plan, Stub, record};

async fn ollama_service(db: SharedDb, stub: &Stub, model: Option<String>) -> Ai<SharedDb> {
    let mut profile = crate::ollama::tests::profile();
    profile.model = model;
    Ai::new(
        db,
        BTreeMap::from([("local".into(), profile)]),
        AdapterRegistry::new().with(BackendName::new("ollama"), Arc::new(stub.adapter())),
        sc_invoke::EnvSources::new(),
        Arc::new(Host::default()),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn doctor_identifies_unreachable_ollama_profile() {
    let _guard = hexide_testing::HangGuard::new();
    let stub = Stub::new(vec![], 500).await;
    let (_dir, db) = database();
    let ai = ollama_service(db, &stub, Some("fixture-model".into())).await;
    let findings = ai.check().await;
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].level, DoctorLevel::Error);
    assert_eq!(
        findings[0].message,
        "Profile local: backend ollama not reachable"
    );
    assert!(!findings[0].hint.is_empty());
}

#[tokio::test]
async fn missing_model_is_rejected_before_creating_a_session() {
    let _guard = hexide_testing::HangGuard::new();
    let stub = Stub::new(vec![], 200).await;
    let (_dir, db) = database();
    let ai = ollama_service(db.clone(), &stub, None).await;
    let error = ai
        .create(CreateRequest {
            request_id: RequestId::new("missing"),
            profile: "local".into(),
            title: None,
        })
        .await
        .unwrap_err();
    assert_eq!(error.code(), crate::error::MODEL_MISSING);
    assert!(
        Reader::<Session>::select(&db, &Query::new(Filter::all()))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn http_stop_retains_partial_text_and_next_turn_sends_only_completed_history() {
    let _guard = hexide_testing::HangGuard::new();
    let (closed, disconnected) = tokio::sync::oneshot::channel();
    let partial = "p".repeat(4096);
    let mut stub = Stub::new(
        vec![
            Plan::complete("first answer"),
            Plan {
                chunks: vec![record(&partial, false)],
                disconnected: Some(closed),
            },
            Plan::complete("third answer"),
        ],
        200,
    )
    .await;
    let (_dir, db) = database();
    let ai = ollama_service(db, &stub, Some("fixture-model".into())).await;
    let session = create(&ai).await;
    let id = session.session_id;
    ai.send(send(id, "one", "first question")).await.unwrap();
    wait(&ai, id, |s| {
        s.runs
            .last()
            .is_some_and(|r| r.state == RunState::Completed)
    })
    .await;
    let first_request = stub.requests.recv().await.unwrap();
    assert_eq!(
        first_request["messages"],
        serde_json::json!([{"role":"user","content":"first question"}])
    );
    let before = ai.snapshot(id).await.unwrap().last_seq;
    ai.send(send(id, "two", "interrupted question"))
        .await
        .unwrap();
    wait(&ai, id, |s| s.last_seq >= before + 3).await;
    let stop = ai.stop(StopRequest { session_id: id }).await.unwrap();
    assert!(stop.run_id.is_some());
    wait(&ai, id, |s| {
        s.runs
            .last()
            .is_some_and(|r| r.state == RunState::Interrupted)
    })
    .await;
    disconnected.await.unwrap();
    ai.stop(StopRequest { session_id: id }).await.unwrap();
    let transcript = events(&ai, id).await;
    assert!(
        transcript.iter().any(
            |e| matches!(&e.payload, EventPayload::TextDelta { text, .. } if text == &partial)
        )
    );
    let _ = stub.requests.recv().await.unwrap();
    ai.send(send(id, "three", "third question")).await.unwrap();
    let third_request = stub.requests.recv().await.unwrap();
    assert_eq!(
        third_request["messages"],
        serde_json::json!([
            {"role":"user","content":"first question"},
            {"role":"assistant","content":"first answer"},
            {"role":"user","content":"third question"}
        ])
    );
    let final_state = wait(&ai, id, |s| {
        s.runs
            .last()
            .is_some_and(|r| r.state == RunState::Completed)
    })
    .await;
    assert_eq!(
        final_state.runs.iter().map(|r| r.state).collect::<Vec<_>>(),
        vec![
            RunState::Completed,
            RunState::Interrupted,
            RunState::Completed
        ]
    );
}
