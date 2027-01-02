//! Errors created by the generated CLI.

sc_error::error_codes! {
    classes {
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
    }
    pub enum CliError;


    DAEMON_EXEC_FAILED wire "DAEMON.EXEC_FAILED"
        => UNAVAILABLE, Error, "the daemon binary could not be started",
           "Build the sibling daemon binary and run daemon start again.";
}
