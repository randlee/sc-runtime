//! Project router composition and the store readiness probe.

use axum::{extract::State, routing::get};
use sc_command::Envelope;
use service::Stores;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

/// Adds the store readiness probe to the registered operation routes.
///
/// The runtime mounts the process health probe and OpenAPI endpoints.
pub fn router(stores: Stores, built_http: OpenApiRouter) -> OpenApiRouter {
    let readiness = OpenApiRouter::with_openapi(ready_openapi())
        .route("/ready", get(ready_route))
        .with_state(stores);
    built_http.merge(readiness)
}

pub(crate) fn ready_openapi() -> utoipa::openapi::OpenApi {
    ReadyApi::openapi()
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema, schemars::JsonSchema)]
struct ReadyBody {
    /// Whether the configured stores can answer queries.
    status: &'static str,
}

#[derive(OpenApi)]
#[openapi(paths(ready_route))]
struct ReadyApi;

/// Probes store readiness. This is a diagnostic route, without an MCP tool or CLI command.
#[utoipa::path(
    get,
    path = "/ready",
    description = "Probes the configured stores. This diagnostic has no MCP tool or CLI command.",
    responses((status = 200, description = "Stores are reachable", body = Envelope<ReadyBody>))
)]
async fn ready_route(State(stores): State<Stores>) -> Envelope<ReadyBody> {
    Envelope::from(
        service::ready(&stores)
            .await
            .map(|()| ReadyBody { status: "ready" }),
    )
}
