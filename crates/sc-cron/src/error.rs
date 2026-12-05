//! The crate's one error type, with stable codes and preserved causes.
//!
//! A caller needs to know whether its request was wrong (a bad expression
//! or spec, or a name already running), whether storage failed and whether
//! retrying can help, or whether it acted on a stale generation.
//! [`CronError::code`] gives a stable string for each case, and
//! [`CronError::recovery`] says what to do. A store failure keeps its
//! underlying error as [`std::error::Error::source`] and is classified by
//! [`StoreErrorKind`], so a busy database can be told from a corrupt one
//! (ADR-CRON-0001).

use std::error::Error;
use std::fmt;
use std::sync::Arc;

use crate::{Generation, ScheduleId, ScheduleName};

#[cfg(feature = "async")]
pub(crate) fn deadline_exceeded() -> CronError {
    StoreError::new(
        StoreErrorKind::DeadlineExceeded,
        "operation_deadline_exceeded",
    )
    .into()
}

/// Every failure the scheduler and its stores report.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum CronError {
    /// The cron expression does not parse or has no future occurrence.
    BadExpression(String),
    /// A schedule field other than the expression is invalid or over a limit.
    InvalidSpec(String),
    /// A schedule with this name is already active.
    AlreadyActive(ScheduleName),
    /// No active schedule has this name.
    NotFound(ScheduleName),
    /// The hook could not be started (feature off, compile error, missing entrypoints).
    HookFailed(String),
    /// The schedule store failed.
    Store(StoreError),
    /// `(id, generation)` no longer names the active schedule.
    Fenced {
        /// The schedule the caller named.
        id: ScheduleId,
        /// The stale generation the caller named.
        generation: Generation,
    },
}

impl CronError {
    /// Returns the stable machine-readable code for this error.
    ///
    /// One of `BAD_EXPRESSION`, `INVALID_SPEC`, `ALREADY_ACTIVE`, `NOT_FOUND`,
    /// `HOOK_FAILED`, `STORE_FAILED`, `FENCED` (ADR-RUN-0013 point 6).
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::BadExpression(_) => crate::constants::CODE_BAD_EXPRESSION,
            Self::InvalidSpec(_) => crate::constants::CODE_INVALID_SPEC,
            Self::AlreadyActive(_) => crate::constants::CODE_ALREADY_ACTIVE,
            Self::NotFound(_) => crate::constants::CODE_NOT_FOUND,
            Self::HookFailed(_) => crate::constants::CODE_HOOK_FAILED,
            Self::Store(_) => crate::constants::CODE_STORE_FAILED,
            Self::Fenced { .. } => crate::constants::CODE_FENCED,
        }
    }

    /// Returns a value-free message suitable for public diagnostics.
    ///
    /// Store messages include typed persistence facts, never provider prose.
    #[must_use]
    pub fn public_message(&self) -> String {
        match self {
            Self::BadExpression(_) => "invalid cron expression".to_owned(),
            Self::InvalidSpec(_) => "invalid cron specification".to_owned(),
            Self::AlreadyActive(_) => "cron schedule is already active".to_owned(),
            Self::NotFound(_) => "cron schedule was not found".to_owned(),
            Self::HookFailed(_) => "cron hook failed".to_owned(),
            Self::Fenced { .. } => "cron schedule generation is stale".to_owned(),
            Self::Store(error) => {
                #[cfg(feature = "async")]
                {
                    let mut message =
                        format!("cron store operation failed ({})", error.kind().as_str());
                    if let Some(outcome) = error.transaction_outcome() {
                        // Typed enum/bool facts only; never the provider context or source.
                        message.push_str(&format!("; {outcome:?}"));
                    }
                    message
                }
                #[cfg(not(feature = "async"))]
                {
                    format!("cron store operation failed ({})", error.kind().as_str())
                }
            }
        }
    }

    /// Typed code and display message, for a stored [`crate::RunOutcome::Failed`].
    #[cfg(feature = "async")]
    pub(crate) fn recorded(&self) -> crate::RunOutcome {
        crate::RunOutcome::Failed {
            code: Some(self.code()),
            message: self.to_string(),
            recovery: None,
        }
    }

    /// Returns what a caller can do about this error.
    #[must_use]
    pub fn recovery(&self) -> &'static str {
        match self {
            Self::BadExpression(_) => {
                "use 5 fields (minute first), 6 or 7 fields (seconds first) or @hourly..@yearly, \
                 with a future occurrence"
            }
            Self::InvalidSpec(_) => {
                "correct the named field; if the detail names the schedule row limit, stop or delete a schedule to free a row, or raise ScheduleLimits at store open or in app config"
            }
            Self::AlreadyActive(_) => "stop the active schedule first, or choose another name",
            Self::NotFound(_) => "start a schedule with this name or pick an active one",
            Self::HookFailed(_) => {
                "fix the hook source, enable feature monty, or use another target"
            }
            Self::Store(error) => error.recovery(),
            Self::Fenced { .. } => "re-read the schedule and act on its current generation",
        }
    }
}

