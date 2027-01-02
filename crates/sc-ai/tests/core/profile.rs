use crate::{PermissionMode, Profile};

#[test]
fn profile_permission_defaults_to_ask_and_accepts_only_named_modes() {
    let defaulted: Profile = serde_json::from_value(serde_json::json!({
        "backend": "claude"
    }))
    .unwrap();
    assert_eq!(defaulted.permission, PermissionMode::Ask);

    for (value, expected) in [("ask", PermissionMode::Ask), ("auto", PermissionMode::Auto)] {
        let profile: Profile = serde_json::from_value(serde_json::json!({
            "backend": "claude",
            "permission": value
        }))
        .unwrap();
        assert_eq!(profile.permission, expected);
    }

    for value in [
        serde_json::json!("yolo"),
        serde_json::json!("Auto"),
        serde_json::json!(""),
        serde_json::Value::Null,
    ] {
        assert!(
            serde_json::from_value::<Profile>(serde_json::json!({
                "backend": "claude",
                "permission": value
            }))
            .is_err(),
            "accepted invalid permission value {value}"
        );
    }
}

fn check_workspaces(adapter: &dyn crate::AiAdapter, backend: &str) {
    let dir = tempfile::tempdir().unwrap();
    let file = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    let mut profile: Profile = serde_json::from_value(serde_json::json!({
        "backend": backend,
        "workspace": dir.path()
    }))
    .unwrap();
    adapter.validate_profile(&profile).unwrap();
    for path in [
        dir.path().join("missing"),
        "relative".into(),
        file.path().to_owned(),
    ] {
        profile.launch.cwd = Some(path.clone());
        let error = adapter.validate_profile(&profile).unwrap_err();
        assert_eq!(error.code(), crate::error::WORKSPACE_REFUSED);
        assert!(error.to_string().contains(&path.display().to_string()));
    }
    profile.launch.cwd = None;
    profile.workspace = None;
    assert_eq!(
        adapter.validate_profile(&profile).unwrap_err().code(),
        crate::error::WORKSPACE_REFUSED
    );
}

#[test]
fn claude_refuses_invalid_workspaces() {
    check_workspaces(&crate::ClaudeAdapter, "claude");
}

#[test]
fn codex_refuses_invalid_workspaces() {
    check_workspaces(&crate::CodexAdapter, "codex");
}

#[test]
fn pi_refuses_invalid_workspaces() {
    check_workspaces(&crate::PiAdapter, "pi");
}
