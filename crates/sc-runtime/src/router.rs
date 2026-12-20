//! One Axum router: project routes, OpenAPI, liveness, and optional `/mcp`.
//!
//! `GET /health` is liveness. The handler reports that this process is serving
//! HTTP. Store and dependency readiness stay on a project route such as
//! `GET /ready`. That path is left unreserved, and `/health` stays liveness.

use crate::constants::{
    CODE_DRAIN_TIMEOUT, CODE_HOST_REJECTED, CODE_REQUEST_TIMEOUT, DRAIN_TIMEOUT_BODY,
    DRAIN_TIMEOUT_RECOVERY, HEALTH, MCP, METRICS, OPENAPI, REQUEST_ID, REQUEST_TIMEOUT_BODY,
    REQUEST_TIMEOUT_RECOVERY,
};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::Extension;
use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::{MatchedPath, Request};
use axum::http::{header, uri::Authority};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::StreamExt;
use rmcp::transport::streamable_http_server::StreamableHttpService;
use sc_command::observability::SharedCanonicalLog;
use sc_command::{Envelope, ErrorKind, OpError};
use sc_observability_types::{CorrelationId, Level, LogEvent, ServiceName};
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use utoipa::openapi::OpenApi;
use utoipa::{PartialSchema, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::error::RuntimeError;

/// Per-router request metrics and request-id sequence (not process-global).
#[derive(Clone, Default)]
pub(crate) struct RequestMetrics {
    inner: Arc<RequestMetricsInner>,
}

#[derive(Default)]
struct RequestMetricsInner {
    requests: AtomicU64,
    server_errors: AtomicU64,
    next_request_id: AtomicU64,
}

impl RequestMetrics {
    pub(crate) fn new() -> Self {
        Self {
            inner: Arc::new(RequestMetricsInner {
                next_request_id: AtomicU64::new(1),
                ..RequestMetricsInner::default()
            }),
        }
    }
}

/// Body of the liveness probe `GET /health`.
///
/// `status` is `"ok"` while this process is serving. It does not describe
/// store or dependency readiness. The HTTP response is [`Envelope`]'s server
/// conversion.
#[derive(Debug, Serialize, ToSchema)]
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
        requests: metrics.inner.requests.load(Ordering::Relaxed),
        server_errors: metrics.inner.server_errors.load(Ordering::Relaxed),
    })
}

fn accepted_request_id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn request_id_from(request: &Request, metrics: &RequestMetrics) -> String {
    request
        .headers()
        .get(REQUEST_ID)
        .and_then(|value| value.to_str().ok())
        .filter(|value| accepted_request_id(value))
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let tick = metrics
                .inner
                .next_request_id
                .fetch_add(1, Ordering::Relaxed);
            format!("req-{tick}")
        })
}

#[derive(Clone, Copy)]
struct DeadlineCode(&'static str);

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
    let id = request_id_from(&request, &metrics);
    if let Ok(value) = axum::http::HeaderValue::from_str(&id) {
        request.headers_mut().insert(REQUEST_ID, value);
    }
    let method = request.method().as_str().to_owned();
    let path = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("<unmatched>", MatchedPath::as_str)
        .to_owned();
    let started = tokio::time::Instant::now();
    if let Some(event) = request_event(logger.service_name(), &id, &method, &path, None) {
        let _ = logger.emit(event);
    }
    let mut response = next.run(request).await;
    metrics.inner.requests.fetch_add(1, Ordering::Relaxed);
    if response.status().is_server_error() {
        metrics.inner.server_errors.fetch_add(1, Ordering::Relaxed);
    }
    let code = response
        .extensions_mut()
        .remove::<DeadlineCode>()
        .map(|code| code.0);
    let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    if let Some(event) = request_event(
        logger.service_name(),
        &id,
        &method,
        &path,
        Some((response.status(), elapsed, code)),
    ) {
        let _ = logger.emit(event);
    }
    if let Ok(value) = axum::http::HeaderValue::from_str(&id) {
        response.headers_mut().insert(REQUEST_ID, value);
    }
    response
}

