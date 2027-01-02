//! pi_agent_rust backend over supervised RPC sessions. [REQ-AI-0034, REQ-AI-0039]
mod actor;
mod argv;
mod child;
mod map;
#[cfg(test)]
#[path = "../../tests/pi/mod.rs"]
mod replay_tests;
mod state;

use crate::{AiAdapter, Capabilities, Opened, Profile, SessionBinding};
use async_trait::async_trait;
use sc_error::Error;

/// Lowest supported pi release; newer releases are accepted.
pub const MIN_PI_VERSION: (u32, u32, u32) = (0, 9, 0);

/// Adapter for pi_agent_rust sessions.
#[derive(Clone, Copy, Debug, Default)]
pub struct PiAdapter;

fn unavailable() -> Error {
    crate::error::backend_unavailable("pi")
}

fn valid_ref(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

#[async_trait]
impl AiAdapter for PiAdapter {
    fn validate_profile(&self, profile: &Profile) -> Result<(), Error> {
        profile.launch_spec("pi").map(|_| ())
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            stop: true,
            approvals: true,
        }
    }
    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error> {
        child::check(profile, env).await
    }
    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        self.validate_profile(&binding.profile)?;
        let id = match &binding.native_ref {
            Some(id) if valid_ref(id) => id.clone(),
            Some(_) => {
                return Err(sc_invoke::codes::invalid_spec(
                    "invalid pi native session id",
                ));
            }
            None => {
                let millis = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|error| unavailable().with_source(error))?
                    .as_millis();
                crate::new_native_session_id(u64::try_from(millis).unwrap_or(u64::MAX))
            }
        };
        Ok(Opened {
            native_ref: Some(id.clone()),
            handle: Box::new(actor::spawn(binding, id)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_reference_is_a_uuid_not_a_path() {
        assert!(valid_ref("01234567-89ab-cdef-0123-456789abcdef"));
        assert!(!valid_ref("../../outside"));
        assert!(!valid_ref("01234567-89ab-cdef-0123-456789abcdeg"));
    }

    #[test]
    fn spawn_args_set_the_requested_permission_and_model() {
        assert_eq!(
            argv::spawn_args(Some("model"), "/tmp/s.jsonl", crate::PermissionMode::Ask),
            [
                "--mode",
                "rpc",
                "--approval-mode",
                "always-ask",
                "--session",
                "/tmp/s.jsonl",
                "--model",
                "model"
            ]
        );
        assert_eq!(
            argv::spawn_args(None, "/tmp/s.jsonl", crate::PermissionMode::Auto),
            [
                "--mode",
                "rpc",
                "--approval-mode",
                "yolo",
                "--session",
                "/tmp/s.jsonl"
            ]
        );
    }
}
