use super::{argv, state, unavailable};
use crate::{PermissionMode, Profile};
use sc_error::Error;
use sc_invoke::{Env, LaunchSpec, Session, SessionExit, SessionOptions};
use tokio_util::sync::CancellationToken;

fn failed(error: Error) -> Error {
    unavailable().with_source(error)
}

pub(super) fn launch(profile: &Profile) -> Result<LaunchSpec, Error> {
    let cwd = profile
        .effective_cwd()
        .filter(|p| p.is_absolute() && p.is_dir())
        .ok_or_else(|| {
            sc_invoke::codes::invalid_spec("pi cwd must be an absolute existing directory")
        })?;
    let mut launch = profile.launch.clone();
    launch.cwd = Some(cwd.to_owned());
    if launch.program.is_none() {
        launch.program = Some("pi".into());
    }
    Ok(launch)
}

pub(super) async fn check(profile: &Profile, env: &Env) -> Result<(), Error> {
    let mut spec = launch(profile)?;
    spec.args.push("--version".into());
    let mut process = sc_invoke::spawn_session(&spec, env.clone(), CancellationToken::new())
        .await
        .map_err(failed)?;
    let first = process
        .next_line()
        .await
        .map_err(failed)?
        .unwrap_or_default();
    let exit = process.wait().await.map_err(failed)?;
    if !matches!(exit, SessionExit::Exited { status, .. } if status.success()) {
        return Err(unavailable());
    }
    state::version(&first)?;
    let mut spec = launch(profile)?;
    spec.args
        .extend(["--mode".into(), "rpc".into(), "--no-session".into()]);
    let mut process = sc_invoke::spawn_session_with(
        &spec,
        env.clone(),
        CancellationToken::new(),
        SessionOptions::new().with_line_limit(8 * 1024 * 1024),
    )
    .await
    .map_err(failed)?;
    process
        .send_line(r#"{"type":"get_state"}"#)
        .await
        .map_err(failed)?;
    let response = process
        .next_line()
        .await
        .map_err(failed)?
        .ok_or_else(unavailable)?;
    let value: serde_json::Value =
        serde_json::from_str(&response).map_err(|e| unavailable().with_source(e))?;
    if value["type"] != "response" || value["command"] != "get_state" || value["success"] != true {
        let _ = process.kill().await;
        return Err(unavailable());
    }
    let exit = process.wait().await.map_err(failed)?;
    if matches!(exit, SessionExit::Exited { status, .. } if status.success()) {
        Ok(())
    } else {
        Err(unavailable())
    }
}

pub(super) async fn spawn(
    profile: &Profile,
    env: Env,
    native_ref: &str,
    mode: PermissionMode,
    cancel: CancellationToken,
) -> Result<Session, Error> {
    let mut spec = launch(profile)?;
    let dir = spec
        .cwd
        .as_ref()
        .ok_or_else(unavailable)?
        .join(".sc/pi-sessions");
    let create_dir = dir.clone();
    tokio::task::spawn_blocking(move || std::fs::create_dir_all(create_dir))
        .await
        .map_err(|e| unavailable().with_source(e))?
        .map_err(|e| unavailable().with_source(e))?;
    let file = dir.join(format!("{native_ref}.jsonl"));
    let path = file.to_str().ok_or_else(unavailable)?;
    spec.args
        .extend(argv::spawn_args(profile.model.as_deref(), path, mode));
    sc_invoke::spawn_session_with(
        &spec,
        env,
        cancel,
        SessionOptions::new().with_line_limit(8 * 1024 * 1024),
    )
    .await
    .map_err(failed)
}