impl fmt::Display for CronError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadExpression(message) => write!(f, "invalid cron expression: {message}"),
            Self::InvalidSpec(message) => write!(f, "invalid schedule: {message}"),
            Self::AlreadyActive(name) => write!(f, "schedule {name} is already active"),
            Self::NotFound(name) => write!(f, "no active schedule is named {name}"),
            Self::HookFailed(message) => write!(f, "hook could not run: {message}"),
            Self::Store(error) => write!(f, "schedule store failed: {error}"),
            Self::Fenced { id, generation } => write!(
                f,
                "schedule {id} generation {generation} is no longer the active schedule"
            ),
        }
    }
}

impl Error for CronError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Store(error) => Some(error),
            _ => None,
        }
    }
}

impl From<StoreError> for CronError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// What kind of store failure happened, so a caller can decide to retry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum StoreErrorKind {
    /// Another connection holds the lock; retrying later can succeed.
    Busy,
    /// Stored data is malformed or the file is not a database.
    Corrupt,
    /// The file holds an unknown schema version, or tables that are not sc-cron's.
    SchemaMismatch,
    /// The file cannot be opened, read or written (I/O, permissions, full disk).
    Unavailable,
    /// The finite command intake is full; admitted work retains its permits.
    CapacityExhausted,
    /// The live scope was explicitly cancelled.
    Cancelled,
    /// The real operation cutoff elapsed, possibly after commit admission.
    DeadlineExceeded,
    /// Persistence could not be established; mutation replay is unsafe.
    Indeterminate,
    /// Any other failure.
    Other,
}

impl StoreErrorKind {
    /// Returns the stable lower-case name of this kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::Corrupt => "corrupt",
            Self::SchemaMismatch => "schema_mismatch",
            Self::Unavailable => "unavailable",
            Self::CapacityExhausted => "capacity_exhausted",
            Self::Cancelled => "cancelled",
            Self::DeadlineExceeded => "deadline_exceeded",
            Self::Indeterminate => "indeterminate",
            Self::Other => "other",
        }
    }

    /// Returns what a caller can do about this kind of failure.
    #[must_use]
    pub const fn recovery(self) -> &'static str {
        match self {
            Self::Busy => "retry later; another connection holds the database lock",
            Self::Corrupt => "repair or remove the named row, or restore the database file",
            Self::SchemaMismatch => {
                "recreate an incompatible development schedule database using the first-release schema; preserve or export needed data first"
            }
            Self::Unavailable => "check the database path, permissions and free disk space",
            Self::CapacityExhausted => {
                "wait for owned work to finish before submitting a new command; do not replay admitted mutations"
            }
            Self::Cancelled => "operation cancelled; reconcile admitted mutations before retrying",
            Self::DeadlineExceeded => {
                "deadline exceeded; reconcile admitted mutations before retrying"
            }
            Self::Indeterminate => {
                "reconcile persistence through a separately authorized operation; never replay automatically"
            }
            Self::Other => "see the source error",
        }
    }
}

