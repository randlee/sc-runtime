/// Failures shared by script endpoint runners.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub enum ScriptError {
    #[error("script timed out")]
    Timeout,
    #[error("script cancelled")]
    Cancelled,
    #[error("script runner shut down")]
    ShutDown,
    #[error("no free script thread")]
    Busy,
    #[error("cannot load {path}: {message}")]
    Source { path: String, message: String },
    #[error("script failed: {message}")]
    Script { message: String },
}
