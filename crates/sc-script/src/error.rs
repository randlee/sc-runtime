sc_error::error_codes! {
    classes {
        INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        ARGUMENT = "An argument does not satisfy the stated input contract.",
        IO = "A filesystem operation failed at the path in details.",
    }
    /// Failures originating in script endpoint runners (REQ-SCR-0019).
    #[non_exhaustive]
    pub enum ScriptError;

    SCRIPT wire "SCRIPT.FAILED"
        => INTERNAL, Error, "script failed", "Check the script source and application objects.";
    SHUT_DOWN wire "SCRIPT.SHUT_DOWN"
        => UNAVAILABLE, Error, "script runner shut down", "Use an active runner.";
    BUSY wire "SCRIPT.BUSY"
        => UNAVAILABLE, Error, "no free script thread", "Retry when a thread is free.";
    TIMEOUT wire "SCRIPT.TIMEOUT"
        => UNAVAILABLE, Error, "script timed out", "Shorten the script or raise its timeout.";
    CANCELLED wire "SCRIPT.CANCELLED"
        => UNAVAILABLE, Error, "script cancelled", "Run the script again if still needed.";
    INVALID_INPUT wire "SCRIPT.INVALID_INPUT"
        => ARGUMENT, Error, "invalid script input", "Correct the script input or configuration.";
    SOURCE(path, message) wire "SCRIPT.SOURCE"
        => IO, Error, "cannot load {path}: {message}", "Check the script path and permissions.";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_codes_and_classes() {
        assert_eq!(ARGUMENT, sc_error::standard::ARGUMENT);
        assert_eq!(IO, sc_error::standard::IO);
        for (variant, code, class) in [
            (ScriptError::Script {}, "SCRIPT.FAILED", INTERNAL),
            (ScriptError::ShutDown {}, "SCRIPT.SHUT_DOWN", UNAVAILABLE),
            (ScriptError::Busy {}, "SCRIPT.BUSY", UNAVAILABLE),
            (ScriptError::Timeout {}, "SCRIPT.TIMEOUT", UNAVAILABLE),
            (ScriptError::Cancelled {}, "SCRIPT.CANCELLED", UNAVAILABLE),
            (
                ScriptError::InvalidInput {},
                "SCRIPT.INVALID_INPUT",
                ARGUMENT,
            ),
            (
                ScriptError::Source {
                    path: "p",
                    message: "m",
                },
                "SCRIPT.SOURCE",
                IO,
            ),
        ] {
            let error: sc_error::Error = variant.into();
            assert_eq!(error.code().wire(), code);
            assert_eq!(error.class(), class);
            assert_eq!(ScriptError::of(&error), Some(variant));
        }
    }
}

#[cfg(test)]
#[path = "../../../docs/errors/catalog.rs"]
mod catalog_docs;