impl fmt::Display for StoreErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Internal operation causes retain their stable context IDs only for reporting.
#[cfg(feature = "async")]
#[derive(Clone, Copy)]
pub(crate) enum StoreErrorReason {
    CommandCapacityExhausted,
    Stopping,
    ContextUnsupported,
    QueryUnsupported,
    #[cfg(feature = "blocking")]
    ContextNested,
    WorkerAlreadyRunning,
    WorkerRuntimeUnavailable,
    CompletionOwnerRequired,
    StorageConflict,
    #[cfg(feature = "blocking")]
    CallbackFailed,
}

#[cfg(feature = "async")]
impl StoreErrorReason {
    const fn context(self) -> &'static str {
        match self {
            Self::CommandCapacityExhausted => "command_capacity_exhausted",
            Self::Stopping => "operation_stopping",
            Self::ContextUnsupported => "operation_context_unsupported",
            Self::QueryUnsupported => "schedule_query_unsupported",
            #[cfg(feature = "blocking")]
            Self::ContextNested => "operation_context_nested",
            Self::WorkerAlreadyRunning => "worker_already_running",
            Self::WorkerRuntimeUnavailable => "worker_runtime_unavailable",
            Self::CompletionOwnerRequired => "operation_completion_owner_required",
            Self::StorageConflict => "storage_conflict",
            #[cfg(feature = "blocking")]
            Self::CallbackFailed => "operation_callback_failed",
        }
    }

    const fn recovery(self) -> &'static str {
        match self {
            Self::CommandCapacityExhausted => StoreErrorKind::CapacityExhausted.recovery(),
            Self::Stopping => {
                "use a new lifecycle after the current owner physically joins; do not replay admitted mutations"
            }
            Self::ContextUnsupported | Self::QueryUnsupported => {
                "use the caller-owned legacy path or a provider implementing the cooperative contract"
            }
            #[cfg(feature = "blocking")]
            Self::ContextNested => {
                "end the current store scope before entering another scope on this thread"
            }
            Self::WorkerAlreadyRunning => {
                "reuse the active worker control or physically join it before starting another worker"
            }
            Self::WorkerRuntimeUnavailable => {
                "create cooperative lifecycle control inside the owning Tokio runtime"
            }
            Self::CompletionOwnerRequired => {
                "stop and physically join application-owned work before acknowledging completion; framework workers require their WorkerHandle join"
            }
            Self::StorageConflict => {
                "inspect the source error's retryable flag and recovery guidance; reconcile admitted mutations before retrying"
            }
            #[cfg(feature = "blocking")]
            Self::CallbackFailed => StoreErrorKind::Unavailable.recovery(),
        }
    }
}

/// A classified store failure with its context and underlying cause.
///
/// Store implementations outside this crate build one with
/// [`StoreError::new`] and [`StoreError::with_source`].
#[derive(Clone)]
pub struct StoreError {
    kind: StoreErrorKind,
    #[cfg(feature = "async")]
    reason: Option<StoreErrorReason>,
    context: String,
    source: Option<Arc<dyn Error + Send + Sync>>,
    #[cfg(feature = "async")]
    outcome: Option<crate::TransactionOutcome>,
}

impl StoreError {
    /// Creates a failure of `kind`; `context` names the operation and row.
    #[must_use]
    pub fn new(kind: StoreErrorKind, context: impl Into<String>) -> Self {
        Self {
            kind,
            #[cfg(feature = "async")]
            reason: None,
            context: context.into(),
            source: None,
            #[cfg(feature = "async")]
            outcome: None,
        }
    }

    #[cfg(feature = "async")]
    pub(crate) fn for_reason(kind: StoreErrorKind, reason: StoreErrorReason) -> Self {
        Self {
            reason: Some(reason),
            ..Self::new(kind, reason.context())
        }
    }

