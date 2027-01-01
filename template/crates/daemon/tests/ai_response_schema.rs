#[cfg(feature = "ai")]
#[path = "support/project.rs"]
mod project;
#[cfg(feature = "ai")]
#[path = "support/ai.rs"]
mod ai_fixture;
#[cfg(feature = "ai")]
#[path = "support/response_schema.rs"]
mod response_schema;

#[cfg(feature = "ai")]
use futures_util::StreamExt;
#[cfg(feature = "ai")]
use sc_ai::{ApprovalKind, BackendEvent, FixtureAdapter};
#[cfg(feature = "ai")]
use serde_json::{Value, json};

#[cfg(feature = "ai")]
#[tokio::test]
async fn every_ai_route_response_matches_declared_schema() {
    let _guard = hexide_testing::HangGuard::new();
    let mut project = project::Project::open()
        .await
        .expect("real application stores")
        .expect("AI response schema proof requires configured databases");
    let ai = ai_fixture::install_fixture_ai(
        &mut project,
        FixtureAdapter::new(vec![BackendEvent::ApprovalRequested {
            native_request: "schema-native-approval".into(),
            kind: ApprovalKind::Command,
            summary: "Schema fixture approval".into(),
        }]),
    )
    .await
    .expect("fixture AI adapter");
    let (built, extension_routes) = response_schema::build_project(&project)
        .await
        .expect("operations");
    let router = {{project-name | replace: "-", "_"}}_daemon::routes::router(
        project.stores.clone(),
        {{project-name | replace: "-", "_"}}_daemon::extensions::wrap(
            built.http.merge(extension_routes),
            &project.allowed_hosts,
            &project.extensions,
        ),
    );
    let (http, document) = router.split_for_parts();
    let spec = serde_json::to_value(document).expect("OpenAPI JSON");
    let (described, _) = {{project-name | replace: "-", "_"}}_daemon::ops::describe_with_extensions(&project.extensions).expect("API description");
    let described = serde_json::to_value(described).expect("API description JSON");
    response_schema::assert_description_matches(&spec, &described);
    let fixture = project.serve().await.expect("runtime router");

    let session = ai
        .create(sc_ai::CreateRequest {
            request_id: sc_ai::RequestId::new("schema-seed-create"),
            profile: "local".into(),
            title: None,
        })
        .await
        .expect("seed AI session");
    ai.send(sc_ai::SendRequest {
        session_id: session.session_id,
        request_id: sc_ai::RequestId::new("schema-seed-send"),
        text: "seed response schema state".into(),
    })
    .await
    .expect("seed AI run");
    let stream = ai.event_stream(session.session_id, 0, project.drain.child_token());
    futures_util::pin_mut!(stream);
    let approval_id = loop {
        let event = stream
            .next()
            .await
            .expect("schema AI event")
            .expect("AI event commit");
        if let sc_ai::EventPayload::ApprovalRequested { approval_id, .. } = event.payload {
            break approval_id.get();
        }
    };
    let send_session = ai
        .create(sc_ai::CreateRequest {
            request_id: sc_ai::RequestId::new("schema-seed-send-session"),
            profile: "local".into(),
            title: None,
        })
        .await
        .expect("seed AI send session");

    for (path, item) in spec["paths"].as_object().expect("paths") {
        let Some(operation) = item.get("post") else {
            continue;
        };
        let name = operation["operationId"].as_str().expect("operation name");
        let body = match name {
            "ai.profiles" => json!(null),
            "ai.create" => json!({"request_id":"schema-create","profile":"local","title":null}),
            "ai.send" => json!({"request_id":"schema-send","session_id":send_session.session_id.get(),"text":"schema send"}),
            "ai.stop" => json!({"session_id":session.session_id.get()}),
            "ai.decide" => json!({"session_id":session.session_id.get(),"approval_id":approval_id,"decision_token":&session.decision_token,"decision":"approve"}),
            "ai.events_after" => json!({"session_id":session.session_id.get(),"cursor":0,"limit":100}),
            _ => continue,
        };
        response_schema::check_operation(
            &http,
            &fixture,
            response_schema::OperationCheck {
                spec: &spec,
                path,
                operation,
                name,
                body,
                invalid: Value::Bool(false),
            },
        )
        .await;
    }
    fixture.shutdown().await.expect("fixture shutdown");
}
