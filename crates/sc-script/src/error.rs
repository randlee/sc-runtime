//! The one error enum of the crate (NFR-RUN-0009, ADR-RUN-0006).

use sc_storage::StorageError;
use std::fmt;
use std::time::Duration;

use crate::host::ConfigAccess;

/// Every failure sc-script reports, from registration through a script call.
///
/// The enum is `#[non_exhaustive]`; match with a wildcard arm. Typed access
/// failures ([`ScriptError::AccessDenied`], [`ScriptError::ConfigDenied`]) are
/// raised by the host wrapper, never by the script, so a script cannot bypass
/// them.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum ScriptError {
    /// A write was attempted during a call of a `read-only` endpoint.
    AccessDenied {
        /// The refused host operation, such as `transaction` or `config_set`.
        operation: String,
    },
    /// The endpoint's config access level does not allow the config operation.
    ConfigDenied {
        /// The config key.
        key: String,
        /// The endpoint's level.
        access: ConfigAccess,
    },
    /// Registration asked for a timeout above the caller's maximum.
    TimeoutExceedsMax {
        /// The endpoint's timeout.
        requested: Duration,
        /// The maximum the caller passed.
        max: Duration,
    },
    /// The call ran past its timeout.
    Timeout,
    /// The caller cancelled the call.
    Cancelled,
    /// The runtime has shut down.
    ShutDown,
    /// No engine is configured for the script kind of an endpoint.
    NoEngine {
        /// The script kind, `monty` or `python`.
        kind: &'static str,
    },
    /// An endpoint of this name is already registered.
    DuplicateEndpoint {
        /// The endpoint name.
        name: String,
    },
    /// A host call or registration argument is malformed.
    InvalidArgument {
        /// What is wrong.
        message: String,
    },
    /// A named store, table or query does not exist.
    NotFound {
        /// `store`, `table` or `query`.
        what: &'static str,
        /// The missing name.
        name: String,
    },
    /// The storage layer refused an operation.
    Storage(StorageError),
    /// The script failed to compile or raised an error.
    Script {
        /// The engine's message.
        message: String,
    },
    /// A script file could not be read.
    Source {
        /// The script path.
        path: String,
        /// The I/O failure.
        message: String,
    },
    /// The consumer's host failed outside storage.
    Host {
        /// The host's message.
        message: String,
    },
    /// The script's result does not decode as the endpoint's response type.
    Response {
        /// The decode failure.
        message: String,
    },
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AccessDenied { operation } => {
                write!(f, "`{operation}` is not allowed in a read-only script call")
            }
            Self::ConfigDenied { key, access } => {
                write!(
                    f,
                    "config key `{key}` is refused at config access {access:?}"
                )
            }
            Self::TimeoutExceedsMax { requested, max } => {
                write!(f, "timeout {requested:?} exceeds the maximum {max:?}")
            }
            Self::Timeout => f.write_str("script call timed out"),
            Self::Cancelled => f.write_str("script call cancelled"),
            Self::ShutDown => f.write_str("script runtime has shut down"),
            Self::NoEngine { kind } => write!(f, "no engine configured for {kind} scripts"),
            Self::DuplicateEndpoint { name } => {
                write!(f, "endpoint `{name}` is already registered")
            }
            Self::InvalidArgument { message } => write!(f, "invalid argument: {message}"),
            Self::NotFound { what, name } => write!(f, "{what} `{name}` not found"),
            Self::Storage(error) => write!(f, "storage: {error}"),
            Self::Script { message } => write!(f, "script: {message}"),
            Self::Source { path, message } => write!(f, "cannot read script {path}: {message}"),
            Self::Host { message } => write!(f, "host: {message}"),
            Self::Response { message } => write!(f, "response: {message}"),
        }
    }
}

impl std::error::Error for ScriptError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Storage(error) => Some(error),
            _ => None,
        }
    }
}

impl From<StorageError> for ScriptError {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}

impl ScriptError {
    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidArgument {
            message: message.into(),
        }
    }
}
