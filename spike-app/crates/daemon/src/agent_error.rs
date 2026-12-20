//! Stable agent-facing process failures and shutdown result precedence.

/// Formats a secret-free cause with its stable code and recovery.
#[must_use]
pub fn format_agent_error(code: &str, cause: impl std::fmt::Display, recovery: &str) -> String {
    api_types::agent_line(code, cause, recovery)
}

/// Formats runtime fields once, retaining the library's actionable recovery.
#[must_use]
pub fn runtime_error(error: &sc_runtime::RuntimeError) -> String {
    let cause = match error.cause() {
        Some(cause) => format!("{}: {cause}", error.message()),
        None => error.message().to_owned(),
    };
    format_agent_error(error.code(), cause, error.remediation())
}

/// Formats transport facts without embedding its Display code or recovery.
#[must_use]
pub fn transport_error(error: &sc_transport::TransportError) -> String {
    let cause = if error.subject().is_empty() {
        error.detail()
    } else {
        error.fact_text()
    };
    format_agent_error(error.code(), cause, error.recovery())
}

/// Preserves an operation failure and reports a logger shutdown failure second.
///
/// The caller has already drained and dropped runtime and scheduler consumers.
/// `shutdown` is the result of consuming the observability owner.
///
/// # Errors
/// Returns the operation failure, or shutdown failure if the operation succeeded.
pub fn finish(
    primary: Result<(), String>,
    shutdown: Result<(), crate::observability::ObservabilityShutdown>,
) -> Result<(), String> {
    let shutdown = shutdown.map_err(|cause| {
        format_agent_error(
            "DAEMON.OBSERVABILITY_SHUTDOWN",
            cause,
            "inspect sink health and retry shutdown",
        )
    });
    match (primary, shutdown) {
        (Err(primary), Err(secondary)) => {
            eprintln!("{secondary}");
            Err(primary)
        }
        (Err(primary), Ok(())) => Err(primary),
        (Ok(()), shutdown) => shutdown,
    }
}

#[cfg(test)]
mod tests {
    use super::{finish, format_agent_error};
    use crate::observability::ObservabilityShutdown;

    fn shutdown_failure() -> ObservabilityShutdown {
        ObservabilityShutdown("sink drain failed".to_owned())
    }

    #[test]
    fn structured_runtime_and_transport_errors_keep_exact_library_recovery() {
        let error = sc_runtime::RuntimeError::stores_failed(
            "STORE.OPEN",
            "opening application stores failed",
            "repair the database path",
            Some("permission denied".to_owned()),
        );
        assert_eq!(
            super::runtime_error(&error),
            "STORE.OPEN opening application stores failed: permission denied — repair the database path"
        );
        let error = sc_runtime::RuntimeError::stores_failed(
            "STORE.OPEN",
            "opening stores failed",
            "repair stores",
            None,
        );
        assert_eq!(
            super::runtime_error(&error),
            "STORE.OPEN opening stores failed — repair stores"
        );
        let error = "invalid-endpoint"
            .parse::<sc_transport::Endpoint>()
            .expect_err("endpoint rejected");
        assert_eq!(
            super::transport_error(&error),
            "TRANSPORT.INVALID_ENDPOINT invalid-endpoint: endpoint must start with uds: or tcp: — Use uds:<path> or tcp:<socket-addr>."
        );
    }

    #[test]
    fn empty_transport_subjects_omit_the_separator_in_agent_text() {
        let cases = [
            (
                sc_transport::AppName::new("").unwrap_err(),
                "APP.INVALID_NAME name is empty; use 1..=64 bytes of ASCII letters, digits, '-' or '_' — Use 1 to 64 bytes of ASCII letters, digits, '-', and '_'.",
            ),
            (
                "".parse::<sc_transport::Endpoint>().unwrap_err(),
                "TRANSPORT.INVALID_ENDPOINT endpoint text is empty — Use uds:<path> or tcp:<socket-addr>.",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(super::transport_error(&error), expected);
        }
    }

    #[test]
    fn operation_remains_primary_and_shutdown_only_fails_success() {
        let primary = format_agent_error(
            "RUNTIME.BIND_FAILED",
            "endpoint occupied",
            "read the cause and retry",
        );
        assert_eq!(finish(Err(primary.clone()), Ok(())), Err(primary.clone()));
        assert_eq!(
            finish(Err(primary.clone()), Err(shutdown_failure())),
            Err(primary)
        );
        let error =
            finish(Ok(()), Err(shutdown_failure())).expect_err("shutdown must fail process");
        assert!(error.starts_with("DAEMON.OBSERVABILITY_SHUTDOWN "));
        assert!(error.contains("sink drain failed"));
        assert!(error.ends_with(" — inspect sink health and retry shutdown"));
        assert_eq!(finish(Ok(()), Ok(())), Ok(()));
    }
}
