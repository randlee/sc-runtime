//! The exact pi RPC spawn argument vector (REQ-AI-0039).
use crate::PermissionMode;

/// Arguments after the program name. `session_file` is an absolute path that
/// pi creates when missing. Operator `launch.args` go before these.
pub(crate) fn spawn_args(
    model: Option<&str>,
    session_file: &str,
    mode: PermissionMode,
) -> Vec<String> {
    let approval = match mode {
        PermissionMode::Ask => "always-ask",
        PermissionMode::Auto => "yolo",
    };
    let mut args: Vec<String> = ["--mode", "rpc", "--approval-mode", approval, "--session"]
        .map(str::to_owned)
        .into();
    args.push(session_file.into());
    if let Some(model) = model {
        args.extend(["--model".into(), model.into()]);
    }
    args
}
