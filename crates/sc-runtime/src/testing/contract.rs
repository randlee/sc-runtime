//! Generic REST contract checks over [`RouterHarness`]. `contract_suite!` calls these.

use std::collections::BTreeSet;

use sc_command::{CODE_INPUT_INVALID, ENVELOPE_VERSION, ErrorKind};
use serde_json::Value;

use super::harness::{HarnessResponse, RouterHarness};

const REQUEST_ID_HEADER: &str = "x-request-id";
/// Routes the runtime itself mounts; their documentation is not the app's.
const RUNTIME_PATHS: [&str; 3] = ["/health", "/metrics", "/openapi.json"];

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
    /// Operation name, for example `widget.create`.
    pub op: &'static str,
    body: Box<dyn Fn(&Value) -> Value + Send + Sync>,
    /// Expected outcome.
    pub expect: Expect,
}

impl Case {
    /// Builds a case.
    pub fn new(
        op: &'static str,
        body: impl Fn(&Value) -> Value + Send + Sync + 'static,
        expect: Expect,
    ) -> Self {
        Self {
            op,
            body: Box::new(body),
            expect,
        }
    }

    fn path(&self) -> String {
        sc_command::op_path(self.op)
            .unwrap_or_else(|| panic!("{} is not a valid operation name", self.op))
    }
}

/// Runs the cases in order on one harness, so a later case can use an earlier result.
///
/// Each response gets the envelope checks of [`check_case`] and is validated
/// against the response schema the app's own OpenAPI document declares for that
/// operation (failures too: they share the operation's envelope schema).
///
/// # Panics
/// On the first violated contract assertion.
pub async fn run_cases(harness: &RouterHarness, cases: &[Case]) {
    let document = harness.openapi().await;
    let mut previous = Value::Null;
    for case in cases {
        let path = case.path();
        let body = (case.body)(&previous);
        let response = harness.post_json(&path, &body).await;
        if let Some(data) = check_case(&response, &path, case.expect) {
            previous = data;
        }
        check_schema(&document, &path, &response.json());
    }
}

fn check_schema(document: &Value, path: &str, value: &Value) {
    let reference = &document["paths"][path]["post"]["responses"]["200"]["content"]["application/json"]
        ["schema"]["$ref"];
    assert!(reference.is_string(), "{path} declares no response schema");
    let schema = serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$ref": reference,
        "components": document["components"],
    });
    let validator = jsonschema::validator_for(&schema)
        .unwrap_or_else(|error| panic!("{path}: response schema does not compile: {error}"));
    validator
        .validate(value)
        .unwrap_or_else(|error| panic!("{path}: {value} violates its declared schema: {error}"));
}

