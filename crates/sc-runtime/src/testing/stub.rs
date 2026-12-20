//! A scripted daemon stand-in on a temporary UDS endpoint.
//!
//! The stub is a plain axum server over `sc_transport::bind`. It shares no
//! code with the daemon: no lock, no builder, no reserved routes, no layers.
//! It exists so a client (a CLI, an SDK) can be tested against exact bytes
//! without a real daemon, and so NFR-RUN-0010 stays intact: the daemon has no
//! test variant and the singleton is never weakened.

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
struct Reply {
    status: StatusCode,
    content_type: &'static str,
    body: Vec<u8>,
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
    /// The envelope is serialized and decoded again as `Envelope<Value>`; a body
    /// that is not a valid envelope fails here, before the stub starts.
    ///
    /// # Panics
    /// When the envelope does not survive its own wire round trip.
    #[must_use]
    pub fn envelope<T: Serialize>(
        mut self,
        method: Method,
        path: &str,
        envelope: &Envelope<T>,
    ) -> Self {
        let body = serde_json::to_vec(envelope).expect("serialize envelope");
        let _: Envelope<Value> =
            serde_json::from_slice(&body).expect("scripted body is an Envelope");
        let status = match envelope {
            Envelope::Success { .. } => StatusCode::OK,
            Envelope::Failure { error, .. } => {
                StatusCode::from_u16(error.kind.http_status_code()).expect("status")
            }
        };
        self.routes.push((
            method,
            path.to_owned(),
            Reply {
                status,
                content_type: "application/json",
                body,
            },
        ));
        self
    }

    /// Scripts raw bytes. These are not checked against any envelope type; use
    /// them to drive a client's decode-failure paths.
    #[must_use]
    pub fn raw(mut self, method: Method, path: &str, status: StatusCode, body: &[u8]) -> Self {
        self.routes.push((
            method,
            path.to_owned(),
            Reply {
                status,
                content_type: "application/json",
                body: body.to_vec(),
            },
        ));
        self
    }
}

/// One request the stub received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedRequest {
    /// HTTP method.
    pub method: Method,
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
    _dir: tempfile::TempDir,
}

impl DaemonStub {
    /// Binds a temporary UDS endpoint and serves `script` until dropped.
    ///
    /// # Errors
    /// Returns the transport bind error.
    ///
    /// # Panics
    /// When the temporary directory cannot be created.
    pub async fn start(script: StubScript) -> Result<Self, TransportError> {
        let dir = tempfile::tempdir().expect("temporary directory");
        let endpoint = Endpoint::Uds(dir.path().join("stub.sock"));
        let listener = sc_transport::bind(&endpoint).await?;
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
            method: parts.method,
            path: parts.uri.path().to_owned(),
            body,
            matched: reply.is_some(),
        });
    let reply = reply.unwrap_or(Reply {
        status: StatusCode::NOT_IMPLEMENTED,
        content_type: "text/plain",
        body: b"unscripted request".to_vec(),
    });
    Response::builder()
        .status(reply.status)
        .header(header::CONTENT_TYPE, reply.content_type)
        .body(Body::from(reply.body))
        .expect("response")
}
