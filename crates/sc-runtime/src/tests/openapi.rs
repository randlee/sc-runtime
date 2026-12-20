#![cfg(test)]

//! The served document is tested against actual liveness and failure responses.
use axum::{
    Json,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use tower::ServiceExt;
use utoipa_axum::{router::OpenApiRouter, routes};

#[utoipa::path(post, path = "/op", responses((status = 200, description = "project")))]
async fn project(Json(_): Json<String>) {
    // A valid body enters a handler that only the virtual request deadline can end.
    std::future::pending::<()>().await;
}
#[utoipa::path(post, path = "/own", responses((status = 400, description = "project-owned", body = String)))]
async fn own() {}

async fn json(router: axum::Router, uri: &str) -> serde_json::Value {
    let response = router
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap()
}

#[tokio::test(start_paused = true)]
async fn runtime_envelopes_are_declared_without_overwriting_project_statuses() {
    let mut project = OpenApiRouter::new()
        .routes(routes!(project))
        .routes(routes!(own));
    let original = serde_json::to_value(
        &project.get_openapi().paths.paths["/own"]
            .post
            .as_ref()
            .unwrap()
            .responses
            .responses["400"],
    )
    .unwrap();
    let document_only = project.get_openapi().paths.paths["/own"].clone();
    project
        .get_openapi_mut()
        .paths
        .paths
        .insert("/health".into(), document_only);
    let router = crate::router::with_runtime_routes(
        project,
        false,
        &tokio_util::sync::CancellationToken::new(),
    )
    .unwrap();
    let spec = json(router.clone(), "/openapi.json").await;
    assert!(spec["components"]["schemas"].get("Envelope").is_some());
    assert!(spec["components"]["schemas"].get("OpError").is_some());
    let health = &spec["paths"]["/health"]["get"]["responses"]["200"]["content"]["application/json"]
        ["schema"];
    assert_eq!(
        health["$ref"],
        "#/components/schemas/Envelope_HealthBody_HealthBody"
    );
    assert!(spec["paths"]["/health"]["post"].is_null());
    for path in ["/op", "/health", "/own"] {
        let method = if path == "/health" { "get" } else { "post" };
        for status in ["400", "503"] {
            let response = &spec["paths"][path][method]["responses"][status];
            if path == "/own" && status == "400" {
                assert_eq!(response["description"], "project-owned");
                assert_eq!(response, &original);
            } else {
                assert_eq!(
                    response["content"]["application/json"]["schema"]["$ref"],
                    "#/components/schemas/Envelope"
                );
            }
        }
    }
    let mut schema = health.clone();
    schema["components"] = spec["components"].clone();
    let validator = jsonschema::validator_for(&schema).expect("declared health schema resolves");
    let body = json(router.clone(), "/health").await;
    assert!(validator.is_valid(&body), "{body}");
    let mut bad = body;
    bad["ok"] = serde_json::json!("wrong type");
    assert!(
        !validator.is_valid(&bad),
        "schema validation must reject a malformed envelope"
    );

    let router = crate::router::with_request_timeout(
        router,
        std::time::Duration::from_secs(1),
        tokio_util::sync::CancellationToken::new(),
        std::time::Duration::from_secs(1),
    );
    for (status, input, code) in [
        (StatusCode::BAD_REQUEST, "{", "INPUT.INVALID"),
        (
            StatusCode::SERVICE_UNAVAILABLE,
            r#""hold""#,
            "RUNTIME.REQUEST_TIMEOUT",
        ),
    ] {
        let mut schema = spec["paths"]["/op"]["post"]["responses"]
            [status.as_u16().to_string()]["content"]["application/json"]["schema"].clone();
        schema["components"] = spec["components"].clone();
        let validator =
            jsonschema::validator_for(&schema).expect("declared failure schema resolves");
        let response = router
            .clone()
            .oneshot(
                Request::post("/op")
                    .header("content-type", "application/json")
                    .body(Body::from(input))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        let value: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(value["error"]["code"], code);
        assert!(validator.is_valid(&value), "{value}");
        // The generic Envelope success branch must accept a scalar.
        let scalar = serde_json::to_value(sc_command::Envelope::success(42)).unwrap();
        assert!(validator.is_valid(&scalar), "{scalar}");
    }
}