/// Every operation the app registered has a case, and every case names a
/// registered operation. A route added without a case fails here.
///
/// # Panics
/// When the two sets differ; the message lists the difference.
pub async fn check_op_coverage(harness: &RouterHarness, cases: &[Case]) {
    let registered: BTreeSet<String> = harness.operations().await.into_iter().collect();
    let covered: BTreeSet<String> = cases.iter().map(|case| case.op.to_owned()).collect();
    let uncovered: Vec<_> = registered.difference(&covered).collect();
    let unregistered: Vec<_> = covered.difference(&registered).collect();
    assert!(
        uncovered.is_empty() && unregistered.is_empty(),
        "operations without a case: {uncovered:?}; cases for unregistered operations: {unregistered:?}"
    );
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
    let content_type = response.header("content-type").unwrap_or_default();
    assert!(
        content_type.starts_with("application/json"),
        "content-type {content_type:?}; {context}"
    );
    assert!(
        response
            .header(REQUEST_ID_HEADER)
            .is_some_and(|value| !value.is_empty()),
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
            assert_eq!(response.status, 200, "{context}");
            assert!(envelope.is_ok(), "expected success; {context}");
            assert_eq!(raw["ok"], true, "{context}");
            assert!(raw["error"].is_null(), "{context}");
            envelope.data().cloned()
        }
        Expect::Err { code, kind } => {
            assert_eq!(response.status, kind.http_status_code(), "{context}");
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
    let document = harness.openapi().await;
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

/// For every registered operation: a body that is not JSON and a JSON array
/// are client errors (the array only where the request declares required fields), and a JSON `false` is a failure envelope with
/// `INPUT.INVALID` that the operation's declared schema accepts.
///
/// # Panics
/// On a violated assertion.
pub async fn check_malformed_bodies(harness: &RouterHarness) {
    let document = harness.openapi().await;
    for op in harness.operations().await {
        let path = sc_command::op_path(&op).unwrap_or_else(|| panic!("{op} is not an op name"));
        let not_json = harness
            .post_raw(&path, "application/json", b"not-json".to_vec())
            .await;
        assert!(
            (400..500).contains(&not_json.status),
            "{path} not-json: status {}",
            not_json.status
        );
        // An empty array deserializes into a request struct with no fields, so
        // only operations whose request declares required fields must refuse it.
        if requires_fields(&document, &path) {
            let wrong_shape = harness
                .post_raw(&path, "application/json", b"[]".to_vec())
                .await;
            assert!(
                (400..500).contains(&wrong_shape.status),
                "{path} wrong shape: status {}",
                wrong_shape.status
            );
        }
        let rejected = harness.post_json(&path, &Value::Bool(false)).await;
        check_case(
            &rejected,
            &path,
            Expect::Err {
                code: CODE_INPUT_INVALID,
                kind: ErrorKind::InvalidInput,
            },
        );
        check_schema(&document, &path, &rejected.json());
    }
}

fn requires_fields(document: &Value, path: &str) -> bool {
    let reference = document["paths"][path]["post"]["requestBody"]["content"]["application/json"]
        ["schema"]["$ref"]
        .as_str()
        .and_then(|reference| reference.rsplit('/').next());
    reference.is_none_or(|name| {
        document["components"]["schemas"][name]["required"]
            .as_array()
            .is_some_and(|required| !required.is_empty())
    })
}

/// An unrouted path answers 404.
///
/// # Panics
/// On a violated assertion.
pub async fn check_unknown_path(harness: &RouterHarness) {
    let response = harness.get("/no/such/route").await;
    assert_eq!(response.status, 404);
}

/// Every operation (the runtime's own routes excepted) and every app schema in
/// the served OpenAPI document has a non-empty description. Schemas the runtime or `sc-command` supply
/// (`Envelope*`, `ErrorKind`, `OpError`, `ReadyBody`, `HealthBody`, `TupleUnit`) are skipped.
///
/// # Panics
/// On the first missing description.
pub async fn check_descriptions(harness: &RouterHarness) {
    fn described(subject: &str, value: &Value) {
        assert!(
            value["description"]
                .as_str()
                .is_some_and(|text| !text.trim().is_empty()),
            "missing description for {subject}"
        );
    }
    fn described_schema(name: &str, schema: &Value) {
        let schema = schema["oneOf"]
            .as_array()
            .and_then(|options| options.iter().find(|option| option["type"] != "null"))
            .unwrap_or(schema);
        described(name, schema);
        if let Some(properties) = schema["properties"].as_object() {
            for (field, property) in properties {
                described_schema(&format!("{name}.{field}"), property);
            }
        }
    }
    let document = harness.openapi().await;
    for (path, item) in document["paths"].as_object().expect("paths") {
        for method in ["get", "post"] {
            if let Some(operation) = item
                .get(method)
                .filter(|_| !RUNTIME_PATHS.contains(&path.as_str()))
            {
                described(path, operation);
            }
        }
    }
    for (name, schema) in document["components"]["schemas"]
        .as_object()
        .expect("schemas")
    {
        if name.starts_with("Envelope")
            || matches!(
                name.as_str(),
                "ErrorKind" | "OpError" | "ReadyBody" | "HealthBody" | "TupleUnit"
            )
        {
            continue;
        }
        let schema = if name == "Vec" {
            &schema["items"]
        } else {
            schema
        };
        described_schema(name, schema);
    }
}
