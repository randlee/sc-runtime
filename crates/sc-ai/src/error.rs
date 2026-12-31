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
    RUN_NOT_FOUND(id: i64) wire "AI.RUN_NOT_FOUND"
        => NOT_FOUND, Error, "run {id} not found", "Use an existing run id.";
    APPROVAL_NOT_FOUND(id: i64) wire "AI.APPROVAL_NOT_FOUND"
        => NOT_FOUND, Error, "approval {id} not found", "Use a pending approval id.";
    RUN_ACTIVE(id: i64) wire "AI.RUN_ACTIVE"
        => CONFLICT, Error, "run {id} is still active in this session",
           "Wait for the run to finish or stop it; the draft is kept.";
    REQUEST_CONFLICT wire "AI.REQUEST_CONFLICT"
        => CONFLICT, Error, "the request id was already used with a different payload",
           "Use a new request id for a different message.";
    APPROVAL_STALE(id: i64) wire "AI.APPROVAL_STALE"
        => CONFLICT, Error, "approval {id} is already resolved or expired",
           "Reload the session to see the resolution.";
    DECISION_TOKEN_INVALID wire "AI.DECISION_TOKEN_INVALID"
        => FORBIDDEN, Error, "the decision token does not match the session",
           "Reload the session snapshot to get a current token.";
    NO_BACKEND(backend) wire "AI.NO_BACKEND"
        => UNAVAILABLE, Error, "no adapter is registered for the `{backend}` backend",
           "Register an adapter for the backend in daemon composition.";
    SINK_CLOSED wire "AI.SINK_CLOSED"
        => UNAVAILABLE, Error, "the event receiver was closed",
           "The run was abandoned by the service; no action is needed.";
    INVALID_CURSOR(cursor) wire "AI.INVALID_CURSOR"
        => INVALID_INPUT, Error, "cursor `{cursor}` is not a valid event sequence",
           "Use 0 or the next_cursor of a previous page.";
    NOT_BUILT(operation) wire "AI.NOT_BUILT"
        => UNAVAILABLE, Error, "`{operation}` is not implemented in this build",
           "Use a release that implements the operation.";
}
