//! Project router composition and the store readiness probe.

use axum::{extract::State, routing::get};
use sc_command::Envelope;
use service::Stores;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

/// Adds the store readiness probe to the registered operation routes.
///
/// The runtime mounts the process health probe and OpenAPI endpoints.
pub fn router(stores: Stores, built_http: OpenApiRouter{% if ai %}, #[cfg(feature = "ai")] ai: crate::ai::Service, #[cfg(feature = "ai")] drain: tokio_util::sync::CancellationToken, #[cfg(feature = "ai")] allowed_hosts: Vec<String>{% endif %}) -> OpenApiRouter {
    let readiness = OpenApiRouter::with_openapi(ready_openapi())
        .route("/ready", get(ready_route))
        .with_state(stores);
    {% if ai %}
    #[cfg(feature = "ai")]
    {
        let router = built_http.merge(readiness).merge(crate::ai::routes(ai, drain));
        router.layer(axum::middleware::from_fn_with_state(
            allowed_hosts,
            crate::ai_origin::guard,
        ))
    }
    #[cfg(not(feature = "ai"))]
    {
        built_http.merge(readiness)
    }
    {% else %}
    built_http.merge(readiness)
    {% endif %}
}

pub(crate) fn ready_openapi() -> utoipa::openapi::OpenApi {
    ReadyApi::openapi()
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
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
