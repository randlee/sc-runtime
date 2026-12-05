//! Typed failed-run fields and the legacy stored-text boundary.

use crate::RunOutcome;
use crate::constants::*;

/// Borrowed fields of a failed run, without parsing diagnostic strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunFailureParts<'a> {
    /// Stable framework token, when present.
    pub code: Option<&'a str>,
    /// Human detail without the stop-check prefix, code or fixed recovery.
    pub message: &'a str,
    /// Fixed operator recovery, when present.
    pub recovery: Option<&'a str>,
}

impl RunOutcome {
    #[cfg(feature = "async")]
    pub(crate) fn with_stop_check(mut self) -> Self {
        if let Self::Failed { message, .. } = &mut self {
            message.insert_str(0, "stop check: ");
        }
        self
    }

    /// Borrows the fields of [`RunOutcome::Failed`].
    #[must_use]
    pub fn failure_parts(&self) -> Option<RunFailureParts<'_>> {
        match self {
            Self::Failed {
                code,
                message,
                recovery,
            } => Some(RunFailureParts {
                code: *code,
                message: phase_message(*code, message).1,
                recovery: *recovery,
            }),
            _ => None,
        }
    }
}

// Uncoded failures render verbatim; their view retains the legacy prefix omission.
fn phase_message<'a>(code: Option<&str>, message: &'a str) -> (&'static str, &'a str) {
    if matches!(code, None | Some(CODE_HOST_REPLY | CODE_HOOK_FAILED))
        && let Some(body) = message.strip_prefix("stop check: ")
    {
        return ("stop check: ", body);
    }
    ("", message)
}

/// The one renderer for legacy failure detail, shared by storage and events.
pub(crate) fn detail(code: Option<&str>, message: &str, recovery: Option<&str>) -> String {
    let (prefix, message) = phase_message(code, message);
    let mut text = String::from(prefix);
    if let Some(code) = code {
        text.push_str(code);
        text.push_str(": ");
    }
    text.push_str(message);
    if let Some(recovery) = recovery {
        text.push_str("; ");
        text.push_str(recovery);
    }
    text
}

#[cfg(feature = "async")]
pub(crate) mod environment {
    pub(crate) const PROCESS_INVALID: (&str, &str) = (
        "ENV_PROCESS_INVALID",
        "Restart the daemon with a bounded UTF-8 value or remove the name from the allowlist.",
    );
    pub(crate) const FILE_INVALID: (&str, &str) = (
        "ENV_FILE_INVALID",
        "Fix the bounded data-file syntax. Shell expansion is not supported.",
    );
    pub(crate) const FILE_MISSING: (&str, &str) = (
        "ENV_FILE_MISSING",
        "Restore the absolute file or mark the source optional.",
    );
    pub(crate) const FILE_DENIED: (&str, &str) = (
        "ENV_FILE_DENIED",
        "Authorize the canonical file/root or remove the schedule source.",
    );
    pub(crate) const REFERENCE: (&str, &str) = (
        "ENV_REFERENCE",
        "Configure the daemon resolver and restore the referenced value.",
    );
    pub(crate) const SNAPSHOT_LIMIT: (&str, &str) = (
        "ENV_SNAPSHOT_LIMIT",
        "Remove variables or reduce values before retrying.",
    );
    pub(crate) const ALL: [(&str, &str); 6] = [
        PROCESS_INVALID,
        FILE_INVALID,
        FILE_MISSING,
        FILE_DENIED,
        REFERENCE,
        SNAPSHOT_LIMIT,
    ];
}

