use std::fmt;

use sc_storage::compat::StorageError;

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
        use sc_storage::compat::StorageErrorKind as K;
        let (kind, code) = match &error {
            ReadLaneError::Saturated { .. } => (K::Timeout, CODE_QUEUE_FULL),
            ReadLaneError::DeadlineExpired { .. } => (K::Timeout, CODE_DEADLINE_EXCEEDED),
            ReadLaneError::Unavailable { .. } => (K::Unavailable, CODE_SQLITE),
            ReadLaneError::Closed { .. } => (K::Closed, CODE_CHANNEL_CLOSED),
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
        sc_storage::compat::new(
            kind,
            code,
            error.to_string(),
            code == CODE_QUEUE_FULL,
            recovery,
        )
        .with_source(error)
    }
}
