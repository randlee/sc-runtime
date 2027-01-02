//! One Axum router: project routes, OpenAPI, liveness, and optional `/mcp`.
//!
//! `GET /health` is liveness. The handler reports that this process is serving
//! HTTP. Store and dependency readiness stay on a project route such as
//! `GET /ready`. That path is left unreserved, and `/health` stays liveness.

use crate::constants::{HEALTH, MCP, METRICS, OPENAPI, REQUEST_ID};
use std::error::Error as _;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::Extension;
use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::{MatchedPath, Request};
use axum::http::{HeaderMap, HeaderValue, header, uri::Authority};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::StreamExt;
use rmcp::transport::streamable_http_server::StreamableHttpService;
use sc_command::observability::SharedCanonicalLog;
use sc_command::{Envelope, codes as command_codes};
use sc_error::Error;
use sc_observability_types::{CorrelationId, Level, LogEvent, ServiceName};
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use utoipa::openapi::OpenApi;
use utoipa::{PartialSchema, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::config::host_authority;
use crate::error::RuntimeError;

pub(crate) fn has_media_type(headers: &HeaderMap, expected: &str) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case(expected))
}

/// Per-router request metrics and request-id sequence (not process-global).
#[derive(Clone, Default)]
pub(crate) struct RequestMetrics(Arc<Counters>);

#[derive(Default)]
struct Counters {
    requests: AtomicU64,
    server_errors: AtomicU64,
    next_request_id: AtomicU64,
}

/// Body of the liveness probe `GET /health`.
///
/// `status` is `"ok"` while this process is serving. It does not describe
/// store or dependency readiness. The HTTP response is [`Envelope`]'s server
/// conversion.
#[derive(Debug, Serialize, ToSchema, schemars::JsonSchema)]
struct HealthBody {
    status: &'static str,
}

/// Liveness handler for `GET /health`.
///
/// Succeeds whenever the process can run the handler. A project that needs
/// dependency-aware readiness registers its own route, such as `GET /ready`,
/// on the project router. This handler does not call stores.
#[utoipa::path(get, path = "/health", responses((status = 200, description = "Serving", body = Envelope<HealthBody>)))]
async fn health() -> Envelope<HealthBody> {
    Envelope::success(HealthBody { status: "ok" })
}

#[derive(Debug, Serialize)]
struct MetricsBody {
    requests: u64,
    server_errors: u64,
}

async fn metrics(Extension(metrics): Extension<RequestMetrics>) -> Json<MetricsBody> {
    Json(MetricsBody {
        requests: metrics.0.requests.load(Ordering::Relaxed),
        server_errors: metrics.0.server_errors.load(Ordering::Relaxed),
    })
}

fn accepted_request_id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn request_id_from(request: &Request, metrics: &RequestMetrics) -> HeaderValue {
    request
        .headers()
        .get(REQUEST_ID)
        .filter(|value| value.to_str().is_ok_and(accepted_request_id))
        .cloned()
        .unwrap_or_else(|| {
            let tick = metrics.0.next_request_id.fetch_add(1, Ordering::Relaxed) + 1;
            HeaderValue::try_from(format!("req-{tick}"))
                .unwrap_or(HeaderValue::from_static("req-0"))
        })
}

#[derive(Clone, Copy)]
struct DeadlineCode {
    code: sc_error::Code,
    error: fn() -> Error,
}

const REQUEST_DEADLINE: DeadlineCode = DeadlineCode {
    code: crate::codes::REQUEST_TIMEOUT,
    error: crate::codes::request_timeout,
};
const DRAIN_DEADLINE: DeadlineCode = DeadlineCode {
    code: crate::codes::DRAIN_TIMEOUT,
    error: crate::codes::drain_timeout,
};

/// Test-only expiry input: real-I/O tests retain production cancellation and cleanup.
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct DrainTestControl {
    pub(crate) entered: Arc<tokio::sync::Notify>,
    pub(crate) expired: tokio::sync::watch::Receiver<bool>,
}