// These spellings remain readable even if the current build disables Monty.
#[cfg(feature = "async")]
const STORED_CODES: &[&str] = &[
    CODE_BAD_EXPRESSION,
    CODE_INVALID_SPEC,
    CODE_ALREADY_ACTIVE,
    CODE_NOT_FOUND,
    CODE_HOOK_FAILED,
    CODE_STORE_FAILED,
    CODE_FENCED,
    CODE_HOST_DENIED,
    CODE_HOST_CALL_FAILED,
    CODE_HOST_SPAWN,
    CODE_HOST_OUTPUT,
    CODE_HOST_TIMEOUT,
    CODE_HOST_UNDEFINED,
    CODE_HOST_OS,
    CODE_HOST_RAISED,
    CODE_HOST_REPLY,
    CODE_FEED_TASK,
    CODE_FEED_JOIN_FAILED,
    CODE_DUE_JOIN_FAILED,
    CODE_MONTY_RESOLVE,
    CODE_MONTY_TICK,
    CODE_RUN_TASK,
    CODE_TARGET_RESOLVE,
    CODE_JOB_JOIN,
    CODE_COMPOSE_NOT_FOUND,
];
#[cfg(feature = "async")]
const STORED_RECOVERIES: &[&str] = &[
    STOP_REPLY_RECOVERY,
    DENY_RECOVERY,
    FEED_TASK_RECOVERY,
    DUE_JOIN_RECOVERY,
    MONTY_TICK_RECOVERY,
    RUN_TASK_RECOVERY,
    TARGET_RESOLVE_RECOVERY,
    JOB_JOIN_RECOVERY,
    FEED_JOIN_RECOVERY,
    HOOK_START_RECOVERY,
    HOST_CALL_RECOVERY,
    HOST_SPAWN_RECOVERY,
    HOST_OUTPUT_RECOVERY,
    HOST_TIMEOUT_RECOVERY,
    LEGACY_REPLY_RECOVERY,
    LEGACY_COMPOSE_RECOVERY,
];

/// Decode once at the storage boundary; unknown historical details stay opaque.
#[cfg(feature = "async")]
pub(crate) fn from_stored(text: &str) -> RunOutcome {
    let (prefix, body) = text
        .strip_prefix("stop check: ")
        .map_or(("", text), |body| ("stop check: ", body));
    let parsed = body.split_once(": ").and_then(|(code, message)| {
        let code = STORED_CODES
            .iter()
            .copied()
            .chain(environment::ALL.iter().map(|(code, _)| *code))
            .find(|known| *known == code)?;
        let recovery = STORED_RECOVERIES
            .iter()
            .copied()
            .chain(environment::ALL.iter().map(|(_, recovery)| *recovery))
            .filter(|recovery| {
                message
                    .strip_suffix(recovery)
                    .is_some_and(|head| head.ends_with("; "))
            })
            .max_by_key(|recovery| recovery.len());
        let message = recovery.map_or(message, |recovery| {
            &message[..message.len() - recovery.len() - 2]
        });
        Some((code, format!("{prefix}{message}"), recovery))
    });
    if let Some((code, message, recovery)) = parsed
        && detail(Some(code), &message, recovery) == text
    {
        return RunOutcome::Failed {
            code: Some(code),
            message,
            recovery,
        };
    }
    RunOutcome::Failed {
        code: None,
        message: text.to_owned(),
        recovery: None,
    }
}

#[cfg(all(test, feature = "async"))]
mod tests {
    use super::*;

    #[test]
    fn borrows_compose_failure_with_recovery() {
        let outcome = RunOutcome::Failed {
            code: Some("COMPOSE_NOT_FOUND"),
            message: "tick: compose program not found: sc-compose".into(),
            recovery: Some("Install `sc-compose` on PATH."),
        };
        let parts = outcome.failure_parts().expect("failed");
        assert_eq!(parts.code, Some("COMPOSE_NOT_FOUND"));
        assert!(parts.message.contains("compose program not found"));
        assert!(parts.recovery.is_some());
    }

    #[test]
    fn borrows_stop_check_host_reply() {
        let outcome = RunOutcome::Failed {
            code: Some("HOST_REPLY"),
            message: "stop check: reply is not JSON: boom".into(),
            recovery: Some("Fix hook source."),
        };
        let parts = outcome.failure_parts().expect("failed");
        assert_eq!(parts.code, Some("HOST_REPLY"));
        assert!(parts.message.contains("reply is not JSON"));
    }

    #[test]
    fn unstructured_failure_fields_stay_opaque() {
        let outcome = RunOutcome::Failed {
            code: None,
            message: "job panicked: boom".into(),
            recovery: None,
        };
        let parts = outcome.failure_parts().expect("failed");
        assert_eq!(parts.code, None);
        assert_eq!(parts.message, "job panicked: boom");
    }

