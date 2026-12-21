//! A scripted daemon stand-in on a temporary UDS or loopback TCP endpoint.
//!
//! The stub is a plain axum server over `sc_transport::bind`. It shares no
//! code with the daemon: no lock, no builder, no reserved routes, no layers.
//! It lets a client (a CLI, an SDK) be tested against exact bytes without a
//! real daemon, so NFR-RUN-0010 stays intact: the daemon has no test variant
//! and the singleton is never weakened.

use std::sync::{Arc, Mutex, PoisonError};

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use axum::response::Response;
use sc_command::Envelope;
use sc_transport::{Endpoint, TransportError};
use serde::Serialize;
use serde_json::Value;

const BODY_LIMIT: usize = 1024 * 1024;

#[derive(Clone)]
enum Reply {
    Bytes {
        status: StatusCode,
        content_type: &'static str,
        body: Vec<u8>,
    },
    /// Read the request, record it, never answer.
    Never,
}

/// Scripted replies keyed by method and path.
#[derive(Default)]
pub struct StubScript {
    routes: Vec<(Method, String, Reply)>,
}

impl StubScript {
    /// An empty script. Unscripted requests get 501 and are recorded as unmatched.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Scripts an [`Envelope`] reply. The status is derived from the envelope
    /// (200, or the error kind's status), so it cannot disagree with the body.
    ///
    /// # Panics
    /// When the envelope does not survive its own wire round trip.
    #[must_use]
    pub fn envelope<T: Serialize>(self, method: &str, path: &str, envelope: &Envelope<T>) -> Self {
        let body = serde_json::to_vec(envelope).expect("serialize envelope");
        let _: Envelope<Value> =
            serde_json::from_slice(&body).expect("scripted body is an Envelope");
        let status = match envelope {
            Envelope::Success { .. } => 200,
            Envelope::Failure { error, .. } => error.kind.http_status_code(),
        };
        self.push(method, path, status, body)
    }

    /// Scripts raw bytes. These are not checked against any envelope type; use
    /// them to drive a client's decode-failure paths.
    #[must_use]
    pub fn raw(self, method: &str, path: &str, status: u16, body: &[u8]) -> Self {
        self.push(method, path, status, body.to_vec())
    }

    /// Scripts a request that is read and recorded but never answered.
    ///
    /// The handler awaits a future that never completes, so no clock decides
    /// the outcome: the client's own deadline is the only way its call ends.
    /// Drive that deadline with tokio's paused clock (`start_paused = true`).
    #[must_use]
    pub fn never(mut self, method: &str, path: &str) -> Self {
        self.routes
            .push((parse_method(method), path.to_owned(), Reply::Never));
        self
    }

    fn push(mut self, method: &str, path: &str, status: u16, body: Vec<u8>) -> Self {
        let reply = Reply::Bytes {
            status: StatusCode::from_u16(status)
                .unwrap_or_else(|_| panic!("{status} is not an HTTP status")),
            content_type: "application/json",
            body,
        };
        self.routes
            .push((parse_method(method), path.to_owned(), reply));
        self
    }
}

/// One request the stub received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedRequest {
    /// HTTP method, upper case.
    pub method: String,
    /// Request path.
    pub path: String,
    /// Request body bytes.
    pub body: Vec<u8>,
    /// Whether the script had a reply for it.
    pub matched: bool,
}

/// A running stub. Drop stops it and removes its socket directory.
pub struct DaemonStub {
    endpoint: Endpoint,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    server: tokio::task::JoinHandle<()>,
    _dir: Option<tempfile::TempDir>,
}

impl DaemonStub {
    /// Binds a temporary UDS endpoint and serves `script` until dropped.
    ///
    /// # Errors
    /// Returns the transport bind error.
    ///
    /// # Panics
    /// When the temporary directory cannot be created.
    #[cfg(unix)]
    pub async fn start(script: StubScript) -> Result<Self, TransportError> {
        let dir = tempfile::tempdir().expect("temporary directory");
        let endpoint = Endpoint::Uds(dir.path().join("stub.sock"));
        Self::serve(script, endpoint, Some(dir)).await
    }

    /// Binds `127.0.0.1` on an ephemeral port and serves `script` until dropped.
    /// Works on every host, including Windows.
    ///
    /// # Errors
    /// Returns the transport bind error.
    pub async fn start_tcp(script: StubScript) -> Result<Self, TransportError> {
        let endpoint = Endpoint::Tcp((std::net::Ipv4Addr::LOCALHOST, 0).into());
        Self::serve(script, endpoint, None).await
    }

    async fn serve(
        script: StubScript,
        endpoint: Endpoint,
        dir: Option<tempfile::TempDir>,
    ) -> Result<Self, TransportError> {
        let listener = sc_transport::bind(&endpoint).await?;
        let endpoint = listener.local_endpoint().unwrap_or(endpoint);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let state = Arc::new((script.routes, Arc::clone(&requests)));
        let router = axum::Router::new().fallback(move |request: Request<Body>| {
            let state = Arc::clone(&state);
            async move { answer(&state.0, &state.1, request).await }
        });
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, router.into_make_service()).await;
        });
        Ok(Self {
            endpoint,
            requests,
            server,
            _dir: dir,
        })
    }

    /// The bound endpoint.
    #[must_use]
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Endpoint text in the `--endpoint` form.
    #[must_use]
    pub fn endpoint_str(&self) -> String {
        self.endpoint.to_string()
    }

    /// Requests received so far, oldest first.
    ///
    /// A client call that has returned has been recorded: the stub records
    /// before it replies.
    #[must_use]
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for DaemonStub {
    fn drop(&mut self) {
        self.server.abort();
    }
}

async fn answer(
    routes: &[(Method, String, Reply)],
    requests: &Mutex<Vec<RecordedRequest>>,
    request: Request<Body>,
) -> Response {
    let (parts, body) = request.into_parts();
    let body = to_bytes(body, BODY_LIMIT)
        .await
        .map(|bytes| bytes.to_vec())
        .unwrap_or_default();
    let reply = routes
        .iter()
        .find(|(method, path, _)| *method == parts.method && path == parts.uri.path())
        .map(|(_, _, reply)| reply.clone());
    requests
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(RecordedRequest {
            method: parts.method.to_string(),
            path: parts.uri.path().to_owned(),
            body,
            matched: reply.is_some(),
        });
    let (status, content_type, body) = match reply {
        Some(Reply::Bytes {
            status,
            content_type,
            body,
        }) => (status, content_type, body),
        Some(Reply::Never) => std::future::pending().await,
        None => (
            StatusCode::NOT_IMPLEMENTED,
            "text/plain",
            b"unscripted request".to_vec(),
        ),
    };
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .expect("response")
}

fn parse_method(method: &str) -> Method {
    method
        .parse()
        .unwrap_or_else(|_| panic!("{method:?} is not an HTTP method"))
}