async fn stamp_request_id(
    Extension(metrics): Extension<RequestMetrics>,
    Extension(logger): Extension<SharedCanonicalLog>,
    mut request: Request,
    next: Next,
) -> Response {
    let value = request_id_from(&request, &metrics);
    let id = value.to_str().unwrap_or("req-0");
    request.headers_mut().insert(REQUEST_ID, value.clone());
    let method = request.method().as_str().to_owned();
    let path = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("<unmatched>", MatchedPath::as_str)
        .to_owned();
    let started = tokio::time::Instant::now();
    if let Some(event) = request_event(logger.service_name(), id, &method, &path, None) {
        let _ = logger.emit(event);
    }
    let mut response = next.run(request).await;
    metrics.0.requests.fetch_add(1, Ordering::Relaxed);
    if response.status().is_server_error() {
        metrics.0.server_errors.fetch_add(1, Ordering::Relaxed);
    }
    let deadline = response.extensions_mut().remove::<DeadlineCode>();
    let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    if let Some(event) = request_event(
        logger.service_name(),
        id,
        &method,
        &path,
        Some((response.status(), elapsed, deadline)),
    ) {
        let _ = logger.emit(event);
    }
    response.headers_mut().insert(REQUEST_ID, value);
    response
}

fn request_event(
    service: &ServiceName,
    request_id: &str,
    method: &str,
    path: &str,
    terminal: Option<(axum::http::StatusCode, u64, Option<DeadlineCode>)>,
) -> Option<LogEvent> {
    let (action, outcome, deadline, level) = match terminal {
        None => ("request.start", None, None, Level::Info),
        Some((_, _, Some(deadline))) => (
            "request.error",
            Some("timeout"),
            Some(deadline),
            Level::Error,
        ),
        Some((status, _, None)) if status.is_server_error() => {
            ("request.error", Some("server_error"), None, Level::Error)
        }
        Some((status, _, None)) if status.is_client_error() => {
            ("request.finish", Some("client_error"), None, Level::Info)
        }
        Some(_) => ("request.finish", Some("success"), None, Level::Info),
    };
    let request_id = CorrelationId::new(request_id).ok()?;
    let mut event = sc_command::observability::event(
        service.clone(),
        "http.server",
        action,
        level,
        outcome,
        deadline.map(|deadline| {
            (
                deadline.code.wire(),
                deadline.code.message(),
                deadline.code.hint(),
            )
        }),
    )?;
    event.request_id = Some(request_id);
    event.fields.insert("method".into(), method.into());
    event.fields.insert("path".into(), path.into());
    if let Some((status, elapsed, code)) = terminal {
        event
            .fields
            .insert("status".into(), u64::from(status.as_u16()).into());
        event.fields.insert("elapsed_ms".into(), elapsed.into());
        if code.is_some() {
            event
                .fields
                .insert("deadline_remaining_ms".into(), 0_u64.into());
        }
    }
    Some(event)
}

/// Request-id stamping and metrics counting scoped to one router instance.
pub(crate) fn with_request_tracking(
    router: axum::Router,
    metrics: RequestMetrics,
    logger: SharedCanonicalLog,
) -> axum::Router {
    router
        .layer(axum::middleware::from_fn(stamp_request_id))
        .layer(Extension(metrics))
        .layer(Extension(logger))
}

/// Merges the project router with the document route and the liveness route.
///
/// The OpenAPI document is the one `split_for_parts` returns. It is served at
/// `GET /openapi.json`. `GET /health` returns status 200 and a success
/// envelope while the process is serving. That route is liveness only.
/// Dependency readiness is a project route (for example `GET /ready`); this
/// function does not mount or reserve that path.
///
/// # Errors
///
/// Returns [`crate::RuntimeError::RouteConflict`] when the project router already
/// defines a reserved path, so axum does not panic on the later `route`.
pub(crate) fn with_runtime_routes(
    openapi: OpenApiRouter,
    check_mcp: bool,
    drain: &CancellationToken,
) -> Result<axum::Router, sc_error::Error> {
    let (router, mut api) = openapi.split_for_parts();
    let router = if router.has_routes() {
        router.route_layer(axum::middleware::from_fn(invalid_input_envelopes))
    } else {
        router
    };
    let router = end_streams_on_drain(router, drain.clone());
    for path in reserved_paths(check_mcp) {
        let conflicts = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if path == MCP {
                axum::Router::new()
                    .without_v07_checks()
                    .nest_service(path, axum::Router::new())
                    .merge(router.clone())
            } else {
                axum::Router::new()
                    .without_v07_checks()
                    .route_service(path, axum::routing::any(|| async {}))
                    .merge(router.clone())
            }
        }));
        if let Err(payload) = conflicts {
            return Err(route_conflict_or_resume(path, payload));
        }
    }
    let (health_router, health_api) = OpenApiRouter::new()
        .routes(utoipa_axum::routes!(health))
        .split_for_parts();
    api.paths.paths.remove(HEALTH);
    api.merge(health_api);
    declare_runtime_envelopes(&mut api);
    let api = Arc::new(api);
    let reserved = axum::Router::new()
        .without_v07_checks()
        .route(
            OPENAPI,
            get(move || {
                let api = Arc::clone(&api);
                async move { Json(api.as_ref().clone()) }
            }),
        )
        .route(METRICS, get(metrics));
    Ok(reserved
        .merge(health_router.without_v07_checks())
        .merge(router))
}

