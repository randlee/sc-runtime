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
    let mut launch = profile.launch.clone();
    if launch.cwd.is_none() {
        launch.cwd = profile.workspace.as_ref().map(Into::into);
    }
    if !launch
        .cwd
        .as_deref()
        .is_some_and(|p| p.is_absolute() && p.is_dir())
    {
        return Err(sc_invoke::codes::invalid_spec(
            "Codex cwd must be an absolute existing directory",
        ));
    }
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
            wire::Wire::spawn(&launch(profile)?, env.clone(), CancellationToken::new()).await?;
        let result = wire.initialize().await;
        wire.close().await?;
        result
    }

    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error> {
        let cancel = CancellationToken::new();
        let mut wire = wire::Wire::spawn(
            &launch(&binding.profile)?,
            binding.env.expose().clone(),
            cancel.clone(),
        )
        .await?;
        let result = async {
            wire.initialize().await?;
            let (method, mut params) = match binding.native_ref {
                Some(id) => ("thread/resume", serde_json::json!({"threadId":id})),
                None => ("thread/start", serde_json::json!({})),
            };
            if let Some(model) = binding.profile.model {
                params["model"] = model.into();
            }
            let response = wire.call(method, params).await?;
            response
                .pointer("/thread/id")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .ok_or_else(unavailable)
        }
        .await;
        match result {
            Ok(thread) => Ok(Opened {
                native_ref: Some(thread.clone()),
                handle: Box::new(actor::spawn(wire, thread, cancel)),
            }),
            Err(error) => {
                wire.close().await?;
                Err(error)
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/codex/mod.rs"]
mod tests;
