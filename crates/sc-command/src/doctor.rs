//! Consumer and subsystem diagnostics registered through one shared interface.

use std::{
    collections::BTreeSet,
    fmt,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::future::join_all;
use serde::{Deserialize, Serialize};

const DOCTOR_CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const DOCTOR_TIMEOUT_HINT: &str = "The check did not finish within the timeout.";

/// Severity of a diagnostic finding.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum DoctorLevel {
    /// The checked condition is healthy.
    Ok,
    /// The checked condition needs attention.
    Warn,
    /// The checked condition has failed.
    Error,
}

/// One diagnostic result, including guidance for the caller.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct Finding {
    /// Severity of the condition.
    pub level: DoctorLevel,
    /// Description of the observed condition.
    pub message: String,
    /// Guidance for addressing the condition.
    pub hint: String,
}

/// A named asynchronous diagnostic supplied by a subsystem or consumer.
pub trait Doctor: Send + Sync {
    /// Name used by configured and caller-supplied skip lists.
    fn name(&self) -> &str;

    /// Inspect the condition and return its findings.
    fn check(&self) -> Pin<Box<dyn Future<Output = Vec<Finding>> + Send + '_>>;
}

/// Caller-supplied doctor options; configured skips remain effective.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct DoctorRequest {
    /// Additional check names to omit from this invocation.
    #[serde(default)]
    pub skip: Vec<String>,
}

/// Shared registry used by both subsystem and consumer checks.
#[derive(Clone, Default)]
pub struct Doctors {
    checks: Arc<Mutex<Vec<Arc<dyn Doctor>>>>,
    configured_skip: Arc<BTreeSet<String>>,
}

impl fmt::Debug for Doctors {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Doctors")
            .field("check_count", &self.snapshot().len())
            .field("configured_skip", &self.configured_skip)
            .finish()
    }
}

impl Doctors {
    /// Construct a shared registry with skips supplied by daemon composition.
    pub fn new(configured_skip: Vec<String>) -> Self {
        Self {
            configured_skip: Arc::new(configured_skip.into_iter().collect()),
            ..Self::default()
        }
    }

    /// Register a subsystem or consumer check through the same public call.
    ///
    /// Cloned registries share registrations. Each registered check runs once
    /// unless its name is skipped; registering a name twice retains both checks.
    pub fn register(&self, check: impl Doctor + 'static) -> &Self {
        let check: Arc<dyn Doctor> = Arc::new(check);
        match self.checks.lock() {
            Ok(mut checks) => checks.push(check),
            Err(poisoned) => poisoned.into_inner().push(check),
        }
        self
    }

    /// Run checks omitted by neither the configured nor the caller skip list.
    ///
    /// Checks run in registration order. The registration lock is released
    /// before any consumer code runs or any check future is awaited.
    pub async fn run(&self, request: DoctorRequest) -> Vec<Finding> {
        let skip: BTreeSet<_> = self
            .configured_skip
            .iter()
            .chain(request.skip.iter())
            .map(String::as_str)
            .collect();
        let checks = self
            .snapshot()
            .into_iter()
            .filter(|check| !skip.contains(check.name()))
            .map(|check| async move {
                let name = check.name().to_owned();
                match tokio::time::timeout(DOCTOR_CHECK_TIMEOUT, check.check()).await {
                    Ok(findings) => findings,
                    Err(_) => vec![Finding {
                        level: DoctorLevel::Error,
                        message: format!("{name} timed out"),
                        hint: DOCTOR_TIMEOUT_HINT.to_owned(),
                    }],
                }
            });
        join_all(checks).await.into_iter().flatten().collect()
    }

