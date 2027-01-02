//! Claude Code backend over `sc-invoke` session mode (REQ-AI-0038).
mod actor;
pub(crate) mod argv;
mod auth;
mod child;
pub(crate) mod map;

use crate::{AiAdapter, Capabilities, Opened, Profile, SessionBinding};
use async_trait::async_trait;
use sc_error::Error;
use std::time::{SystemTime, UNIX_EPOCH};

pub use actor::ClaudeHandle;

/// Lowest supported Claude Code CLI release (REQ-AI-0041, D31 C6).
pub const MIN_CLAUDE_VERSION: (u32, u32, u32) = (2, 1, 358);

/// Adapter for Claude Code sessions.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClaudeAdapter;

fn unavailable() -> Error {
    crate::error::backend_unavailable("claude")
}

fn launch(profile: &Profile) -> Result<sc_invoke::LaunchSpec, Error> {
    let cwd = profile
        .effective_cwd()
        .filter(|path| path.is_absolute() && path.is_dir())
        .ok_or_else(|| {
            crate::error::workspace_refused(profile.workspace.as_deref().unwrap_or(""))
        })?;
    let mut launch = profile.launch.clone();
    launch.cwd = Some(cwd.to_owned());
    if launch.program.is_none() {
        launch.program = Some("claude".into());
    }
    Ok(launch)
}

#[async_trait]
impl AiAdapter for ClaudeAdapter {
    fn validate_profile(&self, profile: &Profile) -> Result<(), Error> {
        launch(profile).map(|_| ())
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            stop: true,
            approvals: true,
        }
    }

    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error> {
        match auth::check(&launch(profile)?, env)
            .await
            .map_err(|error| unavailable().with_source(error))?
        {
            auth::AuthState::SignedIn => Ok(()),
            auth::AuthState::SignedOut => Err(crate::error::claude_unauthenticated()),
            auth::AuthState::Unreadable => Err(unavailable()),
        }
    }

    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        self.validate_profile(&binding.profile)?;
        let resume = binding.native_ref.is_some();
        let native_ref = binding.native_ref.unwrap_or_else(|| {
            let millis = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_millis() as u64);
            crate::new_native_session_id(millis)
        });
        let handle = ClaudeHandle::new(
            launch(&binding.profile)?,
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