#[derive(ToSchema)]
#[schema(value_type = Value)]
struct AnyData(());

impl schemars::JsonSchema for AnyData {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("AnyData")
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        true.into()
    }
}

fn declare_runtime_envelopes(api: &mut OpenApi) {
    use utoipa::openapi::{Ref, content::ContentBuilder, response::ResponseBuilder};
    let mut schemas = vec![("Envelope".into(), Envelope::<AnyData>::schema())];
    Envelope::<AnyData>::schemas(&mut schemas);
    // The success branch embeds its payload schema directly.
    schemas.retain(|(name, _)| name != AnyData::name().as_ref());
    api.components
        .get_or_insert_default()
        .schemas
        .extend(schemas);
    let envelope = ResponseBuilder::new()
        .description("Runtime failure")
        .content(
            "application/json",
            ContentBuilder::new()
                .schema(Some(Ref::from_schema_name("Envelope")))
                .build(),
        )
        .build();
    for path in api.paths.paths.values_mut() {
        for operation in [
            &mut path.get,
            &mut path.put,
            &mut path.post,
            &mut path.delete,
            &mut path.options,
            &mut path.head,
            &mut path.patch,
            &mut path.trace,
            &mut path.query,
        ]
        .into_iter()
        .flatten()
        .chain(path.additional_operations.values_mut())
        {
            for status in ["400", "503"] {
                operation
                    .responses
                    .responses
                    .entry(status.into())
                    .or_insert_with(|| envelope.clone().into());
            }
        }
    }
}

/// Project streams finish on drain; ordinary response bodies keep their drain budget.
pub(crate) fn end_streams_on_drain(router: axum::Router, drain: CancellationToken) -> axum::Router {
    router.layer(axum::middleware::map_response(move |response: Response| {
        let drain = drain.clone();
        async move {
            if has_media_type(response.headers(), "text/event-stream") {
                let (parts, body) = response.into_parts();
                Response::from_parts(
                    parts,
                    Body::from_stream(body.into_data_stream().take_until(drain.cancelled_owned())),
                )
            } else {
                response
            }
        }
    }))
}

/// Converts non-JSON client errors from project routes to runtime envelopes.
pub(crate) async fn invalid_input_envelopes(request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    if !response.status().is_client_error()
        || has_media_type(response.headers(), "application/json")
    {
        return response;
    }
    let (parts, body) = response.into_parts();
    let reason = parts.status.canonical_reason().unwrap_or("Client Error");
    let bytes = match to_bytes(body, crate::constants::INVALID_INPUT_BODY_LIMIT).await {
        Ok(bytes) => bytes,
        Err(error)
            if error
                .source()
                .is_some_and(|cause| cause.is::<http_body_util::LengthLimitError>()) =>
        {
            axum::body::Bytes::new()
        }
        Err(error) => {
            return Response::from_parts(
                parts,
                Body::from_stream(futures_util::stream::once(async {
                    Err::<axum::body::Bytes, _>(error)
                })),
            );
        }
    };
    let message = if bytes.is_empty() {
        reason.into()
    } else {
        String::from_utf8_lossy(&bytes)
    };
    Envelope::<()>::from(Err(command_codes::input_invalid(message))).into_response()
}

/// Replaces the router fallback after all explicit project/runtime routes are present.
pub(crate) fn with_ui(router: axum::Router, dir: &std::path::Path) -> axum::Router {
    router.fallback_service(
        tower_http::services::ServeDir::new(dir)
            .fallback(tower_http::services::ServeFile::new(dir.join("index.html"))),
    )
}

/// Applies the parsed configuration to the TCP router.
pub(crate) fn with_host_check(router: axum::Router, allowed: Vec<Authority>) -> axum::Router {
    if allowed.is_empty() {
        return router;
    }
    router.layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let host = request
                .headers()
                .get(header::HOST)
                .and_then(|value| value.to_str().ok())
                .and_then(host_authority);
            let accepted = host.is_some_and(|host| {
                allowed.iter().any(|entry| {
                    entry.host().eq_ignore_ascii_case(host.host())
                        && (entry.port().is_none() || entry == &host)
                })
            });
            async move {
                if accepted {
                    next.run(request).await
                } else {
                    Envelope::<()>::from(Err(crate::codes::host_rejected())).into_response()
                }
            }
        },
    ))
}