fn request_event(
    service: &ServiceName,
    request_id: &str,
    method: &str,
    path: &str,
    terminal: Option<(axum::http::StatusCode, u64, Option<&'static str>)>,
) -> Option<LogEvent> {
    let (action, outcome, code, level) = match terminal {
        None => ("request.start", None, None, Level::Info),
        Some((_, _, Some(code))) => ("request.error", Some("timeout"), Some(code), Level::Error),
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
        code.map(|code| (code, "request deadline elapsed", REQUEST_TIMEOUT_RECOVERY)),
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
/// Returns [`crate::RuntimeErrorKind::RouteConflict`] when the project router already
/// defines a reserved path, so axum does not panic on the later `route`.
pub(crate) fn with_runtime_routes(
    openapi: OpenApiRouter,
    check_mcp: bool,
    drain: &CancellationToken,
) -> Result<axum::Router, RuntimeError> {
    let (router, mut api) = openapi.split_for_parts();
    let router = end_streams_on_drain(
        router.layer(axum::middleware::from_fn(invalid_input_envelopes)),
        drain.clone(),
    );
    if let Some(path) = reserved_conflict(&api, check_mcp) {
        return Err(RuntimeError::route_conflict(path));
    }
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
        .route(HEALTH, get(health))
        .route(METRICS, get(metrics));
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| reserved.merge(router)))
        .map_err(|payload| route_conflict_or_resume(HEALTH, payload))
}

fn declare_runtime_envelopes(api: &mut OpenApi) {
    use utoipa::openapi::{Ref, content::ContentBuilder, response::ResponseBuilder};
    api.merge(
        OpenApiRouter::<()>::new()
            .routes(utoipa_axum::routes!(health))
            .into_openapi(),
    );
    api.components
        .get_or_insert_default()
        .schemas
        .insert("Envelope".into(), Envelope::<HealthBody>::schema());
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
            if media_type(&response)
                .is_some_and(|value| value.eq_ignore_ascii_case("text/event-stream"))
            {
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

fn media_type(response: &Response) -> Option<&str> {
    response
        .headers()
        .get(header::CONTENT_TYPE)?
        .to_str()
        .ok()?
        .split(';')
        .next()
        .map(str::trim)
}

/// Only axum's nonempty plain-text input rejections become INPUT.INVALID.
pub(crate) async fn invalid_input_envelopes(request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    if !matches!(response.status().as_u16(), 400 | 413 | 415 | 422)
        || !media_type(&response).is_some_and(|value| value.eq_ignore_ascii_case("text/plain"))
    {
        return response;
    }
    let (parts, body) = response.into_parts();
    match to_bytes(body, crate::constants::INVALID_INPUT_BODY_LIMIT).await {
        Ok(bytes) if !bytes.is_empty() => Envelope::<()>::failure(OpError::from_code(
            ErrorKind::InvalidInput,
            sc_command::CODE_INPUT_INVALID,
            String::from_utf8_lossy(&bytes),
        ))
        .into_response(),
        Ok(bytes) => Response::from_parts(parts, Body::from(bytes)),
        Err(error) => Response::from_parts(
            parts,
            Body::from_stream(futures_util::stream::once(async {
                Err::<axum::body::Bytes, _>(error)
            })),
        ),
    }
}

/// Replaces the router fallback after all explicit project/runtime routes are present.
pub(crate) fn with_ui(router: axum::Router, dir: &std::path::Path) -> axum::Router {
    router.fallback_service(
        tower_http::services::ServeDir::new(dir)
            .fallback(tower_http::services::ServeFile::new(dir.join("index.html"))),
    )
}

pub(crate) fn validate_config(config: &crate::DaemonConfig) -> Result<(), RuntimeError> {
    if config.ui_dir.as_ref().is_some_and(|dir| dir.is_relative()) {
        return Err(RuntimeError::ui_dir_relative());
    }
    for host in &config.allowed_hosts {
        host_authority(host).ok_or_else(|| RuntimeError::host_entry_invalid(host))?;
    }
    Ok(())
}

fn host_authority(value: &str) -> Option<Authority> {
    let authority = value.parse::<Authority>().ok()?;
    let suffix = value.strip_prefix(authority.host())?;
    (suffix.is_empty() || (suffix.starts_with(':') && authority.port_u16().is_some()))
        .then_some(authority)
}

/// Parses the configured authorities once; startup already rejected invalid entries.
pub(crate) fn with_host_check(router: axum::Router, allowed: &[String]) -> axum::Router {
    if allowed.is_empty() {
        return router;
    }
    let allowed: Vec<_> = allowed
        .iter()
        .filter_map(|value| host_authority(value))
        .collect();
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
                    Envelope::<()>::failure(OpError::from_code(
                        ErrorKind::InvalidInput,
                        CODE_HOST_REJECTED,
                        "Host is not allowed",
                    ))
                    .into_response()
                }
            }
        },
    ))
}