    /// Recovery guidance for the structured operation reason or store kind.
    #[must_use]
    pub fn recovery(&self) -> &'static str {
        #[cfg(feature = "async")]
        {
            self.reason
                .map_or_else(|| self.kind.recovery(), StoreErrorReason::recovery)
        }
        #[cfg(not(feature = "async"))]
        {
            self.kind.recovery()
        }
    }

    /// Attaches the underlying error, reported by [`Error::source`].
    #[must_use]
    pub fn with_source(mut self, source: impl Error + Send + Sync + 'static) -> Self {
        self.source = Some(Arc::new(source));
        self
    }

    /// Attaches observed physical transaction evidence.
    #[must_use]
    #[cfg(feature = "async")]
    pub fn with_transaction_outcome(mut self, outcome: crate::TransactionOutcome) -> Self {
        self.outcome = Some(outcome);
        self
    }

    /// Returns actual physical transaction evidence, when available.
    #[must_use]
    #[cfg(feature = "async")]
    pub const fn transaction_outcome(&self) -> Option<&crate::TransactionOutcome> {
        self.outcome.as_ref()
    }

    /// Returns the failure kind.
    #[must_use]
    pub const fn kind(&self) -> StoreErrorKind {
        self.kind
    }

    /// Returns the operation and row the failure concerns.
    #[must_use]
    pub fn context(&self) -> &str {
        &self.context
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.context, self.kind)?;
        let no_reason = {
            #[cfg(feature = "async")]
            {
                self.reason.is_none()
            }
            #[cfg(not(feature = "async"))]
            {
                true
            }
        };
        #[cfg(feature = "async")]
        let has_outcome = self.outcome.is_some();
        #[cfg(not(feature = "async"))]
        let has_outcome = false;
        if !has_outcome
            && no_reason
            && !matches!(
                self.kind,
                StoreErrorKind::CapacityExhausted
                    | StoreErrorKind::Cancelled
                    | StoreErrorKind::DeadlineExceeded
                    | StoreErrorKind::Indeterminate
            )
            && let Some(source) = &self.source
        {
            write!(f, ": {source}")?;
        }
        Ok(())
    }
}

impl Error for StoreError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source
            .as_deref()
            .map(|source| source as &(dyn Error + 'static))
    }
}

impl fmt::Debug for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoreError")
            .field("kind", &self.kind)
            .field("has_source", &self.source.is_some())
            .field("outcome", &{
                #[cfg(feature = "async")]
                {
                    &self.outcome
                }
                #[cfg(not(feature = "async"))]
                {
                    &None::<()>
                }
            })
            .finish_non_exhaustive()
    }
}

#[cfg(all(test, feature = "async"))]
mod tests {
    use super::*;

    #[test]
    fn public_messages_hide_input_and_preserve_typed_persistence_facts() {
        let name = ScheduleName::new("PRIVATE_NAME").unwrap();
        let cases = [
            (
                CronError::BadExpression("PRIVATE_SOURCE".into()),
                "invalid cron expression",
            ),
            (
                CronError::InvalidSpec("PRIVATE_PAYLOAD".into()),
                "invalid cron specification",
            ),
            (
                CronError::AlreadyActive(name.clone()),
                "cron schedule is already active",
            ),
            (CronError::NotFound(name), "cron schedule was not found"),
            (
                CronError::HookFailed("PRIVATE_ENVIRONMENT".into()),
                "cron hook failed",
            ),
            (
                CronError::Fenced {
                    id: ScheduleId::new(123),
                    generation: Generation::FIRST,
                },
                "cron schedule generation is stale",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.public_message(), expected);
        }
        let store = StoreError::new(StoreErrorKind::Indeterminate, "PRIVATE_CONTEXT")
            .with_source(std::io::Error::other("PRIVATE_PROVIDER"));
        let error = CronError::Store(store.clone());
        assert_eq!(
            error.public_message(),
            "cron store operation failed (indeterminate)"
        );
        let outcome = crate::TransactionOutcome {
            admission: crate::CommitAdmission::Admitted,
            persistence: crate::PersistenceOutcome::Committed,
            completed_after_cutoff: true,
        };
        let message = CronError::Store(store.with_transaction_outcome(outcome)).public_message();
        assert!(message.starts_with("cron store operation failed (indeterminate); "));
        assert!(message.contains("admission: Admitted"));
        assert!(message.contains("persistence: Committed"));
        assert!(message.contains("completed_after_cutoff: true"));
        assert!(!message.contains("PRIVATE_"));
    }