    #[test]
    fn stored_failure_bytes_round_trip_known_and_opaque_details() {
        let stop = format!(
            "failed: stop check: HOST_REPLY: reply is not JSON: boom; {}",
            crate::constants::STOP_REPLY_RECOVERY
        );
        for text in [
            "failed: boom",
            "failed: ",
            "failed: JOB_JOIN_FAILED: boom; fix the job panic and retry",
            "failed: JOB_JOIN_FAILED: stop check: boom; fix the job panic and retry",
            "failed: HOST_RAISED: stop check: boom",
            "failed: stop check: HOST_RAISED: historical unusual layout",
            "failed: HOST_REPLY: stop check: historical ambiguous body",
            "failed: stop check: stop check: opaque; tail",
            "failed: \n \t",
            "failed: UNKNOWN_HISTORICAL_CODE: message; custom recovery",
            "failed: HOST_UNDEFINED: tick: undefined name `custom`; Fix hook source; `custom` is not defined.",
            stop.as_str(),
        ] {
            let outcome = RunOutcome::from_stored(text).expect("stored failure");
            assert_eq!(outcome.to_string(), text);
        }
    }

    #[test]
    fn failure_parts_borrows_fields_without_classifying_message() {
        let outcome = RunOutcome::Failed {
            code: None,
            message: "HOST_REPLY: application prose; custom hint".into(),
            recovery: None,
        };
        let parts = outcome.failure_parts().expect("failed");
        assert_eq!(parts.code, None);
        assert_eq!(parts.message, "HOST_REPLY: application prose; custom hint");
        assert_eq!(parts.recovery, None);
    }

    #[test]
    fn known_fields_round_trip_with_full_semicolon_recovery_in_every_build() {
        for outcome in [
            RunOutcome::Failed {
                code: Some(CODE_RUN_TASK),
                message: "job panicked or was cancelled: boom".into(),
                recovery: Some(RUN_TASK_RECOVERY),
            },
            RunOutcome::Failed {
                code: Some(CODE_HOST_REPLY),
                message: "stop check: bad reply: action; detail".into(),
                recovery: Some(STOP_REPLY_RECOVERY),
            },
            RunOutcome::Failed {
                code: Some(CODE_HOST_UNDEFINED),
                message: "tick: undefined name `custom`; Fix hook source; `custom` is not defined."
                    .into(),
                recovery: None,
            },
        ] {
            let text = outcome.to_string();
            assert_eq!(RunOutcome::from_stored(&text), Some(outcome));
        }
    }

    #[test]
    fn unknown_code_round_trips_bytes_as_opaque_historical_text() {
        let outcome = RunOutcome::Failed {
            code: Some("APP_CUSTOM"),
            message: "stop check: own detail".into(),
            recovery: Some("own hint"),
        };
        let text = outcome.to_string();
        assert_eq!(text, "failed: APP_CUSTOM: stop check: own detail; own hint");
        let decoded = RunOutcome::from_stored(&text).expect("historical failure");
        assert_eq!(
            decoded,
            RunOutcome::Failed {
                code: None,
                message: "APP_CUSTOM: stop check: own detail; own hint".into(),
                recovery: None
            }
        );
        assert_eq!(decoded.to_string(), text);
    }

    #[test]
    fn fresh_driver_failures_keep_stop_check_prose_after_the_code() {
        let outcome =
            crate::worker::failed_outcome(CODE_JOB_JOIN, "stop check: boom", JOB_JOIN_RECOVERY);
        assert_eq!(
            outcome.to_string(),
            "failed: JOB_JOIN_FAILED: stop check: boom; fix the job panic and retry"
        );
        assert_eq!(outcome.failure_parts().unwrap().message, "stop check: boom");
        let monty = RunOutcome::Failed {
            code: Some(CODE_HOST_RAISED),
            message: "stop check: boom".into(),
            recovery: None,
        };
        assert_eq!(monty.to_string(), "failed: HOST_RAISED: stop check: boom");
        assert_eq!(monty.failure_parts().unwrap().message, "stop check: boom");
    }
}