fn route_conflict_or_resume(path: &str, payload: Box<dyn std::any::Any + Send>) -> RuntimeError {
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
/// [`ErrorKind::Unavailable`]. [`ErrorKind::http_status_code`] selects the
/// HTTP status, which is 503 for that kind. The codes are
/// `RUNTIME.REQUEST_TIMEOUT` and `RUNTIME.DRAIN_TIMEOUT`. Each envelope
/// sets `suggested_action` to the recovery for that code.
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
        Err(_elapsed) => request_timeout_response(),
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
        Err(_elapsed) if request_first => request_timeout_response(),
        Err(_elapsed) => deadline_response(
            CODE_DRAIN_TIMEOUT,
            DRAIN_TIMEOUT_BODY,
            DRAIN_TIMEOUT_RECOVERY,
        ),
    }
}

fn request_timeout_response() -> Response {
    deadline_response(
        CODE_REQUEST_TIMEOUT,
        REQUEST_TIMEOUT_BODY,
        REQUEST_TIMEOUT_RECOVERY,
    )
}

/// Failure envelope whose status comes only from [`ErrorKind::http_status_code`].
///
/// `recovery` is the wire `suggested_action`.
fn deadline_response(
    code: &'static str,
    message: &'static str,
    recovery: &'static str,
) -> Response {
    let mut response = Envelope::<()>::failure(
        OpError::from_code(ErrorKind::Unavailable, code, message).with_suggestion(recovery),
    )
    .into_response();
    response.extensions_mut().insert(DeadlineCode(code));
    response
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
            crate::mcp_input::retain(request, next, limit)
        }));
    router.nest_service(MCP, service)
}

fn reserved_conflict(spec: &OpenApi, check_mcp: bool) -> Option<&'static str> {
    reserved_paths(check_mcp).find(|path| spec_has_path(spec, path))
}

pub(crate) fn reserved_paths(check_mcp: bool) -> impl Iterator<Item = &'static str> {
    [HEALTH, OPENAPI, METRICS]
        .into_iter()
        .chain(check_mcp.then_some(MCP))
}

fn spec_has_path(spec: &OpenApi, reserved: &str) -> bool {
    spec.paths.paths.keys().any(|path| path == reserved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use axum::routing::get;
    use tokio::sync::oneshot;
    use tower::ServiceExt;

    use crate::constants::{HANG_GUARD, REQUEST_TIMEOUT};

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
            assert_eq!(error.code(), "RUNTIME.ROUTE_CONFLICT");
            assert_eq!(error.cause(), Some(HEALTH));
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
        assert_eq!(error.code(), "RUNTIME.ROUTE_CONFLICT");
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
            assert_eq!(error.code(), "RUNTIME.ROUTE_CONFLICT", "{path}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn slow_handler_returns_request_timeout() {
        let shutdown_rx = CancellationToken::new();
        let (router, mut started, release) = blocked_route();
        let router = with_request_timeout(
            router,
            REQUEST_TIMEOUT,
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
        tokio::time::advance(REQUEST_TIMEOUT + Duration::from_secs(1)).await;
        let response = tokio::time::timeout(HANG_GUARD, slow)
            .await
            .expect("request completed")
            .expect("slow response");
        let status = response.status();
        let body = json_body(response).await;
        assert_unavailable_envelope(
            &status,
            &body,
            CODE_REQUEST_TIMEOUT,
            REQUEST_TIMEOUT_BODY,
            REQUEST_TIMEOUT_RECOVERY,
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
            CODE_DRAIN_TIMEOUT,
            DRAIN_TIMEOUT_BODY,
            DRAIN_TIMEOUT_RECOVERY,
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
            REQUEST_TIMEOUT,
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
            CODE_REQUEST_TIMEOUT,
            REQUEST_TIMEOUT_BODY,
            REQUEST_TIMEOUT_RECOVERY,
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
        assert_eq!(status.as_u16(), ErrorKind::Unavailable.http_status_code());
        assert_eq!(body["ok"], false);
        assert_eq!(body["error"]["kind"], "unavailable");
        assert_eq!(body["error"]["code"], code);
        assert_eq!(body["error"]["message"], message);
        assert_eq!(body["error"]["suggested_action"], recovery);
    }

    #[test]
    fn with_runtime_routes_rejects_reserved_health() {
        let openapi = OpenApiRouter::new().route(HEALTH, get(|| async { "nope" }));
        let err = with_runtime_routes(openapi, false, &tokio_util::sync::CancellationToken::new())
            .expect_err("overlap");
        assert_eq!(err.code(), "RUNTIME.ROUTE_CONFLICT");
    }

    #[tokio::test]
    async fn health_reuses_request_id_and_metrics_count() {
        let request_metrics = RequestMetrics::new();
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
    use std::convert::Infallible;
    use tower::ServiceExt;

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