    #[test]
    fn wire_error_ids_match_the_pre_change_list_and_have_recovery_text() {
        let name = ScheduleName::new("sync").expect("name");
        let cases = [
            (CronError::BadExpression(String::new()), "BAD_EXPRESSION"),
            (CronError::InvalidSpec(String::new()), "INVALID_SPEC"),
            (CronError::AlreadyActive(name.clone()), "ALREADY_ACTIVE"),
            (CronError::NotFound(name), "NOT_FOUND"),
            (CronError::HookFailed(String::new()), "HOOK_FAILED"),
            (
                CronError::Store(StoreError::new(StoreErrorKind::Busy, "x")),
                "STORE_FAILED",
            ),
            (
                CronError::Fenced {
                    id: ScheduleId::new(1),
                    generation: Generation::FIRST,
                },
                "FENCED",
            ),
        ];
        let before = [
            "BAD_EXPRESSION",
            "INVALID_SPEC",
            "ALREADY_ACTIVE",
            "NOT_FOUND",
            "HOOK_FAILED",
            "STORE_FAILED",
            "FENCED",
        ];
        assert_eq!(cases.each_ref().map(|(error, _)| error.code()), before);
        for (error, _) in cases {
            assert!(!error.recovery().is_empty());
        }
        assert_eq!(
            CronError::InvalidSpec(String::new()).recovery(),
            "correct the named field; if the detail names the schedule row limit, stop or delete a schedule to free a row, or raise ScheduleLimits at store open or in app config"
        );
    }

    #[test]
    fn invalid_spec_recovery_does_not_inspect_the_detail() {
        let row_limit =
            CronError::InvalidSpec("schedule row limit is 1; current row count is 1".into());
        let other = CronError::InvalidSpec("payload is too large".into());
        assert_eq!(row_limit.recovery(), other.recovery());
        assert_eq!(row_limit.code(), "INVALID_SPEC");
        assert_eq!(other.code(), "INVALID_SPEC");
    }

    #[test]
    fn store_classification_and_redaction_ignore_context_text() {
        for kind in [
            StoreErrorKind::CapacityExhausted,
            StoreErrorKind::Cancelled,
            StoreErrorKind::DeadlineExceeded,
            StoreErrorKind::Indeterminate,
        ] {
            for context in ["operation_stopping", "unrelated display text"] {
                let error = StoreError::new(kind, context)
                    .with_source(std::io::Error::other("PRIVATE_CAUSE"));
                assert_eq!(error.recovery(), kind.recovery());
                assert!(!error.to_string().contains("PRIVATE_CAUSE"));
                assert_eq!(error.source().unwrap().to_string(), "PRIVATE_CAUSE");
                assert_eq!(CronError::from(error).code(), "STORE_FAILED");
            }
        }
        let lookalike = StoreError::new(StoreErrorKind::Unavailable, "operation_stopping");
        assert_eq!(lookalike.recovery(), StoreErrorKind::Unavailable.recovery());
        let typed = StoreError::for_reason(StoreErrorKind::Unavailable, StoreErrorReason::Stopping)
            .with_source(std::io::Error::other("PRIVATE_CAUSE"));
        assert_eq!(typed.context(), "operation_stopping");
        assert_eq!(typed.recovery(), StoreErrorReason::Stopping.recovery());
        assert!(!typed.to_string().contains("PRIVATE_CAUSE"));
    }

    #[test]
    fn store_errors_keep_their_source_and_kind() {
        let io = std::io::Error::other("disk on fire");
        let error = CronError::from(
            StoreError::new(StoreErrorKind::Unavailable, "failed to open").with_source(io),
        );
        let store = error.source().expect("store error is the source");
        assert_eq!(
            store.source().map(ToString::to_string).as_deref(),
            Some("disk on fire")
        );
        assert_eq!(
            error.to_string(),
            "schedule store failed: failed to open (unavailable): disk on fire"
        );
        assert_eq!(error.recovery(), StoreErrorKind::Unavailable.recovery());
    }

    #[test]
    fn fenced_names_the_id_and_generation() {
        let error = CronError::Fenced {
            id: ScheduleId::new(7),
            generation: Generation::FIRST,
        };
        assert_eq!(
            error.to_string(),
            "schedule 7 generation 1 is no longer the active schedule"
        );
    }
}
