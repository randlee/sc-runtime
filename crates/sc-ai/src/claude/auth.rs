//! Claude CLI authentication status.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AuthState {
    SignedIn,
    SignedOut,
    Unreadable,
}

pub(crate) async fn check(
    base: &sc_invoke::LaunchSpec,
    env: &sc_invoke::Env,
) -> Result<AuthState, sc_error::Error> {
    let mut spec = base.clone();
    spec.args.extend(["auth".into(), "status".into()]);
    let mut session = sc_invoke::spawn_session(
        &spec,
        env.clone(),
        tokio_util::sync::CancellationToken::new(),
    )
    .await
    .map_err(|error| super::unavailable().with_source(error))?;
    let mut stdout = String::new();
    while let Some(line) = session.next_line().await? {
        stdout.push_str(&line);
        stdout.push('\n');
    }
    let exit = session.wait().await?;
    let exit_code = match exit {
        sc_invoke::SessionExit::Exited { status, .. } => status.code(),
        sc_invoke::SessionExit::Cancelled { .. } => None,
    };
    Ok(parse_auth_status(&stdout, exit_code))
}

pub(crate) fn parse_auth_status(stdout: &str, exit_code: Option<i32>) -> AuthState {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(stdout) else {
        return AuthState::Unreadable;
    };
    match value.get("loggedIn").and_then(serde_json::Value::as_bool) {
        Some(true) if exit_code == Some(0) => AuthState::SignedIn,
        Some(false) if exit_code == Some(1) => AuthState::SignedOut,
        _ => AuthState::Unreadable,
    }
}
