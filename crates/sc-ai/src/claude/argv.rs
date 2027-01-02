//! The exact Claude Code spawn argument vector (REQ-AI-0038).
use crate::PermissionMode;

/// How the child identifies its conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SessionFlag<'a> {
    /// First spawn of an id this adapter created.
    New(&'a str),
    /// Any later spawn of an existing conversation.
    Resume(&'a str),
}

/// Arguments after the program name. Operator `launch.args` go before these.
pub(crate) fn spawn_args(
    model: Option<&str>,
    session: SessionFlag<'_>,
    mode: PermissionMode,
) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
    ]
    .map(str::to_owned)
    .into();
    if let Some(model) = model {
        args.extend(["--model".into(), model.into()]);
    }
    match session {
        SessionFlag::New(id) => args.extend(["--session-id".into(), id.into()]),
        SessionFlag::Resume(id) => args.extend(["--resume".into(), id.into()]),
    }
    let tail: &[&str] = match mode {
        PermissionMode::Ask => &[
            "--permission-mode",
            "default",
            "--permission-prompt-tool",
            "stdio",
        ],
        PermissionMode::Auto => &["--permission-mode", "bypassPermissions"],
    };
    args.extend(tail.iter().map(|s| (*s).to_owned()));
    args
}

/// The permission mode value the init line must report for `mode`.
pub(crate) fn expected_init_mode(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Ask => "default",
        PermissionMode::Auto => "bypassPermissions",
    }
}
