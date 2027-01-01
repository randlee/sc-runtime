//! Private runtime checks registered in the application's shared doctor registry.

use futures_util::future::BoxFuture;
use rmcp::transport::streamable_http_server::{SessionId, SessionManager};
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

// Erase the manager without exposing its transport and error types on the builder.
pub(crate) trait SessionProbe: Send + Sync {
    fn active<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Option<bool>>;
}

impl<M: SessionManager> SessionProbe for M {
    fn active<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Option<bool>> {
        Box::pin(async move { self.has_session(id).await.ok() })
    }
}

#[derive(Clone, Default)]
pub(crate) struct McpCheck {
    sessions: Arc<Mutex<Option<BTreeSet<SessionId>>>>,
    probe: Option<Arc<dyn SessionProbe>>,
}

impl McpCheck {
    pub(crate) fn sessions(&self) -> std::sync::MutexGuard<'_, Option<BTreeSet<SessionId>>> {
        self.sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    async fn prune(&self, probe: &dyn SessionProbe) -> bool {
        // Do not hold the mount lock over manager calls or replace concurrent opens.
        let Some(ids) = self.sessions().clone() else {
            return true;
        };
        let mut verified = true;
        for id in ids {
            match probe.active(&id).await {
                Some(false) => {
                    if let Some(current) = self.sessions().as_mut()
                        && current
                            .get(&id)
                            .is_some_and(|saved| Arc::ptr_eq(saved, &id))
                    {
                        current.remove(&id);
                    }
                }
                Some(true) => {}
                None => verified = false,
            }
        }
        verified
    }
}
impl Doctor for McpCheck {
    fn name(&self) -> &str {
        "mcp"
    }
    fn check(&self) -> Pin<Box<dyn Future<Output = Vec<Finding>> + Send + '_>> {
        Box::pin(async move {
            let (level, hint) = match &self.probe {
                None => (
                    DoctorLevel::Ok,
                    "Silently expired sessions remain counted until a close or 404 is observed.",
                ),
                Some(probe) if !self.prune(probe.as_ref()).await => (
                    DoctorLevel::Warn,
                    "The session manager could not verify all sessions. Check the MCP service.",
                ),
                Some(_) => (DoctorLevel::Ok, ""),
            };
            match self.sessions().as_ref() {
                Some(sessions) => finding(
                    level,
                    format!(
                        "MCP endpoint mounted; {} sessions opened and not closed",
                        sessions.len()
                    ),
                    hint,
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

pub(crate) fn register(
    doctors: Doctors,
    probe: Option<Arc<dyn SessionProbe>>,
) -> (HttpCheck, McpCheck) {
    let http = HttpCheck::default();
    let mcp = McpCheck {
        probe,
        ..Default::default()
    };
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
    async fn mcp_doctor_preserves_unverified_sessions_and_explains_the_count() {
        struct Unavailable;
        impl SessionProbe for Unavailable {
            fn active<'a>(&'a self, _: &'a SessionId) -> BoxFuture<'a, Option<bool>> {
                Box::pin(async { None })
            }
        }
        let mut check = McpCheck::default();
        *check.sessions() = Some(BTreeSet::from([SessionId::from("observed")]));
        let observed = &check.check().await[0];
        assert_eq!(observed.level, DoctorLevel::Ok);
        assert!(observed.hint.contains("expired"));
        check.probe = Some(Arc::new(Unavailable));
        let uncertain = &check.check().await[0];
        assert_eq!(uncertain.level, DoctorLevel::Warn);
        assert_eq!(uncertain.message, observed.message);
        assert!(uncertain.hint.contains("could not verify"));
    }

    #[tokio::test]
    async fn http_doctor_reports_serving_and_guard_drop() {
        let doctors = Doctors::default();
        let (http, mcp) = register(doctors.clone(), None);
        assert_eq!(http.check().await[0].level, DoctorLevel::Error);
        let serving = http.serving();
        assert_eq!(http.check().await[0].level, DoctorLevel::Ok);
        drop(serving);
        assert_eq!(http.check().await[0].level, DoctorLevel::Error);
        assert_eq!(mcp.check().await[0].level, DoctorLevel::Warn);
    }
}
