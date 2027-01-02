//! Claude Code backend over `sc-invoke` session mode (REQ-AI-0038).
mod actor;
pub(crate) mod argv;
mod auth;
mod child;
pub(crate) mod map;

use crate::{AiAdapter, Capabilities, Opened, Profile, SessionBinding};
use actor::ClaudeHandle;
use async_trait::async_trait;
use sc_error::Error;
use std::time::{SystemTime, UNIX_EPOCH};

/// Lowest supported Claude Code CLI release (REQ-AI-0041, D31 C6).
pub const MIN_CLAUDE_VERSION: (u32, u32, u32) = (2, 1, 358);

/// Adapter for Claude Code sessions.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClaudeAdapter;

fn unavailable() -> Error {
    crate::error::backend_unavailable("claude")
}

fn auth_error(state: auth::AuthState) -> Result<(), Error> {
    match state {
        auth::AuthState::SignedIn => Ok(()),
        auth::AuthState::SignedOut => Err(crate::error::claude_unauthenticated()),
        auth::AuthState::Unreadable => Err(unavailable()),
    }
}

async fn check_auth(launch: &sc_invoke::LaunchSpec, env: &sc_invoke::Env) -> Result<(), Error> {
    let state = auth::check(launch, env)
        .await
        .map_err(|error| unavailable().with_source(error))?;
    auth_error(state)
}

#[async_trait]
impl AiAdapter for ClaudeAdapter {
    fn validate_profile(&self, profile: &Profile) -> Result<(), Error> {
        profile.launch_spec("claude").map(|_| ())
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            stop: true,
            approvals: true,
        }
    }

    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error> {
        check_auth(&profile.launch_spec("claude")?, env).await
    }

    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        let spec = binding.profile.launch_spec("claude")?;
        let resume = binding.native_ref.is_some();
        let native_ref = binding.native_ref.unwrap_or_else(|| {
            let millis = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_millis() as u64);
            crate::new_native_session_id(millis)
        });
        let handle = ClaudeHandle::new(
            spec,
            binding.env.expose().clone(),
            binding.profile.model,
            binding.profile.permission,
            native_ref.clone(),
            resume,
        );
        Ok(Opened {
            native_ref: Some(native_ref),
            handle: Box::new(handle),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/claude/mod.rs"]
mod tests;
