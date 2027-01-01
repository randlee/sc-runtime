#[path = "support/project.rs"]
mod project;

use api_types::{CreateWidget, WidgetName};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
{% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
use futures_util::StreamExt;
use serde_json::{Value, json};
{% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

{% if ai %}
#[cfg(feature = "ai")]
async fn install_fixture_ai(
    project: &mut project::Project,
    adapter: sc_ai::FixtureAdapter,
) -> Result<(), Box<dyn std::error::Error>> {
    struct Host {
        clock: std::sync::atomic::AtomicI64,
        tokens: std::sync::atomic::AtomicU64,
    }
    impl sc_ai::AiHost for Host {
        fn now_ms(&self) -> i64 {
            self.clock.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        }
        fn new_token(&self) -> sc_ai::DecisionToken {
            sc_ai::DecisionToken::new(format!(
                "schema-token-{}",
                self.tokens.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            ))
        }
    }
    let backend = sc_ai::BackendName::new("fixture");
    let profiles = std::collections::BTreeMap::from([(
        "local".into(),
        sc_ai::Profile {
            backend: backend.clone(),
            model: None,
            launch: sc_invoke::LaunchSpec::default(),
            workspace: None,
        },
    )]);
    project.ai = sc_ai::Ai::new(
        project.stores.ai_store(),
        profiles,
        sc_ai::AdapterRegistry::new().with(backend, std::sync::Arc::new(adapter)),
        sc_invoke::EnvSources::new(),
        std::sync::Arc::new(Host {
            clock: std::sync::atomic::AtomicI64::new(1),
            tokens: std::sync::atomic::AtomicU64::new(1),
        }),
    )
    .await?;
    project.doctors = sc_command::Doctors::new(Vec::new())
        .register(project.ai.clone())
        .clone();
    Ok(())
}
{% endif %}

#[tokio::test]
async fn every_route_response_matches_declared_schema() {
    let _guard = hexide_testing::HangGuard::new();
    let mut project = project::Project::open()
        .await
        .expect("real application stores")
        .expect("response schema proof requires configured databases; set POSTGRES_DATABASE_URL / MYSQL_DATABASE_URL when using remote stores");
    {% if ai %}
    #[cfg(feature = "ai")]
    install_fixture_ai(&mut project, sc_ai::FixtureAdapter::new(vec![
        sc_ai::BackendEvent::ApprovalRequested {
            native_request: "schema-native-approval".into(),
            kind: sc_ai::ApprovalKind::Command,
            summary: "Schema fixture approval".into(),
        },
    ])).await.expect("fixture AI adapter");
    {% endif %}
    let built = {{project-name | replace: "-", "_"}}_daemon::ops::build_with_scripts(
        project.stores.clone(),
        #[cfg(feature = "scripts")]
        project.scripts.clone(),
        #[cfg(feature = "cron")]
        Some((project.cron.clone(), project.cron_allow_process.clone())),
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        project.ai.clone(),
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        project.doctors.clone(),
    )
    .expect("operations");
    let get_id = seed(&project.stores, "get").await;
    #[cfg(feature = "general-db")]
    let delete_id = seed(&project.stores, "delete").await;
    #[cfg(feature = "general-db")]
    let row_id = seed(&project.stores, "delete row").await;
    #[cfg(feature = "cron")]
    let schedule = seed_cron(&project).await;
    let router = {{project-name | replace: "-", "_"}}_daemon::routes::router(
        project.stores.clone(),
        built.http,
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        project.ai.clone(),
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        project.ai_drain.clone(),
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        project.allowed_hosts.clone(),
    );
    let (http, document) = router.clone().split_for_parts();
    let spec = serde_json::to_value(document).expect("OpenAPI JSON");
    let (described, _) = {{project-name | replace: "-", "_"}}_daemon::ops::describe().expect("API description");
    let described = serde_json::to_value(described).expect("API description JSON");
    let mut operation_paths = spec["paths"].clone();
    {% if ai %}
    #[cfg(feature = "ai")]
    assert!(operation_paths
        .as_object_mut()
        .expect("OpenAPI paths")
        .remove("/ai/sessions/{session_id}/events")
        .is_some(), "AI event route is composed separately from command operations");
    {% endif %}
    assert_eq!(described["paths"], operation_paths);
    assert_eq!(described["components"], spec["components"]);
    let fixture = project.serve().await.expect("runtime router");

    {% if ai %}
    #[cfg(feature = "ai")]
    let (ai_session_id, ai_approval_id, ai_decision_token, ai_send_session_id) = {
        let session = project.ai.create(sc_ai::CreateRequest {
            request_id: sc_ai::RequestId::new("schema-seed-create"),
            profile: "local".into(),
            title: None,
        }).await.expect("seed AI session");
        project.ai.send(sc_ai::SendRequest {
            session_id: session.session_id,
            request_id: sc_ai::RequestId::new("schema-seed-send"),
            text: "seed response schema state".into(),
        }).await.expect("seed AI run");
        let stream = project.ai.event_stream(
            session.session_id,
            0,
            CancellationToken::new(),
        );
        futures_util::pin_mut!(stream);
        let approval_id = loop {
            let event = stream.next().await.expect("schema AI event").expect("AI event commit");
            if let sc_ai::EventPayload::ApprovalRequested { approval_id, .. } = event.payload {
                break approval_id.get();
            }
        };
        let send_session = project.ai.create(sc_ai::CreateRequest {
            request_id: sc_ai::RequestId::new("schema-seed-send-session"),
            profile: "local".into(),
            title: None,
        }).await.expect("seed AI send session");
        (session.session_id.get(), approval_id, session.decision_token, send_session.session_id.get())
    };
    {% endif %}

    for (path, item) in spec["paths"].as_object().expect("paths") {
        let Some(operation) = item.get("post") else {
            continue;
        };
        let name = operation["operationId"].as_str().expect("operation name");
        let body = match name {
            #[cfg(feature = "scripts")]
            name if name == api_types::scripts::SCRIPT_MONTY_EXAMPLE.as_str()
                || name == api_types::scripts::SCRIPT_PYTHON_EXAMPLE.as_str() =>
            {
                json!({"name":"schema"})
            }
            name if name == api_types::WIDGET_CREATE.as_str() => json!({"name": "new"}),
            name if name == api_types::WIDGET_GET.as_str() => json!({"id": get_id}),
            name if name == "system.doctor" => json!({"skip": []}),
            {% if ai %}
            #[cfg(feature = "ai")]
            "ai.profiles" => json!(null),
            #[cfg(feature = "ai")]
            "ai.create" => json!({"request_id":"schema-create","profile":"local","title":null}),
            #[cfg(feature = "ai")]
            "ai.send" => json!({"request_id":"schema-send","session_id":ai_send_session_id,"text":"schema send"}),
            #[cfg(feature = "ai")]
            "ai.stop" => json!({"session_id":ai_session_id}),
            #[cfg(feature = "ai")]
            "ai.decide" => json!({"session_id":ai_session_id,"approval_id":ai_approval_id,"decision_token":&ai_decision_token,"decision":"approve"}),
            #[cfg(feature = "ai")]
            "ai.events_after" => json!({"session_id":ai_session_id,"cursor":0,"limit":100}),
            {% endif %}
            #[cfg(feature = "general-db")]
            name if name == api_types::WIDGET_DELETE.as_str() => json!({"id": delete_id}),
            #[cfg(feature = "general-db")]
            name if name == api_types::DELETE_ROW.as_str() => {
                json!({"table": "widgets", "id": row_id})
            }
            #[cfg(feature = "cron")]
            name if name == api_types::CRON_ADD.as_str() => schedule_body("new-schedule"),
            #[cfg(feature = "cron")]
            name if name == api_types::CRON_LIST.as_str() => json!({}),
            #[cfg(feature = "cron")]
            name if name == api_types::CRON_REMOVE.as_str() => json!({"id": schedule[0]}),
            #[cfg(feature = "cron")]
            name if name == api_types::CRON_ENABLE.as_str() => json!({"id": schedule[1]}),
            #[cfg(feature = "cron")]
            name if name == api_types::CRON_DISABLE.as_str() => json!({"id": schedule[2]}),
            #[cfg(feature = "cron")]
            name if name == api_types::CRON_TRIGGER.as_str() => json!({"id": schedule[3]}),
            other => panic!("no valid test input for {other}"),
        };

        let reference =
            &operation["responses"]["200"]["content"]["application/json"]["schema"]["$ref"];
        assert!(reference.is_string(), "{name} has no response schema");
        let schema = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$ref": reference,
            "components": spec["components"]
        });
        let validator = jsonschema::validator_for(&schema).expect("compile route response schema");
        let request = Request::post(path)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .expect("valid request");
        let response = http.clone().oneshot(request).await.expect("response");
        assert!(
            response.status().is_success(),
            "{name}: {}",
            response.status()
        );
        let bytes = to_bytes(response.into_body(), 1024 * 1024)
            .await
            .expect("response body");
        let value: Value = serde_json::from_slice(&bytes).expect("success envelope");
        assert_eq!(value["ok"], true, "{name}: {value}");
        validator
            .validate(&value)
            .unwrap_or_else(|error| panic!("{name} success: {error}"));

        let invalid = if name == api_types::WIDGET_CREATE.as_str() {
            json!({"name": "x".repeat(api_types::MAX_WIDGET_NAME_LEN + 1)})
        } else {
            Value::Bool(false)
        };
        let rejected: Value = fixture
            .client()
            .post(path, &invalid)
            .await
            .expect("failure envelope");
        assert_eq!(rejected["ok"], false, "{name}: {rejected}");
        assert_eq!(
            rejected["error"]["code"],
            sc_command::codes::INPUT_INVALID.wire(),
            "{name}"
        );
        validator
            .validate(&rejected)
            .unwrap_or_else(|error| panic!("{name} failure: {error}"));
    }
    fixture.shutdown().await.expect("fixture shutdown");
}

