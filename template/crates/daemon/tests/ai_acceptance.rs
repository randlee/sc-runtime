#[path = "support/project.rs"]
mod project;
#[path = "support/ai.rs"]
#[cfg(feature = "ai")]
mod ai_fixture;

#[cfg(feature = "ai")]
use futures_util::StreamExt;
#[cfg(feature = "ai")]
use sc_ai::{ApprovalKind, BackendEvent, FixtureAdapter, RunOutcome};
#[cfg(feature = "ai")]
use serde_json::{Value, json};
#[cfg(feature = "ai")]
use tokio_util::sync::CancellationToken;

#[cfg(feature = "ai")]
#[tokio::test]
async fn ai_http_lifecycle_reconnect_origin_policy_and_drain() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = hexide_testing::HangGuard::new();
    let adapter = FixtureAdapter::new(vec![BackendEvent::ApprovalRequested {
        native_request: "fixture-native-approval".into(),
        kind: ApprovalKind::Command,
        summary: "Run the controlled fixture command?".into(),
    }]);
    let mut project = project::Project::open()
        .await?
        .expect("AI HTTP acceptance requires the generated app database");
    let ai = ai_fixture::install_fixture_ai(&mut project, adapter.clone()).await?;
    let fixture = project.serve().await?;
    let endpoint = fixture.endpoint_str();
    let base = format!("http://{}", endpoint.strip_prefix("tcp:").expect("TCP fixture"));
    let client = fixture.client();

    // Native clients omit Origin. Creation and send still use the production HTTP router.
    let created: Value = client
        .post("/ops/ai.create", &json!({"request_id":"accept-create","profile":"local","title":null}))
        .await?;
    assert_eq!(created["ok"], true, "{created}");
    let session_id = created["data"]["session_id"].as_i64().expect("session id");
    let token = created["data"]["decision_token"].as_str().expect("decision token");
    let sent: Value = client
        .post("/ops/ai.send", &json!({"request_id":"accept-send","session_id":session_id,"text":"hello"}))
        .await?;
    assert_eq!(sent["ok"], true, "{sent}");
    let accepted_seq = sent["data"]["accepted_seq"].as_u64().expect("accepted sequence");

    // Read committed events directly through the service stream to synchronize on the
    // fixture's controlled approval, without sleeps or scheduler assumptions.
    let committed = ai.event_stream(
        sc_ai::SessionId::from(session_id),
        accepted_seq,
        CancellationToken::new(),
    );
    futures_util::pin_mut!(committed);
    let approval_id = loop {
        let event = committed.next().await.expect("fixture event").expect("event commit");
        if let sc_ai::EventPayload::ApprovalRequested { approval_id, .. } = event.payload {
            break approval_id.get();
        }
    };

    let page: Value = client
        .post("/ops/ai.events_after", &json!({"session_id":session_id,"cursor":accepted_seq,"limit":100}))
        .await?;
    assert_eq!(page["ok"], true, "{page}");
    assert!(page["data"]["events"].as_array().is_some_and(|events| {
        events.iter().any(|event| event["kind"] == "approval_requested")
    }));

    let decided: Value = client
        .post(
            "/ops/ai.decide",
            &json!({"session_id":session_id,"approval_id":approval_id,"decision_token":token,"decision":"approve"}),
        )
        .await?;
    assert_eq!(decided["ok"], true, "{decided}");
    assert_eq!(adapter.decisions().len(), 1);
    let stopped: Value = client
        .post("/ops/ai.stop", &json!({"session_id":session_id}))
        .await?;
    assert_eq!(stopped["ok"], true, "{stopped}");
    let terminal = ai.event_stream(
        sc_ai::SessionId::from(session_id),
        accepted_seq,
        CancellationToken::new(),
    );
    futures_util::pin_mut!(terminal);
    loop {
        let event = terminal.next().await.expect("terminal event").expect("event commit");
        if matches!(event.payload, sc_ai::EventPayload::RunFinished { .. }) {
            break;
        }
    }

    let all_after: Value = client
        .post("/ops/ai.events_after", &json!({"session_id":session_id,"cursor":accepted_seq,"limit":100}))
        .await?;
    let expected: Vec<String> = all_after["data"]["events"]
        .as_array()
        .expect("events")
        .iter()
        .map(|event| event["seq"].as_u64().expect("event sequence").to_string())
        .collect();
    assert!(expected.len() >= 3, "expected approval and stop events: {all_after}");

    // Last-Event-ID takes precedence over the later query cursor. The committed replay
    // sends each event once, then the already-requested drain closes the tail.
    let drain = project.drain.clone();
    let http = reqwest::Client::new();
    let cursor = expected.last().expect("last event");
    let mut replay = http
        .get(format!("{base}/ai/sessions/{session_id}/events?cursor={cursor}"))
        .header("last-event-id", accepted_seq.to_string())
        .send()
        .await?;
    assert_eq!(replay.status(), reqwest::StatusCode::OK);
    // HTTP chunks can split a line or contain several events.
    let mut body = Vec::new();
    let first = loop {
        let chunk = replay.chunk().await?.expect("first replay line");
        body.extend_from_slice(&chunk);
        if let Some(end) = body.iter().position(|&byte| byte == b'\n') {
            break std::str::from_utf8(&body[..end])?;
        }
    };
    assert!(first.starts_with("id: "), "{first}");
    drain.cancel();
    while let Some(chunk) = replay.chunk().await? {
        body.extend_from_slice(&chunk);
    }
    let observed: Vec<_> = std::str::from_utf8(&body)?
        .lines()
        .filter_map(|line| line.strip_prefix("id: "))
        .collect();
    assert_eq!(observed, expected, "SSE replay must be ordered and exactly once");

    let host = endpoint.strip_prefix("tcp:").expect("TCP endpoint");
    let matching_origin = http
        .post(format!("{base}/ops/ai.profiles"))
        .header("origin", format!("http://{host}"))
        .json(&Value::Null)
        .send()
        .await?;
    assert_eq!(matching_origin.status(), reqwest::StatusCode::OK);
    let mismatched_origin = http
        .post(format!("{base}/ops/ai.profiles"))
        .header("origin", "http://elsewhere.example")
        .json(&Value::Null)
        .send()
        .await?;
    // ADR-RT-0008 normalizes a rejected project route to HTTP 400 INPUT.INVALID.
    let mismatch_status = mismatched_origin.status();
    let mismatch_body = mismatched_origin.text().await?;
    assert_eq!(mismatch_status, reqwest::StatusCode::BAD_REQUEST, "{mismatch_body}");
    assert_eq!(serde_json::from_str::<Value>(&mismatch_body)?["error"]["code"], "INPUT.INVALID");
    // REQ-RT-0011 and ADR-RT-0006 define the runtime Host rejection contract.
    let disallowed_host = http
        .post(format!("{base}/ops/ai.profiles"))
        .header("host", "evil.example")
        .header("origin", "http://evil.example")
        .json(&Value::Null)
        .send()
        .await?;
    assert_eq!(disallowed_host.status(), reqwest::StatusCode::BAD_REQUEST);
    let disallowed_host_body: Value = disallowed_host.json().await?;
    assert_eq!(disallowed_host_body["error"]["code"], "RUNTIME.HOST_REJECTED");
    // The SSE project route uses the same ADR-RT-0008 normalization contract.
    let bad_sse_origin = http
        .get(format!("{base}/ai/sessions/{session_id}/events"))
        .header("origin", "http://elsewhere.example")
        .send()
        .await?;
    assert_eq!(bad_sse_origin.status(), reqwest::StatusCode::BAD_REQUEST);
    let bad_sse_body: Value = bad_sse_origin.json().await?;
    assert_eq!(bad_sse_body["error"]["code"], "INPUT.INVALID");

    fixture.shutdown().await?;
    Ok(())
}

