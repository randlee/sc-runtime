//! The served document is tested against the actual liveness response.
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;
use utoipa_axum::{router::OpenApiRouter, routes};

#[utoipa::path(post, path = "/op", responses((status = 200, description = "project")))]
async fn project() {}
#[utoipa::path(post, path = "/own", responses((status = 400, description = "project-owned", body = String)))]
async fn own() {}

async fn json(router: axum::Router, uri: &str) -> serde_json::Value {
    let response = router
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap()
}

#[tokio::test]
async fn runtime_envelopes_are_declared_without_overwriting_project_statuses() {
    let project = OpenApiRouter::new()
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
    assert!(health["$ref"].as_str().unwrap().contains("Envelope"));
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
    let body = json(router, "/health").await;
    assert!(validator.is_valid(&body), "{body}");
    let mut bad = body;
    bad["ok"] = serde_json::json!("wrong type");
    assert!(
        !validator.is_valid(&bad),
        "schema validation must reject a malformed envelope"
    );
}