fn route_conflict_or_resume(path: &str, payload: Box<dyn std::any::Any + Send>) -> sc_error::Error {
    let message = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied());
    if message.is_some_and(|message| {
        message.starts_with("Overlapping method route.")
            || (message.starts_with("Invalid route ")
                && message
                    .contains("Insertion failed due to conflict with previously registered route:"))
    }) {
        RuntimeError::route_conflict(path)
    } else {
        std::panic::resume_unwind(payload)
    }
}

/// Applies a handler timeout and a shutdown drain bound to the assembled router.
///
/// `shutdown` becomes true when the daemon starts graceful shutdown. A handler
/// still running then has `drain` left. A handler that exceeds `limit` from
/// the start of the request is the request-timeout case. Both failures use
/// unavailable class, which selects HTTP status 503. The codes are
/// `RUNTIME.REQUEST_TIMEOUT` and `RUNTIME.DRAIN_TIMEOUT`. Each envelope
/// carries the recovery text as an error hint.
///
/// When `limit` elapses, the middleware returns that 503 and drops the handler
/// future. Drop cancels the future at its next `.await`. Cancellation is
/// cooperative: work that is not at an `.await`, or that the handler already
/// spawned onto another task, can keep running after the client has the
/// timeout response. This middleware does not detach the handler. A store
/// transaction that is still open at that `.await` rolls back when its future
/// is dropped.
pub(crate) fn with_request_timeout(
    router: axum::Router,
    limit: Duration,
    shutdown: CancellationToken,
    drain: Duration,
) -> axum::Router {
    router.layer(axum::middleware::from_fn(move |request, next: Next| {
        let shutdown = shutdown.clone();
        async move { enforce_deadlines(request, next, limit, &shutdown, drain).await }
    }))
}

async fn enforce_deadlines(
    mut request: Request,
    next: Next,
    limit: Duration,
    shutdown: &CancellationToken,
    drain: Duration,
) -> Response {
    #[cfg(test)]
    let drain_test = request.extensions().get::<DrainTestControl>().cloned();
    let deadline = tokio::time::Instant::now() + limit;
    // Project HTTP/MCP adapters forward this same absolute deadline to their
    // owned executor. Do not restart the request budget inside an operation.
    request.extensions_mut().insert(deadline.into_std());
    let handler = next.run(request);
    tokio::pin!(handler);
    match tokio::time::timeout_at(
        deadline,
        race_handler_or_shutdown(handler.as_mut(), shutdown),
    )
    .await
    {
        Ok(Some(response)) => response,
        // Dropping `handler` with this function cancels it. See [`with_request_timeout`].
        Err(_elapsed) => deadline_response(REQUEST_DEADLINE),
        Ok(None) => {
            drain_handler(
                handler,
                deadline,
                drain,
                #[cfg(test)]
                drain_test,
            )
            .await
        }
    }
}

/// Returns the handler response, or `None` when shutdown has started.
///
/// The handler stays in the caller's [`Pin`] when shutdown wins, so the drain
/// bound can keep polling it. `timeout_at` on this future is the request limit.
async fn race_handler_or_shutdown(
    handler: Pin<&mut impl Future<Output = Response>>,
    shutdown: &CancellationToken,
) -> Option<Response> {
    tokio::select! {
        biased;
        response = handler => Some(response),
        () = shutdown.cancelled() => None,
    }
}

async fn drain_handler(
    handler: Pin<&mut impl Future<Output = Response>>,
    request_deadline: tokio::time::Instant,
    drain: Duration,
    #[cfg(test)] test: Option<DrainTestControl>,
) -> Response {
    let drain_deadline = tokio::time::Instant::now() + drain;
    let request_first = request_deadline <= drain_deadline;
    let bound = request_deadline.min(drain_deadline);
    #[cfg(test)]
    let bound = if let Some(mut control) = test {
        control.entered.notify_one();
        control
            .expired
            .wait_for(|expired| *expired)
            .await
            .expect("test owns the drain-expiry sender");
        tokio::time::Instant::now()
    } else {
        bound
    };
    match tokio::time::timeout_at(bound, handler).await {
        Ok(response) => response,
        Err(_elapsed) if request_first => deadline_response(REQUEST_DEADLINE),
        Err(_elapsed) => deadline_response(DRAIN_DEADLINE),
    }
}

/// Failure envelope whose status comes from the shared error class table.
fn deadline_response(row: DeadlineCode) -> Response {
    let error = (row.error)();
    let mut response = Envelope::<()>::from(Err(error)).into_response();
    response.extensions_mut().insert(row);
    response
}