async fn seed(stores: &service::Stores, name: &str) -> String {
    service::create_widget(
        stores,
        CreateWidget {
            name: WidgetName::parse(name).expect("name"),
        },
    )
    .await
    .expect("seed widget")
    .id
    .into()
}

#[cfg(feature = "cron")]
fn schedule_body(name: &str) -> Value {
    json!({
        "name": name, "cron": "0 * * * * *",
        "job": {"kind": "monty", "spec": {"source": "[]"}, "timeout": {"secs": hexide_testing::HANG_GUARD.as_secs(), "nanos": 0}},
        "input": null
    })
}

#[cfg(feature = "cron")]
async fn seed_cron(project: &project::Project) -> Vec<i64> {
    let cron = project.cron.clone();
    let mut ids = Vec::new();
    for name in ["remove", "enable", "disable", "trigger"] {
        let item: api_types::CronAdd =
            serde_json::from_value(schedule_body(name)).expect("schedule DTO");
        let added = cron
            .add(sc_cron::NewSchedule {
                name: item.name,
                cron: item.cron,
                job: sc_invoke::Job {
                    kind: sc_invoke::JobKind::new(&item.job.kind).expect("job kind"),
                    spec: item.job.spec,
                    timeout: item.job.timeout,
                },
                input: item.input,
                env: sc_invoke::JobEnv::default(),
                env_source: None,
                env_passthrough: Vec::new(),
            })
            .await
            .expect("seed cron schedule");
        ids.push(added.get());
    }
    ids
}
