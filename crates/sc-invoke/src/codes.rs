//! Structured invocation error codes. [REQ-INV-0010, D45]

sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
    }
    pub enum InvokeError;

    INVALID_SPEC(detail) wire "INVOKE.INVALID_SPEC"
        => INVALID_INPUT, Error, "invalid job spec: {detail}", "Correct the job spec.";
    UNKNOWN_KIND(kind) wire "INVOKE.UNKNOWN_KIND"
        => INVALID_INPUT, Error, "no invoker is registered for kind `{kind}`",
           "Register an invoker for the kind or use a registered kind.";
    DUPLICATE_KIND(kind) wire "INVOKE.DUPLICATE_KIND"
        => CONFLICT, Error, "an invoker for kind `{kind}` is already registered",
           "Register each kind once.";
    SPAWN_FAILED(detail) wire "INVOKE.SPAWN_FAILED"
        => UNAVAILABLE, Error, "the process could not be started: {detail}",
           "Check the program path and permissions.";
    EXITED(#[detail] code: i64, stderr) wire "INVOKE.EXITED"
        => INTERNAL, Error, "{stderr}", "Read the message for the child's error output.";
    KILLED(stderr) wire "INVOKE.KILLED"
        => UNAVAILABLE, Error, "{stderr}", "Run the job again if it is still needed.";
    BAD_OUTPUT(item: usize, detail) wire "INVOKE.BAD_OUTPUT"
        => INTERNAL, Error, "output line {item} is not usable: {detail}",
           "Write one JSON object per standard output line, within MAX_OUTPUT_BYTES.";
    PANICKED(detail) wire "INVOKE.PANICKED"
        => INTERNAL, Error, "script panicked: {detail}", "Report the failure with its message.";
    TIMED_OUT(detail) wire "INVOKE.TIMED_OUT"
        => UNAVAILABLE, Error, "{detail}", "Raise the timeout or shorten the job.";
    CANCELLED(detail) wire "INVOKE.CANCELLED"
        => UNAVAILABLE, Error, "{detail}", "Run the job again if it is still needed.";
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exits() -> Result<(), sc_error::Error> {
        Err(InvokeError::Exited {
            code: 3,
            stderr: "bad",
        })?;
        Ok(())
    }

    #[test]
    fn exited_carries_the_exit_code_as_a_detail_and_round_trips() {
        let err = exits().unwrap_err();
        assert_eq!(err.code(), EXITED);
        assert!(CATALOG.errors.iter().any(|entry| entry.code == EXITED));
        assert_eq!(err.message(), "bad");
        assert_eq!(err.class(), INTERNAL);
        let doc: serde_json::Value = serde_json::from_str(&err.to_json()).unwrap();
        assert_eq!(doc["code"], "INVOKE.EXITED");
        assert_eq!(doc["details"]["code"], 3);
        assert!(doc["details"].get("stderr").is_none());
        assert_eq!(
            InvokeError::of(&err),
            Some(InvokeError::Exited {
                code: 3,
                stderr: "bad"
            })
        );
    }

    #[test]
    fn killed_is_its_own_row_without_a_code_detail() {
        let err = killed("signal 9");
        assert_eq!(err.code(), KILLED);
        assert_ne!(err.code(), EXITED);
        assert_eq!(err.code().wire(), "INVOKE.KILLED");
        assert_eq!(err.class(), UNAVAILABLE);
        let doc: serde_json::Value = serde_json::from_str(&err.to_json()).unwrap();
        assert!(doc["details"].get("code").is_none());
        assert_eq!(
            InvokeError::of(&err),
            Some(InvokeError::Killed { stderr: "signal 9" })
        );
        // Exited and Killed never decode as each other.
        assert!(matches!(
            InvokeError::of(&exited(0, "")),
            Some(InvokeError::Exited { code: 0, .. })
        ));
    }

    #[test]
    fn extreme_exit_code_survives_as_i64() {
        let err = exited(i64::MIN, "x");
        assert!(matches!(
            InvokeError::of(&err),
            Some(InvokeError::Exited { code: i64::MIN, .. })
        ));
    }
}
