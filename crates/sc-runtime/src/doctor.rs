//! Private runtime checks registered in the application's shared doctor registry.

use sc_command::{Doctor, DoctorLevel, Doctors, Finding};
use std::{
    collections::BTreeSet,
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

fn finding(level: DoctorLevel, message: String, hint: &str) -> Vec<Finding> {
    vec![Finding {
        level,
        message,
        hint: hint.into(),
    }]
}

#[derive(Clone, Default)]
pub(crate) struct HttpCheck(Arc<AtomicBool>);
impl HttpCheck {
    pub(crate) fn serving(&self) -> Serving {
        self.0.store(true, Ordering::Release);
        Serving(Arc::clone(&self.0))
    }
}
pub(crate) struct Serving(Arc<AtomicBool>);
impl Drop for Serving {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
impl Doctor for HttpCheck {
    fn name(&self) -> &str {
        "http"
    }
    fn check(&self) -> Pin<Box<dyn Future<Output = Vec<Finding>> + Send + '_>> {
        Box::pin(async move {
            if self.0.load(Ordering::Acquire) {
                finding(
                    DoctorLevel::Ok,
                    "HTTP listener bound and serving".into(),
                    "",
                )
            } else {
                finding(
                    DoctorLevel::Error,
                    "HTTP listener is not serving".into(),
                    "Check daemon startup and endpoint configuration.",
                )
            }
        })
    }
}

#[derive(Clone, Default)]
pub(crate) struct McpCheck {
    pub(crate) sessions: Arc<Mutex<Option<BTreeSet<String>>>>,
}
impl Doctor for McpCheck {
    fn name(&self) -> &str {
        "mcp"
    }
    fn check(&self) -> Pin<Box<dyn Future<Output = Vec<Finding>> + Send + '_>> {
        Box::pin(async move {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match sessions.as_ref() {
                Some(sessions) => finding(
                    DoctorLevel::Ok,
                    format!(
                        "MCP endpoint mounted; {} sessions opened and not closed",
                        sessions.len()
                    ),
                    "Silently expired sessions remain counted until a close or 404 is observed.",
                ),
                None => finding(
                    DoctorLevel::Warn,
                    "MCP endpoint not mounted; 0 sessions opened and not closed".into(),
                    "Mount an MCP service to enable MCP clients.",
                ),
            }
        })
    }
}

pub(crate) fn register(doctors: Doctors) -> (HttpCheck, McpCheck) {
    let http = HttpCheck::default();
    let mcp = McpCheck::default();
    doctors.register(http.clone()).register(mcp.clone());
    (http, mcp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_command::DoctorRequest;

    #[tokio::test]
    async fn builder_registers_checks_in_shared_registry_even_when_startup_fails() {
        let doctors = Doctors::default();
        let app = sc_transport::AppName::new("doctor-test").unwrap();
        let config = crate::DaemonConfig {
            endpoint_flag: Some("not-an-endpoint".into()),
            ..Default::default()
        };
        let result = crate::Daemon::builder(&app, &config)
            .doctors(doctors.clone())
            .stores(|| async { Ok(()) })
            .routes(|()| utoipa_axum::router::OpenApiRouter::new())
            .run()
            .await;
        assert!(result.is_err());
        let findings = doctors.run(DoctorRequest::default()).await;
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0].level, DoctorLevel::Error);
        assert_eq!(findings[1].level, DoctorLevel::Warn);
    }

    #[tokio::test]
    async fn http_doctor_reports_serving_and_guard_drop() {
        let doctors = Doctors::default();
        let (http, mcp) = register(doctors.clone());
        assert_eq!(http.check().await[0].level, DoctorLevel::Error);
        let serving = http.serving();
        assert_eq!(http.check().await[0].level, DoctorLevel::Ok);
        drop(serving);
        assert_eq!(http.check().await[0].level, DoctorLevel::Error);
        assert_eq!(mcp.check().await[0].level, DoctorLevel::Warn);
    }
}
