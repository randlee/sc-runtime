//! Generic REST contract checks over [`RouterHarness`]. The macros call these.

use sc_command::{ENVELOPE_VERSION, ErrorKind};
use serde_json::Value;

use super::harness::{HarnessResponse, RouterHarness};

const REQUEST_ID_HEADER: &str = "x-request-id";

/// What one case expects back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// HTTP 200 and a success envelope.
    Ok,
    /// The status of `kind` and a failure envelope with this `code` and `kind`.
    Err {
        /// Stable error code.
        code: &'static str,
        /// Error class; selects the HTTP status.
        kind: ErrorKind,
    },
}

/// One operation call. `body` receives the `data` of the last successful case.
pub struct Case {
    /// Operation path, for example `/ops/widget.create`.
    pub path: &'static str,
    body: Box<dyn Fn(&Value) -> Value + Send + Sync>,
    /// Expected outcome.
    pub expect: Expect,
}

impl Case {
    /// Builds a case.
    pub fn new(
        path: &'static str,
        body: impl Fn(&Value) -> Value + Send + Sync + 'static,
        expect: Expect,
    ) -> Self {
        Self {
            path,
            body: Box::new(body),
            expect,
        }
    }
}

/// Runs the cases in order on one harness, so a later case can use an earlier result.
///
/// # Panics
/// On the first violated contract assertion.
pub async fn run_cases(harness: &RouterHarness, cases: &[Case]) {
    let mut previous = Value::Null;
    for case in cases {
        let body = (case.body)(&previous);
        let response = harness.post_json(case.path, &body).await;
        if let Some(data) = check_case(&response, case.path, case.expect) {
            previous = data;
        }
    }
}

/// Checks one response against the envelope contract; returns `data` on success.
///
/// Asserts: JSON content type; a request id header; exactly the four envelope
/// keys with a matching `ok`; version [`ENVELOPE_VERSION`]; on success status
/// 200 and `error: null`; on failure the kind's HTTP status, `data: null`, the
/// expected code and kind, a non-empty message, and the five error keys.
///
/// # Panics
/// On the first violated assertion.
pub fn check_case(response: &HarnessResponse, path: &str, expect: Expect) -> Option<Value> {
    let context = format!(
        "{path}: status {} body {}",
        response.status,
        String::from_utf8_lossy(&response.body)
    );
    let content_type = response
        .headers
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    assert!(
        content_type.starts_with("application/json"),
        "content-type {content_type:?}; {context}"
    );
    let request_id = response.headers.get(REQUEST_ID_HEADER);
    assert!(
        request_id.is_some_and(|value| !value.is_empty()),
        "missing {REQUEST_ID_HEADER}; {context}"
    );

    let raw = response.json();
    let object = raw
        .as_object()
        .unwrap_or_else(|| panic!("envelope is not an object; {context}"));
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["data", "error", "ok", "version"], "{context}");
    let envelope = response
        .envelope()
        .unwrap_or_else(|error| panic!("not an Envelope ({error}); {context}"));
    assert_eq!(envelope.version(), ENVELOPE_VERSION, "{context}");

    match expect {
        Expect::Ok => {
            assert_eq!(response.status.as_u16(), 200, "{context}");
            assert!(envelope.is_ok(), "expected success; {context}");
            assert_eq!(raw["ok"], true, "{context}");
            assert!(raw["error"].is_null(), "{context}");
            envelope.data().cloned()
        }
        Expect::Err { code, kind } => {
            assert_eq!(
                response.status.as_u16(),
                kind.http_status_code(),
                "{context}"
            );
            let error = envelope
                .error()
                .unwrap_or_else(|| panic!("expected failure; {context}"));
            assert_eq!(raw["ok"], false, "{context}");
            assert!(raw["data"].is_null(), "{context}");
            assert_eq!(raw["error"]["code"], code, "{context}");
            assert_eq!(error.kind, kind, "{context}");
            assert_eq!(raw["error"]["kind"], kind.to_string(), "{context}");
            assert!(
                raw["error"]["message"]
                    .as_str()
                    .is_some_and(|text| !text.is_empty()),
                "{context}"
            );
            let mut error_keys: Vec<&str> = raw["error"]
                .as_object()
                .unwrap_or_else(|| panic!("error is not an object; {context}"))
                .keys()
                .map(String::as_str)
                .collect();
            error_keys.sort_unstable();
            assert_eq!(
                error_keys,
                ["code", "details", "kind", "message", "suggested_action"],
                "{context}"
            );
            None
        }
    }
}

/// `GET /health` is liveness: 200 and a success envelope with `status: "ok"`.
///
/// # Panics
/// On a violated assertion.
pub async fn check_health(harness: &RouterHarness) {
    let response = harness.get("/health").await;
    let data = check_case(&response, "/health", Expect::Ok).expect("data");
    assert_eq!(data["status"], "ok");
}

/// `GET /openapi.json` lists every path in `present` and none in `absent`.
///
/// # Panics
/// On a violated assertion.
pub async fn check_openapi(harness: &RouterHarness, present: &[&str], absent: &[&str]) {
    let response = harness.get("/openapi.json").await;
    assert_eq!(response.status.as_u16(), 200);
    let document = response.json();
    let paths: Vec<&str> = document["paths"]
        .as_object()
        .expect("paths object")
        .keys()
        .map(String::as_str)
        .collect();
    for path in present {
        assert!(paths.contains(path), "{path} missing from {paths:?}");
    }
    for path in absent {
        assert!(!paths.contains(path), "{path} still registered: {paths:?}");
    }
}

/// A body that is not JSON, and one that is JSON without the op's fields, are
/// client errors (4xx) on every op path, never a server error.
///
/// # Panics
/// On a violated assertion.
pub async fn check_malformed_bodies(harness: &RouterHarness, paths: &[&str]) {
    for path in paths {
        let not_json = harness
            .post_raw(path, "application/json", b"not-json".to_vec())
            .await;
        assert!(
            not_json.status.is_client_error(),
            "{path} not-json: status {}",
            not_json.status
        );
        let wrong_shape = harness
            .post_raw(path, "application/json", b"[]".to_vec())
            .await;
        assert!(
            wrong_shape.status.is_client_error(),
            "{path} wrong shape: status {}",
            wrong_shape.status
        );
    }
}

/// An unrouted path answers 404.
///
/// # Panics
/// On a violated assertion.
pub async fn check_unknown_path(harness: &RouterHarness) {
    let response = harness.get("/no/such/route").await;
    assert_eq!(response.status.as_u16(), 404);
}
