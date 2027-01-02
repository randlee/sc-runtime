use crate::error;

#[test]
fn claude_unauthenticated_is_cataloged_without_details() {
    let error = error::claude_unauthenticated();
    assert_eq!(error.code().wire(), "AI.CLAUDE_UNAUTHENTICATED");
    assert_eq!(
        error.fields().hints,
        [
            "Sign in with `claude auth login` or set ANTHROPIC_API_KEY in the profile environment, then retry."
        ]
    );
    assert!(error.fields().details.is_empty());
}

#[test]
fn unsupported_backend_version_has_typed_fields_and_install_hint() {
    let error = error::backend_version_unsupported("claude", "1.2.3", "1.0.0");
    assert_eq!(error.code().wire(), "AI.BACKEND_VERSION_UNSUPPORTED");
    assert_eq!(error.class(), crate::error::UNAVAILABLE);
    assert_eq!(
        error.to_string(),
        "the `claude` backend version `1.0.0` is below the supported minimum `1.2.3`"
    );
    assert_eq!(error.fields().hints, ["install claude >= 1.2.3"]);
    assert_eq!(
        error.fields().details,
        [
            ("backend", sc_error::Field::from("claude")),
            ("minimum", sc_error::Field::from("1.2.3")),
            ("found", sc_error::Field::from("1.0.0")),
        ]
    );
    assert!(
        crate::error::CATALOG
            .errors
            .iter()
            .any(|row| row.code.wire() == "AI.BACKEND_VERSION_UNSUPPORTED"
                && !row.code.hint().is_empty())
    );
}

#[test]
fn every_declared_ai_error_has_a_recovery_hint() {
    assert!(!crate::error::ALL.is_empty());
    assert!(
        crate::error::ALL
            .iter()
            .all(|code| !code.hint().trim().is_empty())
    );
}
