#[path = "support/project.rs"]
mod project;

use api_types::{CreateWidget, WidgetName};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn every_route_response_matches_declared_schema() {
    let _guard = hexide_testing::HangGuard::new();
    let project = project::Project::open()
        .await
        .expect("real application stores")
        .expect("response schema proof requires configured databases; set POSTGRES_DATABASE_URL / MYSQL_DATABASE_URL when using remote stores");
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
    );
    let (http, document) = router.clone().split_for_parts();
    let spec = serde_json::to_value(document).expect("OpenAPI JSON");
    let (described, _) = {{project-name | replace: "-", "_"}}_daemon::ops::describe().expect("API description");
    let described = serde_json::to_value(described).expect("API description JSON");
    assert_eq!(described["paths"], spec["paths"]);
    assert_eq!(described["components"], spec["components"]);
    let fixture = project.serve().await.expect("runtime router");

    for (path, item) in spec["paths"].as_object().expect("paths") {
        let Some(operation) = item.get("post") else {
            continue;
        };
        let name = operation["operationId"].as_str().expect("operation name");
        // AI commands launch and supervise external backends. Their live HTTP
        // flow is covered by the AI fixture acceptance, not this CRUD schema loop.
        if name.starts_with("ai.") {
            continue;
        }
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