/// Mounts the rmcp service at `/mcp` using a child of the daemon's drain token.
/// Disables rmcp's Host check only when the router has a configured allow-list.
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
            crate::mcp_input::retain(request, next, limit)
        }));
    router.nest_service(MCP, service)
}

/// Tracks logical MCP sessions, rather than individual HTTP requests or SSE bodies.
pub(crate) fn with_mcp_doctor(
    router: axum::Router,
    state: crate::doctor::McpCheck,
) -> axum::Router {
    struct Mount(crate::doctor::McpCheck);
    impl Drop for Mount {
        fn drop(&mut self) {
            *self.0.sessions() = None;
        }
    }
    *state.sessions() = Some(Default::default());
    let mount = Arc::new(Mount(state));
    router.layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let mount = Arc::clone(&mount);
            async move {
                if !matches!(request.uri().path(), MCP | "/mcp/") {
                    return next.run(request).await;
                }
                let deleting = request.method() == axum::http::Method::DELETE;
                let session = request
                    .headers()
                    .get("mcp-session-id")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned);
                let response = next.run(request).await;
                if let Some(sessions) = mount.0.sessions().as_mut() {
                    if (deleting && response.status().is_success())
                        || response.status() == axum::http::StatusCode::NOT_FOUND
                    {
                        if let Some(session) = session {
                            sessions.remove(session.as_str());
                        }
                    } else if response.status().is_success()
                        && let Some(session) = response
                            .headers()
                            .get("mcp-session-id")
                            .and_then(|value| value.to_str().ok())
                    {
                        sessions.insert(Arc::from(session));
                    }
                }
                response
            }
        },
    ))
}

