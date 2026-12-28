use std::fmt;

use sc_error::Error as StorageError;

/// Explicit resource-management outcomes from a bounded reader lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReadLaneError {
    Saturated {
        reason: &'static str,
    },
    DeadlineExpired {
        stage: &'static str,
        budget_ms: u64,
        elapsed_ms: u64,
    },
    Unavailable {
        message: String,
    },
    Closed {
        message: String,
    },
}

impl fmt::Display for ReadLaneError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Saturated { reason } => {
                write!(formatter, "SQLite reader lane is saturated: {reason}")
            }
            Self::DeadlineExpired {
                stage,
                budget_ms,
                elapsed_ms,
            } => {
                write!(
                    formatter,
                    "SQLite reader deadline expired while {stage} (budget_ms={budget_ms} elapsed_ms={elapsed_ms})"
                )
            }
            Self::Unavailable { message } | Self::Closed { message } => {
                write!(formatter, "SQLite reader lane is unavailable: {message}")
            }
        }
    }
}

impl std::error::Error for ReadLaneError {}

impl From<ReadLaneError> for StorageError {
    fn from(error: ReadLaneError) -> Self {
        use crate::constants::*;
        let message = error.to_string();
        let (failure, code) = match &error {
            ReadLaneError::Saturated { .. } => {
                (sc_storage::codes::timeout(message), CODE_QUEUE_FULL)
            }
            ReadLaneError::DeadlineExpired { .. } => (
                sc_storage::codes::store_unavailable(message),
                CODE_DEADLINE_EXCEEDED,
            ),
            ReadLaneError::Unavailable { .. } => {
                (sc_storage::codes::store_unavailable(message), CODE_SQLITE)
            }
            ReadLaneError::Closed { .. } => {
                (sc_storage::codes::closed(message), CODE_CHANNEL_CLOSED)
            }
        };
        let recovery = match &error {
            ReadLaneError::Saturated { .. } => {
                "Retry the read when reader queue capacity is available."
            }
            ReadLaneError::DeadlineExpired { .. } => {
                "Retry the read after resolving reader contention or the slow query."
            }
            ReadLaneError::Unavailable { .. } => {
                "Inspect the reader operation or native resource failure before retrying."
            }
            ReadLaneError::Closed { .. } => "Reopen the database before submitting another read.",
        };
        crate::error::context(failure, code, recovery).with_source(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error as _;

    // REQ-DBSQ-0028, REQ-STO-0004
    #[test]
    fn only_a_saturated_reader_lane_reports_a_retryable_timeout() {
        use sc_storage::codes;
        for (lane, code, retryable) in [
            (
                ReadLaneError::Saturated {
                    reason: "queue full",
                },
                codes::TIMEOUT,
                true,
            ),
            (
                ReadLaneError::DeadlineExpired {
                    stage: "query",
                    budget_ms: 10,
                    elapsed_ms: 11,
                },
                codes::STORE_UNAVAILABLE,
                false,
            ),
            (
                ReadLaneError::Unavailable {
                    message: "worker failed".into(),
                },
                codes::STORE_UNAVAILABLE,
                false,
            ),
            (
                ReadLaneError::Closed {
                    message: "closed".into(),
                },
                codes::CLOSED,
                false,
            ),
        ] {
            let error = sc_error::Error::from(lane.clone());
            assert_eq!(error.code(), code);
            assert_eq!(
                sc_storage::StorageError::of(&error).unwrap().retryable(),
                retryable
            );
            assert_eq!(
                error.source().unwrap().downcast_ref::<ReadLaneError>(),
                Some(&lane)
            );
        }
    }
}
