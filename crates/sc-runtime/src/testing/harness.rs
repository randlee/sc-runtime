//! In-process router harness: the production router, driven without a socket.

use std::any::Any;
use std::fmt::Debug;
use std::future::Future;

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, header};
use sc_command::Envelope;
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;
use utoipa_axum::router::OpenApiRouter;

use crate::builder::{DaemonBuilder, assemble, with_production_layers};
use crate::error::RuntimeError;
use crate::{Ready, constants};

/// Largest response body the harness reads. Test responses are small.
const BODY_LIMIT: usize = 16 * 1024 * 1024;
/// Path prefix of an operation route.
const OPS_PREFIX: &str = "/ops/";

/// The production router for one builder, called with `tower::ServiceExt::oneshot`.
///
/// [`start`](Self::start) runs the builder's stores closure, routes closure and
/// optional MCP mount through the function [`DaemonBuilder::run`] uses
/// (`assemble`) and the same request layers. It does not take the instance
/// lock, bind a socket, install signal handlers or spawn a process, so it
/// cannot disturb a running daemon and leaves no `daemon.lock`. The Host check
/// is not applied because no `allowed_hosts` entry exists without a listener.
pub struct RouterHarness {
    router: axum::Router,
    _drain: CancellationToken,
    // Dropped after the router: keeps the stores and any guard alive.
    guards: Vec<Box<dyn Any + Send>>,
}

impl RouterHarness {
    /// Assembles the production router from a ready builder.
    ///
    /// # Errors
    /// Returns the stores error, or the route-conflict error `run` would return.
    pub async fn start<S, FStores, Fut, FRoutes>(
        builder: DaemonBuilder<Ready, S, FStores, FRoutes>,
    ) -> Result<Self, RuntimeError>
    where
        S: Clone + Send + Sync + 'static,
        FStores: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<S, RuntimeError>> + Send + 'static,
        FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
    {
        let DaemonBuilder {
            stores,
            routes,
            mount,
            config,
            logger,
            ..
        } = builder;
        let drain = CancellationToken::new();
        let mut retained = None;
        let router = assemble(
            stores,
            routes,
            mount,
            config.ui_dir.as_deref(),
            &drain,
            &mut retained,
        )
        .await?;
        let router = with_production_layers(
            router,
            constants::HANDLER_TIMEOUT,
            drain.clone(),
            constants::DRAIN_TIMEOUT,
            Vec::new(),
            logger,
        );
        Ok(Self {
            router,
            _drain: drain,
            guards: vec![Box::new(retained)],
        })
    }

    /// Keeps `guard` (for example a temporary directory) alive as long as the harness.
    #[must_use]
    pub fn keep<G: Send + 'static>(mut self, guard: G) -> Self {
        self.guards.push(Box::new(guard));
        self
    }

    // Sends one request through the router; panics when it does not answer within the hang guard.
    async fn send(&self, request: Request<Body>) -> HarnessResponse {
        let label = format!("{} {}", request.method(), request.uri());
        let response = hexide_testing::await_guarded(self.router.clone().oneshot(request), &label)
            .await
            .unwrap_or_else(|never| match never {});
        let (parts, body) = response.into_parts();
        let body = to_bytes(body, BODY_LIMIT)
            .await
            .unwrap_or_else(|error| panic!("read body of {label}: {error}"));
        HarnessResponse {
            status: parts.status.as_u16(),
            headers: parts.headers,
            body: body.to_vec(),
        }
    }

    /// `GET path`.
    pub async fn get(&self, path: &str) -> HarnessResponse {
        let request = Request::builder()
            .method(Method::GET)
            .uri(path)
            .body(Body::empty())
            .expect("request");
        self.send(request).await
    }

    /// `POST path` with `body` as JSON.
    pub async fn post_json(&self, path: &str, body: &Value) -> HarnessResponse {
        self.post_raw(path, "application/json", body.to_string().into_bytes())
            .await
    }

    /// `POST path` with caller-chosen content type and bytes.
    pub async fn post_raw(&self, path: &str, content_type: &str, body: Vec<u8>) -> HarnessResponse {
        let request = Request::builder()
            .method(Method::POST)
            .uri(path)
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(body))
            .expect("request");
        self.send(request).await
    }

    /// The `/openapi.json` document the daemon serves.
    ///
    /// # Panics
    /// When the document is not served or is not JSON.
    pub async fn openapi(&self) -> Value {
        let response = self.get("/openapi.json").await;
        assert_eq!(response.status, 200, "GET /openapi.json");
        response.json()
    }

    /// Names of the operations the app registered over HTTP, sorted.
    ///
    /// Derived from the served OpenAPI document (every `POST /ops/<name>`
    /// operation id), so it is the app's own registration, not a copy.
    ///
    /// # Panics
    /// When the document is not served or has no `paths`.
    pub async fn operations(&self) -> Vec<String> {
        let document = self.openapi().await;
        let mut names: Vec<String> = document["paths"]
            .as_object()
            .expect("paths object")
            .iter()
            .filter(|(path, item)| path.starts_with(OPS_PREFIX) && item.get("post").is_some())
            .map(|(path, _)| path[OPS_PREFIX.len()..].to_owned())
            .collect();
        names.sort_unstable();
        names
    }
}

impl Debug for RouterHarness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RouterHarness").finish_non_exhaustive()
    }
}

/// A response read to completion.
#[derive(Debug, Clone)]
pub struct HarnessResponse {
    /// HTTP status code.
    pub status: u16,
    headers: HeaderMap,
    /// Response body bytes.
    pub body: Vec<u8>,
}

impl HarnessResponse {
    /// The first value of response header `name`, when present and text.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// Body as JSON.
    ///
    /// # Panics
    /// When the body is not JSON; the message carries the status and body text.
    #[must_use]
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|error| {
            panic!(
                "status {} body is not JSON ({error}): {}",
                self.status,
                String::from_utf8_lossy(&self.body)
            )
        })
    }

    /// Body as the strict four-key [`Envelope`].
    ///
    /// # Errors
    /// Returns the decode error when the body is not exactly an envelope.
    pub fn envelope(&self) -> Result<Envelope<Value>, serde_json::Error> {
        serde_json::from_slice(&self.body)
    }
}

/// Runs `future` to completion on a fresh current-thread runtime. For `contract_suite!`.
///
/// # Panics
/// When the runtime cannot be built.
#[doc(hidden)]
pub fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(future)
}