pub(crate) fn reserved_paths(check_mcp: bool) -> impl Iterator<Item = &'static str> {
    [HEALTH, OPENAPI, METRICS]
        .into_iter()
        .chain(check_mcp.then_some(MCP))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use axum::routing::get;
    use tokio::sync::oneshot;
    use tower::ServiceExt;

    use crate::constants::HANG_GUARD;
    use sc_transport::HANDLER_TIMEOUT;

    // D46/C1: the router and transport share the command status classes.
    #[test]
    fn shared_class_descriptions_match_command() {
        let conflicts = sc_error::conflicting_classes(&[
            command_codes::CATALOG,
            crate::codes::CATALOG,
            sc_transport::codes::CATALOG,
        ]);
        assert!(conflicts.is_empty(), "conflicting classes: {conflicts:?}");
    }

    fn blocked_route() -> (axum::Router, oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (entered, started) = oneshot::channel();
        let (release, released) = oneshot::channel();
        let control = Arc::new(std::sync::Mutex::new(Some((entered, released))));
        let router = axum::Router::new()
            .route("/fast", get(|| async { "ok" }))
            .route(
                "/slow",
                get(move || {
                    let (entered, released) = control
                        .lock()
                        .expect("route control")
                        .take()
                        .expect("one controlled request");
                    async move {
                        entered.send(()).expect("handler entry witness");
                        released.await.expect("test controls handler completion");
                        "late response"
                    }
                }),
            );
        (router, started, release)
    }

    async fn json_body(response: Response) -> serde_json::Value {
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        serde_json::from_slice(&bytes).expect("JSON body")
    }

    #[test]
    fn health_descendant_is_allowed() {
        let router = OpenApiRouter::new().route("/health/x", get(|| async { "ok" }));
        assert!(
            with_runtime_routes(router, false, &tokio_util::sync::CancellationToken::new()).is_ok()
        );
    }

    #[test]
    fn only_known_route_conflicts_are_converted() {
        for message in [
            "Overlapping method route. Handler already exists",
            "Invalid route /x: Insertion failed due to conflict with previously registered route: /y",
        ] {
            let error = route_conflict_or_resume(HEALTH, Box::new(message));
            assert_eq!(error.code().wire(), "RUNTIME.ROUTE_CONFLICT");
            assert_eq!(
                RuntimeError::of(&error),
                Some(RuntimeError::RouteConflict { path: HEALTH })
            );
        }
        let panic = std::panic::catch_unwind(|| route_conflict_or_resume(HEALTH, Box::new(42_u32)))
            .unwrap_err();
        assert_eq!(panic.downcast_ref::<u32>(), Some(&42));
        let panic = std::panic::catch_unwind(|| {
            route_conflict_or_resume(
                HEALTH,
                Box::new(String::from("Invalid route: unrelated failure")),
            )
        })
        .unwrap_err();
        assert_eq!(
            panic.downcast_ref::<String>().map(String::as_str),
            Some("Invalid route: unrelated failure")
        );
    }

    #[test]
    fn literal_v07_segments_are_preserved_and_reserved_paths_still_conflict() {
        let project = axum::Router::new()
            .without_v07_checks()
            .route("/:literal", get(|| async { "ok" }))
            .route("/*literal", get(|| async { "also ok" }));
        assert!(
            with_runtime_routes(
                OpenApiRouter::from(project.clone()),
                true,
                &tokio_util::sync::CancellationToken::new()
            )
            .is_ok()
        );
        let project = project.route(HEALTH, get(|| async { "conflict" }));
        let error = with_runtime_routes(
            OpenApiRouter::from(project),
            true,
            &tokio_util::sync::CancellationToken::new(),
        )
        .expect_err("reserved");
        assert_eq!(error.code().wire(), "RUNTIME.ROUTE_CONFLICT");
    }

    #[test]
    fn mcp_static_descendant_can_coexist_with_nested_service() {
        let router = OpenApiRouter::new().route("/mcp/x", get(|| async { "ok" }));
        let router = with_runtime_routes(router, true, &tokio_util::sync::CancellationToken::new())
            .expect("no conflict");
        let _mounted = router.nest_service(MCP, axum::Router::new());
    }

    #[test]
    fn non_openapi_reserved_paths_conflict_for_any_method() {
        for path in [HEALTH, OPENAPI, METRICS, MCP, "/mcp/"] {
            let router = OpenApiRouter::new().route(path, axum::routing::post(|| async {}));
            let error =
                with_runtime_routes(router, true, &tokio_util::sync::CancellationToken::new())
                    .expect_err("reserved path");
            assert_eq!(error.code().wire(), "RUNTIME.ROUTE_CONFLICT", "{path}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn slow_handler_returns_request_timeout() {
        let shutdown_rx = CancellationToken::new();
        let (router, mut started, release) = blocked_route();
        let router = with_request_timeout(
            router,
            HANDLER_TIMEOUT,
            shutdown_rx,
            crate::constants::DRAIN_TIMEOUT,
        );
        let fast = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/fast")
                    .body(Body::empty())
                    .expect("fast request"),
            )
            .await
            .expect("fast");
        assert_eq!(fast.status(), StatusCode::OK);
        let slow = router.oneshot(
            Request::builder()
                .uri("/slow")
                .body(Body::empty())
                .expect("slow request"),
        );
        tokio::pin!(slow);
        tokio::select! {
            entered = &mut started => entered.expect("handler started"),
            response = &mut slow => panic!("controlled handler returned before expiry: {response:?}"),
        }
        tokio::time::advance(HANDLER_TIMEOUT + Duration::from_secs(1)).await;
        let response = tokio::time::timeout(HANG_GUARD, slow)
            .await
            .expect("request completed")
            .expect("slow response");
        let status = response.status();
        let body = json_body(response).await;
        assert_unavailable_envelope(
            &status,
            &body,
            crate::codes::REQUEST_TIMEOUT.wire(),
            crate::codes::REQUEST_TIMEOUT.message(),
            crate::codes::REQUEST_TIMEOUT.hint(),
        );
        assert!(
            release.send(()).is_err(),
            "timed-out handler was dropped, so it cannot respond later"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_during_handler_returns_drain_envelope() {
        let shutdown_rx = CancellationToken::new();
        shutdown_rx.cancel();
        let (router, mut started, release) = blocked_route();
        let router = with_request_timeout(
            router,
            HANG_GUARD,
            shutdown_rx,
            crate::constants::DRAIN_TIMEOUT,
        );
        let slow = router.oneshot(
            Request::builder()
                .uri("/slow")
                .body(Body::empty())
                .expect("slow request"),
        );
        tokio::pin!(slow);
        tokio::select! {
            entered = &mut started => entered.expect("handler started"),
            response = &mut slow => panic!("controlled handler returned before drain expiry: {response:?}"),
        }
        tokio::time::advance(crate::constants::DRAIN_TIMEOUT + Duration::from_secs(1)).await;
        let response = tokio::time::timeout(HANG_GUARD, slow)
            .await
            .expect("drain completed")
            .expect("slow response");
        let status = response.status();
        let body = json_body(response).await;
        assert_unavailable_envelope(
            &status,
            &body,
            crate::codes::DRAIN_TIMEOUT.wire(),
            crate::codes::DRAIN_TIMEOUT.message(),
            crate::codes::DRAIN_TIMEOUT.hint(),
        );
        assert!(release.send(()).is_err(), "drained handler was dropped");
    }

    #[tokio::test(start_paused = true)]
    async fn controlled_expiry_preserves_request_deadline_precedence() {
        let shutdown = CancellationToken::new();
        shutdown.cancel();
        let (_expire, expired) = tokio::sync::watch::channel(true);
        let (router, _started, release) = blocked_route();
        let router = with_request_timeout(
            router,
            HANDLER_TIMEOUT,
            shutdown,
            crate::constants::DRAIN_TIMEOUT + Duration::from_secs(1),
        );
        let mut request = Request::builder()
            .uri("/slow")
            .body(Body::empty())
            .expect("request");
        request.extensions_mut().insert(DrainTestControl {
            entered: Arc::new(tokio::sync::Notify::new()),
            expired,
        });
        let response = tokio::time::timeout(HANG_GUARD, router.oneshot(request))
            .await
            .expect("controlled expiry completed")
            .expect("response");
        let status = response.status();
        let body = json_body(response).await;
        assert_unavailable_envelope(
            &status,
            &body,
            crate::codes::REQUEST_TIMEOUT.wire(),
            crate::codes::REQUEST_TIMEOUT.message(),
            crate::codes::REQUEST_TIMEOUT.hint(),
        );
        assert!(release.send(()).is_err(), "expired handler was dropped");
    }

    fn assert_unavailable_envelope(
        status: &reqwest::StatusCode,
        body: &serde_json::Value,
        code: &str,
        message: &str,
        recovery: &str,
    ) {
        assert_eq!(status.as_u16(), 503);
        assert_eq!(body["ok"], false);
        assert_eq!(body["error"]["class"], "UNAVAILABLE");
        assert_eq!(body["error"]["code"], code);
        assert_eq!(body["error"]["message"], message);
        assert_eq!(body["error"]["hints"][0], recovery);
    }

    #[test]
    fn with_runtime_routes_rejects_reserved_health() {
        let openapi = OpenApiRouter::new().route(HEALTH, get(|| async { "nope" }));
        let err = with_runtime_routes(openapi, false, &tokio_util::sync::CancellationToken::new())
            .expect_err("overlap");
        assert_eq!(err.code().wire(), "RUNTIME.ROUTE_CONFLICT");
    }

    #[tokio::test]
    async fn health_reuses_request_id_and_metrics_count() {
        let request_metrics = RequestMetrics::default();
        let router = with_request_tracking(
            axum::Router::new()
                .route(HEALTH, get(health))
                .route(METRICS, get(metrics)),
            request_metrics,
            Arc::new(sc_command::observability::NoopCanonicalLog::named_or_default("sc-runtime")),
        );
        let health_response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(HEALTH)
                    .header(REQUEST_ID, "cli-1")
                    .body(Body::empty())
                    .expect("health request"),
            )
            .await
            .expect("health");
        assert_eq!(
            health_response
                .headers()
                .get(REQUEST_ID)
                .and_then(|value| value.to_str().ok()),
            Some("cli-1")
        );
        let metrics = router
            .oneshot(
                Request::builder()
                    .uri(METRICS)
                    .body(Body::empty())
                    .expect("metrics request"),
            )
            .await
            .expect("metrics");
        let body = json_body(metrics).await;
        let requests = body["requests"].as_u64().expect("requests");
        assert_eq!(requests, 1, "{body}");
    }
}

#[cfg(all(test, feature = "test-util"))]
#[path = "router/instrument_router_tests.rs"]
mod instrument_router_tests;

#[cfg(test)]
mod stream_tests {
    use super::*;
    use sc_command::Doctor;
    use std::convert::Infallible;
    use tower::ServiceExt;

    #[derive(Clone)]
    struct DoctorServer;
    impl rmcp::ServerHandler for DoctorServer {}

    async fn mcp_call(
        router: &axum::Router,
        method: &str,
        session: Option<&str>,
        body: &str,
    ) -> Response {
        let mut request = Request::builder()
            .method(method)
            .uri(MCP)
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-11-25");
        if let Some(session) = session {
            request = request.header("mcp-session-id", session);
        }
        router
            .clone()
            .oneshot(request.body(Body::from(body.to_owned())).unwrap())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn mcp_doctor_tracks_logical_open_close_missing_and_mount_drop() {
        use rmcp::transport::streamable_http_server::{
            SessionManager, StreamableHttpServerConfig, session::local::LocalSessionManager,
        };
        let manager = Arc::new(LocalSessionManager::default());
        let (_, state) =
            crate::doctor::register(sc_command::Doctors::default(), Some(manager.clone()));
        let service = StreamableHttpService::new(
            || Ok(DoctorServer),
            Arc::clone(&manager),
            StreamableHttpServerConfig::default().with_json_response(true),
        );
        let router = with_mcp_doctor(
            with_mcp(
                axum::Router::new(),
                service,
                CancellationToken::new(),
                false,
            ),
            state.clone(),
        );
        assert_eq!(
            state.check().await[0].message,
            "MCP endpoint mounted; 0 sessions opened and not closed"
        );
        let invalid = mcp_call(&router, "POST", None, "not JSON").await;
        assert!(!invalid.status().is_success());
        let mut sessions = Vec::new();
        for id in [1, 2] {
            let body = format!(
                r#"{{"jsonrpc":"2.0","id":{id},"method":"initialize","params":{{"protocolVersion":"2025-11-25","capabilities":{{}},"clientInfo":{{"name":"doctor-test","version":"1"}}}}}}"#
            );
            let response = mcp_call(&router, "POST", None, &body).await;
            assert_eq!(response.status(), axum::http::StatusCode::OK);
            sessions.push(
                response.headers()["mcp-session-id"]
                    .to_str()
                    .unwrap()
                    .to_owned(),
            );
            to_bytes(response.into_body(), usize::MAX).await.unwrap();
        }
        assert_eq!(
            state.check().await[0].message,
            "MCP endpoint mounted; 2 sessions opened and not closed"
        );
        let response = mcp_call(&router, "DELETE", Some(&sessions[0]), "").await;
        assert!(response.status().is_success());
        drop(response);
        assert_eq!(
            state.check().await[0].message,
            "MCP endpoint mounted; 1 sessions opened and not closed"
        );
        let stream = mcp_call(&router, "GET", Some(&sessions[1]), "").await;
        assert!(stream.status().is_success());
        drop(stream);
        // Losing one HTTP stream is not the end of the logical session.
        assert!(state.check().await[0].message.contains("1 sessions"));
        // rmcp's expiry worker calls this same manager method. No HTTP follow-up.
        manager
            .close_session(&sessions[1].clone().into())
            .await
            .unwrap();
        let expired = &state.check().await[0];
        assert_eq!(
            expired.message,
            "MCP endpoint mounted; 0 sessions opened and not closed"
        );
        assert!(expired.hint.is_empty());
        let response = mcp_call(&router, "GET", Some(&sessions[1]), "").await;
        assert_eq!(response.status(), axum::http::StatusCode::NOT_FOUND);
        drop(response);
        assert_eq!(
            state.check().await[0].message,
            "MCP endpoint mounted; 0 sessions opened and not closed"
        );
        let response = mcp_call(&router, "POST", None, r#"{"jsonrpc":"2.0","id":3,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"doctor-test","version":"1"}}}"#).await;
        assert!(response.status().is_success());
        to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(state.check().await[0].message.contains("1 sessions"));
        drop(router);
        let finding = &state.check().await[0];
        assert_eq!(finding.level, sc_command::DoctorLevel::Warn);
        assert_eq!(
            finding.message,
            "MCP endpoint not mounted; 0 sessions opened and not closed"
        );
    }

    #[tokio::test]
    async fn json_bodies_are_not_cut_at_drain() {
        let drain = CancellationToken::new();
        drain.cancel();
        let router = end_streams_on_drain(
            axum::Router::new().route("/json", get(|| async { Json("whole body") })),
            drain,
        );
        let response = router
            .oneshot(Request::builder().uri("/json").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(
            to_bytes(response.into_body(), usize::MAX).await.unwrap(),
            "\"whole body\""
        );
    }

    #[tokio::test]
    async fn event_stream_media_type_ignores_case_and_parameters() {
        for content_type in [
            "text/event-stream",
            "text/event-stream; charset=utf-8",
            "Text/Event-Stream; charset=utf-8",
        ] {
            let drain = CancellationToken::new();
            let stop = drain.clone();
            let router = end_streams_on_drain(
                axum::Router::new().route(
                    "/sse",
                    get(move || async move {
                        (
                            [(header::CONTENT_TYPE, content_type)],
                            Body::from_stream(
                                futures_util::stream::once(async {
                                    Ok::<_, Infallible>("data: first\n\n")
                                })
                                .chain(futures_util::stream::pending()),
                            ),
                        )
                    }),
                ),
                drain,
            );
            let response = router
                .oneshot(Request::builder().uri("/sse").body(Body::empty()).unwrap())
                .await
                .unwrap();
            let mut stream = response.into_body().into_data_stream();
            assert_eq!(stream.next().await.unwrap().unwrap(), "data: first\n\n");
            stop.cancel();
            assert!(stream.next().await.is_none());
        }
    }
}