#[cfg(feature = "ai")]
#[tokio::test]
async fn empty_allowed_hosts_accepts_native_calls_and_rejects_browser_origin() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = hexide_testing::HangGuard::new();
    let mut project = project::Project::open()
        .await?
        .expect("AI HTTP acceptance requires the generated app database");
    project.allowed_hosts.clear();
    let _ai = ai_fixture::install_fixture_ai(&mut project, FixtureAdapter::new(Vec::new())).await?;
    let fixture = project.serve().await?;
    let endpoint = fixture.endpoint_str();
    let host = endpoint.strip_prefix("tcp:").expect("TCP fixture");
    let base = format!("http://{host}");
    let http = reqwest::Client::new();
    let native = http
        .post(format!("{base}/ops/ai.profiles"))
        .json(&Value::Null)
        .send()
        .await?;
    assert_eq!(native.status(), reqwest::StatusCode::OK);
    let browser = http
        .post(format!("{base}/ops/ai.profiles"))
        .header("origin", format!("http://{host}"))
        .json(&Value::Null)
        .send()
        .await?;
    let status = browser.status();
    let body = browser.text().await?;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(serde_json::from_str::<Value>(&body)?["error"]["code"], "INPUT.INVALID");
    fixture.shutdown().await?;
    Ok(())
}

#[cfg(feature = "ai")]
#[tokio::test]
async fn ai_http_child_failure_is_a_committed_outcome_unknown_event() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = hexide_testing::HangGuard::new();
    let adapter = FixtureAdapter::new(vec![BackendEvent::Finished(RunOutcome::Unknown)]);
    let mut project = project::Project::open()
        .await?
        .expect("AI HTTP acceptance requires the generated app database");
    let ai = ai_fixture::install_fixture_ai(&mut project, adapter).await?;
    let fixture = project.serve().await?;
    let created: Value = fixture.client()
        .post("/ops/ai.create", &json!({"request_id":"failure-create","profile":"local","title":null}))
        .await?;
    assert_eq!(created["ok"], true, "{created}");
    let session_id = created["data"]["session_id"].as_i64().expect("session id");
    let sent: Value = fixture.client()
        .post("/ops/ai.send", &json!({"request_id":"failure-send","session_id":session_id,"text":"fail"}))
        .await?;
    assert_eq!(sent["ok"], true, "{sent}");
    let accepted_seq = sent["data"]["accepted_seq"].as_u64().expect("accepted sequence");
    let events = ai.event_stream(
        sc_ai::SessionId::from(session_id),
        accepted_seq,
        CancellationToken::new(),
    );
    futures_util::pin_mut!(events);
    loop {
        let event = events.next().await.expect("fixture event").expect("event commit");
        if matches!(event.payload, sc_ai::EventPayload::OutcomeUnknown) {
            break;
        }
    }
    let page: Value = fixture.client()
        .post("/ops/ai.events_after", &json!({"session_id":session_id,"cursor":accepted_seq,"limit":100}))
        .await?;
    assert_eq!(page["ok"], true, "{page}");
    assert!(page["data"]["events"].as_array().is_some_and(|items| {
        items.iter().any(|event| event["kind"] == "outcome_unknown")
    }));
    project.drain.cancel();
    fixture.shutdown().await?;
    Ok(())
}
