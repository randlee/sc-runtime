//! In-process router harness: the production router, driven without a socket.

use std::any::Any;
use std::fmt::Debug;
use std::future::Future;

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use sc_command::Envelope;
use serde_json::Value;
use tower::ServiceExt;

use crate::builder::{DaemonBuilder, Ready};
use crate::error::RuntimeError;
use utoipa_axum::router::OpenApiRouter;

/// Largest response body the harness reads. Test responses are small.
const BODY_LIMIT: usize = 16 * 1024 * 1024;

/// The production router for one builder, called with `tower::ServiceExt::oneshot`.
///
/// [`start`](Self::start) runs the builder's stores closure, routes closure and
/// optional MCP mount through the same assembly and layers that
/// [`DaemonBuilder::run`] uses. It does not take the instance lock, bind a
/// socket, install signal handlers or spawn a process, so it cannot disturb a
/// running daemon and leaves no `daemon.lock`.
pub struct RouterHarness {
    router: axum::Router,
    // The router's drain receiver sees a closed channel if this is dropped.
    _drain: tokio::sync::watch::Sender<bool>,
    // Dropped after the router: keeps temporary directories alive for the stores.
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
        let (router, drain) = builder.assemble_in_process().await?;
        Ok(Self {
            router,
            _drain: drain,
            guards: Vec::new(),
        })
    }

    /// Keeps `guard` (for example a [`tempfile::TempDir`]) alive as long as the harness.
    #[must_use]
    pub fn keep<G: Send + 'static>(mut self, guard: G) -> Self {
        self.guards.push(Box::new(guard));
        self
    }

    /// Sends one request through the router.
    ///
    /// # Panics
    /// When the router does not answer within the hang guard, or its body cannot be read.
    pub async fn send(&self, request: Request<Body>) -> HarnessResponse {
        let label = format!("{} {}", request.method(), request.uri());
        let response = hexide_testing::await_guarded(self.router.clone().oneshot(request), &label)
            .await
            .unwrap_or_else(|never| match never {});
        let (parts, body) = response.into_parts();
        let body = to_bytes(body, BODY_LIMIT)
            .await
            .unwrap_or_else(|error| panic!("read body of {label}: {error}"));
        HarnessResponse {
            status: parts.status,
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

    /// `POST path` with caller-chosen content type and bytes (for malformed-body checks).
    pub async fn post_raw(&self, path: &str, content_type: &str, body: Vec<u8>) -> HarnessResponse {
        let request = Request::builder()
            .method(Method::POST)
            .uri(path)
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(body))
            .expect("request");
        self.send(request).await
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
    /// HTTP status.
    pub status: StatusCode,
    /// Response headers.
    pub headers: HeaderMap,
    /// Response body bytes.
    pub body: Vec<u8>,
}

impl HarnessResponse {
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

/// Runs `future` to completion on a fresh current-thread runtime.
///
/// The macros use this so a consumer needs no `#[tokio::test]` macro feature.
///
/// # Panics
/// When the runtime cannot be built.
pub fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(future)
}

/// A fresh temporary directory for a store.
///
/// # Panics
/// When the directory cannot be created.
#[must_use]
pub fn temp_dir() -> tempfile::TempDir {
    tempfile::tempdir().expect("temporary directory")
}
