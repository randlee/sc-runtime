//! Codex app-server over the supervised invocation session. [REQ-AI-0017..0021]
mod actor;
mod wire;

use crate::{AiAdapter, Capabilities, Opened, Profile, SessionBinding};
use async_trait::async_trait;
use sc_error::Error;
use tokio_util::sync::CancellationToken;

/// Codex app-server adapter for supervised, resumable sessions.
#[derive(Clone, Copy, Debug, Default)]
pub struct CodexAdapter;

fn unavailable() -> Error {
    crate::error::backend_unavailable("codex")
}

fn launch(profile: &Profile) -> Result<sc_invoke::LaunchSpec, Error> {
    let cwd = profile
        .effective_cwd()
        .filter(|p| p.is_absolute() && p.is_dir())
        .ok_or_else(|| {
            sc_invoke::codes::invalid_spec("Codex cwd must be an absolute existing directory")
        })?;
    let mut launch = profile.launch.clone();
    launch.cwd = Some(cwd.to_owned());
    if launch.program.is_none() {
        launch.program = Some("codex".into());
        launch.args.insert(0, "app-server".into());
    }
    Ok(launch)
}

#[async_trait]
impl AiAdapter for CodexAdapter {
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
        let mut wire =
            wire::Wire::connect(&launch(profile)?, env.clone(), CancellationToken::new()).await?;
        wire.close().await
    }

    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        open_with_close(binding, wire::Wire::close).await
    }
}

/// Adds the approval policy (and, for Auto, the sandbox) to `thread/start` and
/// `thread/resume` params. Ask names `on-request` so user config cannot silence prompts.
fn approval_params(mode: crate::PermissionMode, params: &mut serde_json::Value) {
    let (policy, sandbox) = match mode {
        crate::PermissionMode::Ask => ("on-request", None),
        crate::PermissionMode::Auto => ("never", Some("workspace-write")),
    };
    params["approvalPolicy"] = policy.into();
    if let Some(sandbox) = sandbox {
        params["sandbox"] = sandbox.into();
    }
}

async fn open_with_close(
    binding: SessionBinding,
    close: impl AsyncFnOnce(&mut wire::Wire) -> Result<(), Error>,
) -> Result<Opened, Error> {
    let cancel = CancellationToken::new();
    let spec = launch(&binding.profile)?;
    let env = binding.env.expose().clone();
    let mut wire = wire::Wire::connect(&spec, env, cancel.clone()).await?;
    let (method, mut params) = match binding.native_ref {
        Some(id) => ("thread/resume", serde_json::json!({"threadId":id})),
        None => ("thread/start", serde_json::json!({})),
    };
    if let Some(model) = binding.profile.model {
        params["model"] = model.into();
    }
    approval_params(binding.profile.permission, &mut params);
    let result = wire.call(method, params).await.and_then(|response| {
        response["thread"]["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(unavailable)
    });
    match result {
        Ok(thread) => Ok(Opened {
            native_ref: Some(thread.clone()),
            handle: Box::new(actor::spawn(wire, thread, cancel)),
        }),
        Err(error) => Err(match close(&mut wire).await {
            Ok(()) => error,
            Err(cleanup) => error.with_field("close_error", cleanup.code().wire()),
        }),
    }
}

#[cfg(test)]
#[path = "../../tests/codex/mod.rs"]
mod tests;
