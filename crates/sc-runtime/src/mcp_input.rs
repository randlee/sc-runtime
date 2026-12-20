//! Retain bounded original HTTP bytes before RMCP normalizes tool arguments.

use axum::body::{Body, Bytes};
use axum::extract::Request;
use axum::http::{Method, StatusCode, header, request::Parts};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use rmcp::transport::streamable_http_server::StreamableHttpService;
use tokio_util::sync::CancellationToken;

use crate::constants::MCP;

#[derive(Clone)]
struct OriginalBody(Bytes);

const INVALID_BODY: &str = r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"MCP request body cannot be read within its configured limit"}}"#;

/// Reads original MCP HTTP JSON bytes retained before argument normalization.
///
/// Application adapters may deserialize their own canonical request from these
/// bytes when duplicate struct fields matter. The application owns validation;
/// opaque JSON values and unrelated tools receive no extra parsing policy.
/// Returns `None` for requests outside the JSON POST path mounted by `.mcp`.
/// The service's configured body limit and the original request deadline apply.
pub fn mcp_request_body(parts: &Parts) -> Option<&[u8]> {
    parts
        .extensions
        .get::<OriginalBody>()
        .map(|body| body.0.as_ref())
}

/// Mounts the rmcp service at `/mcp` as it was given.
pub(crate) fn with_mcp<S, M>(
    router: axum::Router,
    mut service: StreamableHttpService<S, M>,
    drain: CancellationToken,
    configured_hosts: bool,
) -> axum::Router
where
    S: rmcp::ServerHandler + Send + 'static,
    M: rmcp::transport::streamable_http_server::SessionManager,
{
    service.config.cancellation_token = drain.child_token();
    if configured_hosts {
        service.config = service.config.disable_allowed_hosts();
    }
    let limit = service.config.max_request_body_bytes;
    let service = axum::Router::new()
        .fallback_service(service)
        .layer(axum::middleware::from_fn(move |request, next| {
            retain(request, next, limit)
        }));
    router.nest_service(MCP, service)
}

async fn retain(request: Request, next: Next, limit: usize) -> Response {
    let json = crate::router::media_type(request.headers())
        .is_some_and(|value| value.eq_ignore_ascii_case("application/json"));
    if request.method() != Method::POST || !json {
        return next.run(request).await;
    }
    let (mut parts, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, limit).await {
        Ok(bytes) => bytes,
        Err(error) => {
            let status = if std::error::Error::source(&error)
                .is_some_and(|source| source.is::<http_body_util::LengthLimitError>())
            {
                StatusCode::PAYLOAD_TOO_LARGE
            } else {
                StatusCode::BAD_REQUEST
            };
            return (
                status,
                [(header::CONTENT_TYPE, "application/json")],
                INVALID_BODY,
            )
                .into_response();
        }
    };
    parts.extensions.insert(OriginalBody(bytes.clone()));
    next.run(Request::from_parts(parts, Body::from(bytes)))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, routing::post};
    use std::time::Instant;

    fn limited_router() -> Router {
        Router::new()
            .route("/mcp", post(|| async { StatusCode::OK }))
            .layer(axum::middleware::from_fn(|request, next| {
                retain(request, next, 4)
            }))
    }

    #[tokio::test]
    async fn oversized_mcp_body_returns_413() {
        use tower::ServiceExt;
        let request = Request::builder()
            .method("POST")
            .uri("/mcp")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("12345"))
            .unwrap();
        let response = limited_router().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        assert_eq!(body.as_ref(), INVALID_BODY.as_bytes());
    }

    #[tokio::test]
    async fn failed_mcp_body_read_returns_400() {
        use http_body_util::{BodyExt, Full};
        use tower::ServiceExt;
        let failed = Full::new(Bytes::from_static(b"{}"))
            .map_err(|never| match never {})
            .with_trailers(async { Some(Err(std::io::Error::other("controlled read failure"))) });
        let request = Request::builder()
            .method("POST")
            .uri("/mcp")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::new(failed))
            .unwrap();
        let response = limited_router().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let bytes = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["jsonrpc"], "2.0");
        assert_eq!(body["error"]["code"], -32600);
    }

    #[tokio::test]
    async fn retained_bytes_headers_and_deadline_preserve_opaque_duplicate_keys() {
        let deadline = Instant::now();
        let body = r#"{"params":{"arguments":{"payload":{"x":1,"x":2}}}}"#;
        let route = Router::new()
            .route(
                "/mcp",
                post(move |request: Request| async move {
                    let (parts, body_stream) = request.into_parts();
                    assert_eq!(mcp_request_body(&parts), Some(body.as_bytes()));
                    assert_eq!(parts.extensions.get::<Instant>(), Some(&deadline));
                    assert_eq!(parts.headers["x-probe"], "kept");
                    let bytes = axum::body::to_bytes(body_stream, 1024).await.unwrap();
                    assert_eq!(bytes, body.as_bytes());
                    StatusCode::OK
                }),
            )
            .layer(axum::middleware::from_fn(|request, next| {
                retain(request, next, 1024)
            }));
        let mut request = Request::builder()
            .method("POST")
            .uri("/mcp")
            .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
            .header("x-probe", "kept")
            .body(Body::from(body))
            .unwrap();
        request.extensions_mut().insert(deadline);
        use tower::ServiceExt;
        assert_eq!(
            route.oneshot(request).await.unwrap().status(),
            StatusCode::OK
        );
    }
}
