use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::project::Project;

pub(super) async fn build_project(
    project: &Project,
) -> Result<
    (
        sc_command::Built<{{project-name | replace: "-", "_"}}_daemon::Server>,
        utoipa_axum::router::OpenApiRouter,
    ),
    Box<dyn std::error::Error>,
> {
    Ok({{project-name | replace: "-", "_"}}_daemon::ops::build_with_scripts(
        project.stores.clone(),
        #[cfg(feature = "scripts")]
        project.scripts.clone(),
        #[cfg(feature = "cron")]
        Some((project.cron.clone(), project.cron_allow_process.clone())),
        &{{project-name | replace: "-", "_"}}_daemon::extensions::Context {
            config_dir: &project.config_dir,
            matches: &project.matches,
            drain: project.drain.clone(),
            doctor: project.doctor.clone(),
            extensions: &project.extensions,
            allowed_hosts: &project.allowed_hosts,
        },
    )
    .await?)
}

pub(super) fn assert_description_matches(spec: &Value, described: &Value) {
    assert_eq!(described["paths"], spec["paths"]);
    assert_eq!(described["components"], spec["components"]);
}

pub(super) struct OperationCheck<'a> {
    pub spec: &'a Value,
    pub path: &'a str,
    pub operation: &'a Value,
    pub name: &'a str,
    pub body: Value,
    pub invalid: Value,
}

pub(super) async fn check_operation(
    http: &axum::Router,
    fixture: &sc_runtime::testing::DaemonFixture,
    case: OperationCheck<'_>,
) {
    let OperationCheck { spec, path, operation, name, body, invalid } = case;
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
    assert!(response.status().is_success(), "{name}: {}", response.status());
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("response body");
    let value: Value = serde_json::from_slice(&bytes).expect("success envelope");
    assert_eq!(value["ok"], true, "{name}: {value}");
    validator
        .validate(&value)
        .unwrap_or_else(|error| panic!("{name} success: {error}"));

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
