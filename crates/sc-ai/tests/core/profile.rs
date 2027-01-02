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
