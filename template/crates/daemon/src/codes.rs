//! Errors created at the generated daemon boundary.

sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        NOT_FOUND = "The requested item does not exist.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        INTERNAL = "An unexpected internal failure; report it with its message.",
    }
    pub enum DaemonError;

    OPS_BINDING_MISSING wire "OPS.BINDING_MISSING"
        => INTERNAL, Error, "the operation was built for API description only",
           "Register live operation bindings before serving requests.";
    SCRIPT_CONFIG wire "SCRIPT.CONFIG"
        => INTERNAL, Error, "script configuration is invalid", "Check scripts configuration in config/default.json.";
    SCRIPT_STARTUP wire "SCRIPT.STARTUP"
        => INTERNAL, Error, "script runtime could not start", "Check script runtime configuration and dependencies.";
    CRON_STARTUP(cause) wire "CRON.STARTUP"
        => UNAVAILABLE, Error, "{cause}", "Check the cron configuration and SQLite database, then restart the daemon.";
    CRON_INVALID_CRON(#[detail] expression: str) wire "CRON.INVALID_CRON"
        => INVALID_INPUT, Error, "the cron expression is invalid", "Correct the cron expression.";
    CRON_INVALID_JOB(#[detail] cause: str) wire "CRON.INVALID_JOB"
        => INVALID_INPUT, Error, "the job specification is invalid", "Correct the job kind or specification.";
    CRON_JOB_FAILED(#[detail] cause: str) wire "CRON.JOB_FAILED"
        => INTERNAL, Error, "the job failed", "Read the message for the job failure.";
    CRON_NOT_FOUND wire "CRON.NOT_FOUND"
        => NOT_FOUND, Error, "the schedule does not exist", "Use an existing schedule id.";
    CRON_STORAGE(#[detail] cause: str) wire "CRON.STORAGE"
        => INTERNAL, Error, "the schedule database operation failed", "Check the schedule database and retry.";
    CRON_LIMIT_REACHED(limit: u64) wire "CRON.LIMIT_REACHED"
        => CONFLICT, Error, "the schedule limit of {limit} has been reached", "Remove a schedule before adding another.";
    STARTUP_FAILED(code) wire "DAEMON.STARTUP_FAILED"
        => UNAVAILABLE, Error, "daemon startup failed ({code})", "Resolve the startup cause and restart the daemon.";
}