    fn snapshot(&self) -> Vec<Arc<dyn Doctor>> {
        match self.checks.lock() {
            Ok(checks) => checks.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Register `system.doctor` on HTTP and MCP using the shared operation path.
    ///
    /// # Errors
    /// Returns an input error if the operation literal no longer satisfies
    /// the operation-name grammar. Operation conflicts are reported by `Ops::build`.
    #[cfg(feature = "server")]
    pub fn add_to<S: Send + Sync + 'static>(
        &self,
        ops: &mut crate::Ops<S>,
    ) -> Result<(), sc_error::Error> {
        let name = crate::OpName::new("system.doctor")
            .ok_or_else(|| crate::codes::input_invalid("invalid doctor operation name"))?;
        let doctors = self.clone();
        ops.add(name, crate::Surfaces::ALL, move |request: DoctorRequest| {
            let doctors = doctors.clone();
            async move { Ok(doctors.run(request).await) }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Scripted {
        name: &'static str,
        calls: Arc<AtomicUsize>,
        findings: Vec<Finding>,
    }

    struct Stalled {
        name: &'static str,
    }

    impl Doctor for Stalled {
        fn name(&self) -> &str {
            self.name
        }

        fn check(&self) -> Pin<Box<dyn Future<Output = Vec<Finding>> + Send + '_>> {
            Box::pin(std::future::pending())
        }
    }

    impl Doctor for Scripted {
        fn name(&self) -> &str {
            self.name
        }

        fn check(&self) -> Pin<Box<dyn Future<Output = Vec<Finding>> + Send + '_>> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                self.findings.clone()
            })
        }
    }

    fn finding(name: &str, level: DoctorLevel) -> Finding {
        Finding {
            level,
            message: name.to_owned(),
            hint: format!("inspect {name}"),
        }
    }

    fn register(doctors: &Doctors, name: &'static str, level: DoctorLevel) -> Arc<AtomicUsize> {
        let calls = Arc::new(AtomicUsize::new(0));
        doctors.register(Scripted {
            name,
            calls: calls.clone(),
            findings: vec![finding(name, level)],
        });
        calls
    }

