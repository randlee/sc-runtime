//! AI error codes. [ANC-002, ANC-003, ANC-009, ANC-020]

sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        NOT_FOUND = "The named item does not exist.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        UNAUTHENTICATED = "The caller or backend lacks valid credentials.",
        FORBIDDEN = "The request is refused by policy.",
    }
    pub enum AiError;

    BACKEND_UNAVAILABLE(backend) wire "AI.BACKEND_UNAVAILABLE"
        => UNAVAILABLE, Error, "the `{backend}` backend is unavailable",
           "Start the backend or correct the profile endpoint, then retry.";
    MODEL_MISSING(model) wire "AI.MODEL_MISSING"
        => NOT_FOUND, Error, "model `{model}` is not installed on the backend",
           "Install the model on the backend or select another model.";
    CODEX_UNAUTHENTICATED wire "AI.CODEX_UNAUTHENTICATED"
        => UNAUTHENTICATED, Error, "the Codex installation is not authenticated",
           "Sign in to Codex on this machine, then retry.";
    CLAUDE_UNAUTHENTICATED wire "AI.CLAUDE_UNAUTHENTICATED"
        => UNAUTHENTICATED, Error, "the Claude Code installation is not signed in",
           "Sign in with `claude auth login` or set ANTHROPIC_API_KEY in the profile environment, then retry.";
    WORKSPACE_REFUSED(workspace) wire "AI.WORKSPACE_REFUSED"
        => FORBIDDEN, Error, "workspace `{workspace}` is not approved for this profile",
           "Select a workspace the profile configures.";
    OUTCOME_UNKNOWN wire "AI.OUTCOME_UNKNOWN"
        => UNAVAILABLE, Error, "the run may have completed before the failure",
           "Inspect the transcript and resend only if the work did not happen.";
    PROFILE_NOT_FOUND(profile) wire "AI.PROFILE_NOT_FOUND"
        => NOT_FOUND, Error, "profile `{profile}` is not configured", "Use a configured profile name.";
    SESSION_NOT_FOUND(id: i64) wire "AI.SESSION_NOT_FOUND"
        => NOT_FOUND, Error, "session {id} not found", "Use an existing session id.";
    APPROVAL_NOT_FOUND(id: i64) wire "AI.APPROVAL_NOT_FOUND"
        => NOT_FOUND, Error, "approval {id} not found", "Use a pending approval id.";
    APPROVAL_STALE(id: i64) wire "AI.APPROVAL_STALE"
        => CONFLICT, Error, "approval {id} is already resolved or expired",
           "Reload the session to see the resolution.";
    DECISION_TOKEN_INVALID wire "AI.DECISION_TOKEN_INVALID"
        => FORBIDDEN, Error, "the decision token does not match the session",
           "Reload the session snapshot to get a current token.";
    INVALID_CURSOR(cursor) wire "AI.INVALID_CURSOR"
        => INVALID_INPUT, Error, "cursor `{cursor}` is not a valid event sequence",
           "Use 0 or the next_cursor of a previous page.";
    BACKPRESSURE wire "AI.BACKPRESSURE"
        => UNAVAILABLE, Error, "the AI event queue is full", "Stop the run or retry after the consumer catches up.";
    COMMAND_CONFLICT wire "AI.CONFLICT"
        => CONFLICT, Error, "the AI command conflicts with the stored state", "Refresh the session and use a new request id for a new message.";
    TEXT_TOO_LONG wire "AI.TEXT_TOO_LONG"
        => INVALID_INPUT, Error, "the message exceeds the text limit", "Shorten the message before retrying.";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_unauthenticated_is_cataloged_with_a_hint_and_no_detail_payload() {
        let error = claude_unauthenticated();
        assert_eq!(error.code(), CLAUDE_UNAUTHENTICATED);
        assert_eq!(error.code().wire(), "AI.CLAUDE_UNAUTHENTICATED");
        assert_eq!(error.class(), UNAUTHENTICATED);
        assert!(
            CATALOG
                .errors
                .iter()
                .any(|row| row.code == CLAUDE_UNAUTHENTICATED)
        );
        let document: serde_json::Value = serde_json::from_str(&error.to_json()).unwrap();
        assert!(!document["hints"].as_array().unwrap().is_empty());
        assert!(matches!(
            AiError::of(&error),
            Some(AiError::ClaudeUnauthenticated {})
        ));
    }
}