    #[tokio::test]
    async fn configured_and_caller_skips_form_a_union() {
        let doctors = Doctors::new(vec!["configured".into(), "both".into()]);
        let configured = register(&doctors, "configured", DoctorLevel::Ok);
        let caller = register(&doctors, "caller", DoctorLevel::Warn);
        let both = register(&doctors, "both", DoctorLevel::Error);
        let kept = register(&doctors, "kept", DoctorLevel::Ok);
        let output = doctors
            .run(DoctorRequest {
                skip: vec!["caller".into(), "both".into(), "unknown".into()],
            })
            .await;
        assert_eq!(output, vec![finding("kept", DoctorLevel::Ok)]);
        for calls in [configured, caller, both] {
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }
        assert_eq!(kept.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn consumers_and_subsystems_share_registration_without_short_circuiting() {
        let doctors = Doctors::new(Vec::new());
        let subsystem = doctors.clone();
        let first = register(&subsystem, "subsystem", DoctorLevel::Error);
        let second = register(&doctors, "consumer", DoctorLevel::Warn);
        assert_eq!(
            doctors.run(DoctorRequest::default()).await,
            vec![
                finding("subsystem", DoctorLevel::Error),
                finding("consumer", DoctorLevel::Warn),
            ]
        );
        assert_eq!(first.load(Ordering::SeqCst), 1);
        assert_eq!(second.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn stalled_checks_time_out_concurrently_with_named_findings() {
        let doctors = Doctors::default();
        doctors.register(Stalled { name: "first" });
        doctors.register(Stalled { name: "second" });

        let started = tokio::time::Instant::now();
        let findings = doctors.run(DoctorRequest::default()).await;

        assert_eq!(started.elapsed(), DOCTOR_CHECK_TIMEOUT);
        assert_eq!(
            findings,
            vec![
                Finding {
                    level: DoctorLevel::Error,
                    message: "first timed out".into(),
                    hint: DOCTOR_TIMEOUT_HINT.into(),
                },
                Finding {
                    level: DoctorLevel::Error,
                    message: "second timed out".into(),
                    hint: DOCTOR_TIMEOUT_HINT.into(),
                },
            ]
        );
    }

    #[test]
    fn findings_preserve_the_wire_contract() {
        for (level, wire) in [
            (DoctorLevel::Ok, "ok"),
            (DoctorLevel::Warn, "warn"),
            (DoctorLevel::Error, "error"),
        ] {
            let value = serde_json::to_value(finding("check", level)).expect("finding JSON");
            assert_eq!(
                value,
                serde_json::json!({"level": wire, "message": "check", "hint": "inspect check"})
            );
            assert_eq!(
                serde_json::from_value::<Finding>(value).expect("finding round trip"),
                finding("check", level)
            );
        }
    }

    #[cfg(feature = "server")]
    mod surfaces {
        use super::*;
        use axum::{
            body::{Body, to_bytes},
            http::{Request, StatusCode},
        };
        use rmcp::{
            ErrorData, RoleServer, ServerHandler,
            handler::server::{router::tool::ToolRouter, tool::ToolCallContext},
            model::{
                CallToolRequest, CallToolRequestParams, CallToolResponse, ClientJsonRpcMessage,
                ClientRequest, NumberOrString, ServerJsonRpcMessage, ServerResult,
            },
            service::{RequestContext, serve_directly},
            transport::OneshotTransport,
        };
        use serde_json::{Value, json};
        use tower::ServiceExt;

        struct Server(ToolRouter<Self>);

        impl ServerHandler for Server {
            async fn call_tool(
                &self,
                params: CallToolRequestParams,
                context: RequestContext<RoleServer>,
            ) -> Result<CallToolResponse, ErrorData> {
                self.0
                    .call(ToolCallContext::new(self, params, context))
                    .await
            }
        }

        #[tokio::test]
        async fn http_and_mcp_run_the_same_registered_checks() {
            let doctors = Doctors::new(vec!["configured".into()]);
            let mut ops = crate::Ops::<Server>::new();
            doctors.add_to(&mut ops).expect("doctor operation");
            let configured = register(&doctors, "configured", DoctorLevel::Ok);
            let caller = register(&doctors, "caller", DoctorLevel::Warn);
            let kept = register(&doctors, "kept", DoctorLevel::Error);
            let built = ops.build().expect("built doctor surfaces");
            let tools = built.tools.list_all();
            assert_eq!(tools.len(), 1);
            assert_eq!(tools[0].name, "system_doctor");
            let input = json!({"skip": ["caller"]});
            let request = Request::post("/ops/system.doctor")
                .header("content-type", "application/json")
                .body(Body::from(input.to_string()))
                .expect("HTTP request");
            let (router, _) = built.http.split_for_parts();
            let response = router.oneshot(request).await.expect("HTTP response");
            assert_eq!(response.status(), StatusCode::OK);
            let body = to_bytes(response.into_body(), 4096)
                .await
                .expect("HTTP body");
            let http: Value = serde_json::from_slice(&body).expect("HTTP envelope");
            assert_eq!(http["ok"], true);
            assert_eq!(http["data"], json!([finding("kept", DoctorLevel::Error)]));

            let params = CallToolRequestParams::new("system_doctor")
                .with_arguments(input.as_object().expect("MCP input").clone());
            let request = ClientJsonRpcMessage::request(
                ClientRequest::CallToolRequest(CallToolRequest::new(params)),
                NumberOrString::Number(1),
            );
            let (transport, mut responses) = OneshotTransport::<RoleServer>::new(request);
            let server = serve_directly(Server(built.tools), transport, None);
            let response = responses.recv().await.expect("MCP response");
            let ServerJsonRpcMessage::Response(response) = response else {
                panic!("MCP request failed: {response:?}")
            };
            let ServerResult::CallToolResult(result) = response.result else {
                panic!("expected doctor tool result")
            };
            assert_eq!(result.structured_content, Some(http));
            assert!(!result.is_error.unwrap_or(false));
            server.waiting().await.expect("MCP service joined");
            assert_eq!(configured.load(Ordering::SeqCst), 0);
            assert_eq!(caller.load(Ordering::SeqCst), 0);
            assert_eq!(kept.load(Ordering::SeqCst), 2);
        }
    }
}
