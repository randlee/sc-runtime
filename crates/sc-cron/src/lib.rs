//! A storage-backed cron scheduler with generation fencing.
//!
//! `sc-cron` runs a caller's [`Job`] on cron schedules kept in a
//! [`ScheduleStore`]. It was extracted from an earlier in-house scheduler
//! and carries no consumer-specific type (REQ-CRON-0011): a
//! schedule's input is an opaque JSON payload and every
//! failure is a [`CronError`] with a stable [`code`](CronError::code).
//!
//! - Input is validated once, by type: [`ScheduleName`], [`CronExpr`],
//!   [`RunTimeout`], [`Timestamp`], within the [limits](MAX_PAYLOAD_BYTES).
//! - [`Scheduler::start`] checks the expression has a future occurrence
//!   before anything is written, draws a per-schedule jitter and stores the
//!   first run time.
//! - [`Scheduler::spawn_worker`] starts one tokio task that runs every
//!   active schedule: it asks [`Job::should_stop`] before every run, bounds
//!   stop check and run by the schedule's timeout on the monotonic clock
//!   (recording [`RunOutcome::TimedOut`] without delaying the next tick),
//!   skips a tick whose previous run is still in flight and handles missed
//!   ticks per [`MissedTickPolicy`].
//! - A schedule can be switched off and on again with
//!   [`Scheduler::set_enabled`] without rewriting its row (REQ-CRON-0014),
//!   and its stop check answers [`StopDecision::Continue`], `Disable` or
//!   `Delete` (REQ-CRON-0005).
//! - The worker runs the row's [`HookTarget`]: a Rust [`Job`], or
//!   `python3 <module> cron.tick` / `cron.stop` with one JSON object on stdin
//!   and every hook killed at its timeout. [`Scheduler::run_due`] runs what
//!   is due once, for an outside scheduler. Five-field crontab expressions
//!   are accepted.
//! - [`process`] is the child-process supervisor the Python target runs on,
//!   exported for a caller's own child (REQ-CRON-0018): process-group or
//!   job-object kill at expiry and on drop, capped output, an environment
//!   policy and a private working directory.
//! - Every run-state write names `(id, generation)`; a run from an older
//!   generation is fenced and records nothing.
//! - Stores read no clock: every instant is a [`Timestamp`] argument.
//!   [`CronStorage`] uses an application-supplied storage adapter; the
//!   application creates the schedule table from [`SQLITE_SCHEMA`].
//! - Time and randomness are injected through [`Clock`] and
//!   [`JitterSource`]. Feature `test-utils` adds the deterministic
//!   `ManualClock` and `SeqJitter`.
//!
//! # Runtime requirements
//!
//! - [`Scheduler::start`] and [`Scheduler::stop`] remain synchronous for
//!   [`ScheduleStore`] implementations. Application-supplied [`AsyncStore`]
//!   adapters use [`Scheduler::start_async`] and [`Scheduler::stop_async`].
//!   Legacy stores run on tokio's blocking pool through those async methods.
//! - Run timeouts are cooperative (see [`Job`]); use a multi-thread tokio
//!   runtime so a misbehaving job cannot stall the worker.
//! - Stop the worker by awaiting [`WorkerHandle::shutdown`]; dropping the
//!   handle drains detached and can lose in-flight outcomes at process exit.
//!
//! # Examples
//!
//! ```no_run
//! use std::sync::Arc;
//! use std::time::{Duration, Instant};
//!
//! use sc_cron::{
//!     CronRow, CronStorage, Job, RunOutcome, ScheduleLimits, ScheduleSpec, Scheduler, StopDecision,
//!     SystemClock, SystemJitter,
//! };
//!
//! struct Sync;
//!
//! #[async_trait::async_trait]
//! impl Job for Sync {
//!     async fn run(&self, payload: &serde_json::Value, deadline: Instant) -> RunOutcome {
//!         let _ = (payload, deadline); // do the work, finishing by `deadline`
//!         RunOutcome::Ok
//!     }
//!
//!     async fn should_stop(&self, _payload: &serde_json::Value) -> StopDecision {
//!         StopDecision::Continue
//!     }
//! }
//!
//! # async fn example<A>(adapter: A) -> Result<(), sc_cron::CronError>
//! # where A: sc_storage::Storage<CronRow> + sc_storage::AtomicStorage + Send + std::marker::Sync + 'static {
//! let limits = ScheduleLimits::default();
//! let scheduler = Scheduler::new(
//!     Arc::new(CronStorage::new(adapter, limits)),
//!     Arc::new(SystemClock),
//!     Arc::new(SystemJitter),
//! );
//! let spec = ScheduleSpec::new("sync", "*/5 * * * *", Duration::from_secs(25), serde_json::json!({}))?;
//! scheduler.start_async(spec).await?;
//! let worker = scheduler.spawn_worker(Arc::new(Sync));
//! // ... later
//! worker.shutdown(tokio::time::Instant::now() + Duration::from_secs(30)).await;
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]

#[cfg(feature = "async")]
mod async_store;
#[cfg(feature = "async")]
pub use async_store::AsyncStore;
mod clock;
mod constants;
#[cfg(feature = "async")]
mod correlation;
mod events;
#[cfg(feature = "async")]
pub(crate) use correlation::RunCorrelation;
#[cfg(feature = "async")]
pub mod consumer_contract;
#[cfg(feature = "async")]
mod coord;
#[cfg(feature = "async")]
mod operation;
#[cfg(feature = "async")]
mod operation_executor;
#[cfg(all(test, feature = "async"))]
mod test_adapter;
#[cfg(all(feature = "test-utils", feature = "async"))]
#[doc(inline)]
pub use consumer_contract::operation_context_probe;
#[cfg(feature = "async")]
#[doc(inline)]
pub use consumer_contract::{
    CronOperationFuture, CronOperations, EndSchedule, EndedSchedule, SchedulePage, ScheduleQuery,
    ScheduleSelection, ShutdownBudget, ShutdownReport, ShutdownStatus, StoreOperationContext,
    StoreOperationSupport,
};
mod environment;
mod error;
pub use environment::{DotenvSource, EnvName, EnvOperationRef, HookEnvironment};
#[cfg(feature = "async")]
pub use environment::{
    EnvironmentReferenceError, EnvironmentReferenceRequest, EnvironmentReferenceResolver,
    HookEnvironmentHost,
};
#[cfg(feature = "blocking")]
#[path = "blocking/cron_storage.rs"]
mod blocking_cron_storage;
mod expr;
#[cfg(feature = "async")]
mod hook;
mod jitter;
mod job;
mod limits;
#[cfg(feature = "monty")]
mod monty_compose;
#[cfg(feature = "monty")]
mod monty_compose_common;
#[cfg(feature = "monty")]
mod monty_host;
#[cfg(feature = "monty")]
mod monty_run;
pub mod observability;
#[cfg(feature = "async")]
pub mod process;
mod run_failure;
#[cfg(feature = "async")]
mod scheduler;
#[cfg(feature = "blocking")]
mod sqlite;
#[cfg(feature = "async")]
mod storage;
#[cfg(feature = "async")]
pub mod store;
#[cfg(feature = "async")]
mod store_core;
mod timestamp;
mod types;
#[cfg(feature = "async")]
mod worker;

#[cfg(feature = "test-utils")]
#[doc(inline)]
pub use clock::ManualClock;
#[doc(inline)]
pub use clock::{Clock, SystemClock};
#[doc(inline)]
pub use constants::{
    DEFAULT_RELOAD_POLL, MAX_ENV_VALUE_BYTES, MAX_EXPR_LEN, MAX_HOOK_OUTPUT_BYTES,
    MAX_HOOK_SOURCE_BYTES, MAX_NAME_LEN, MAX_PAYLOAD_BYTES, MAX_TIMEOUT, SCHEMA_VERSION,
};

#[cfg(feature = "test-utils")]
/// Maximum variables in a policy or resolved snapshot.
pub const MAX_ENV_ENTRIES: usize = constants::MAX_ENV_ENTRIES;

#[cfg(feature = "test-utils")]
/// Maximum ordered dotenv sources in a schedule.
pub const MAX_ENV_DOTENV_SOURCES: usize = constants::MAX_ENV_DOTENV_SOURCES;

#[cfg(feature = "test-utils")]
/// Maximum UTF-8 bytes in an environment name.
pub const MAX_ENV_NAME_BYTES: usize = constants::MAX_ENV_NAME_BYTES;

#[cfg(feature = "test-utils")]
/// Maximum UTF-8 bytes in an opaque reference locator.
pub const MAX_ENV_REFERENCE_BYTES: usize = constants::MAX_ENV_REFERENCE_BYTES;

#[cfg(feature = "test-utils")]
/// Maximum UTF-8 bytes in a dotenv path.
pub const MAX_ENV_PATH_BYTES: usize = constants::MAX_ENV_PATH_BYTES;

#[cfg(feature = "test-utils")]
/// Portable encoded environment block ceiling, including terminators.
pub const MAX_ENV_SNAPSHOT_BYTES: usize = constants::MAX_ENV_SNAPSHOT_BYTES;

#[cfg(feature = "test-utils")]
/// Maximum bytes in canonical persisted policy JSON.
pub const MAX_ENV_DOCUMENT_BYTES: usize = constants::MAX_ENV_DOCUMENT_BYTES;

#[cfg(feature = "test-utils")]
/// Maximum bytes read from one dotenv file.
pub const MAX_ENV_FILE_BYTES: usize = constants::MAX_ENV_FILE_BYTES;

#[cfg(feature = "blocking")]
pub use blocking_cron_storage::BlockingCronStorage;
#[cfg(feature = "async")]
pub use consumer_contract::{CommitAdmission, PersistenceOutcome, TransactionOutcome};
#[doc(inline)]
pub use error::{CronError, StoreError, StoreErrorKind};
#[doc(inline)]
pub use expr::CronExpr;
#[doc(inline)]
#[cfg(feature = "async")]
pub use hook::{HookCall, HookEvent, HookOutput, HookStatus, PythonHook};
#[cfg(feature = "test-utils")]
#[doc(inline)]
pub use jitter::SeqJitter;
#[doc(inline)]
pub use jitter::{JitterSource, SystemJitter};
#[doc(inline)]
pub use job::Job;
#[doc(inline)]
pub use limits::{ScheduleLimits, encode_payload};
#[cfg(feature = "monty")]
#[doc(inline)]
pub use monty_host::{
    AtmHostConfig, MontyHostCall, MontyHostHandler, MontyHostName, MontyHostRegistry,
    ScComposeHostConfig,
};
#[doc(inline)]
pub use run_failure::RunFailureParts;
#[doc(inline)]
#[cfg(feature = "async")]
pub use scheduler::{DueRun, MissedTickPolicy, Scheduler, WorkerHandle, WorkerStopControl};
#[cfg(feature = "blocking")]
pub use sqlite::SqliteScheduleStore;
#[cfg(feature = "async")]
pub use storage::{CronRow, CronStorage, SQLITE_SCHEMA};
#[cfg(feature = "async")]
pub use store::ScheduleStore;
#[doc(inline)]
pub use timestamp::Timestamp;
#[doc(inline)]
pub use types::{
    Generation, HookTarget, NewSchedule, RunOutcome, RunTimeout, Schedule, ScheduleId,
    ScheduleName, ScheduleSpec, StopDecision,
};

/// Fixed library identity for every legacy constructor.
pub(crate) fn noop_logger() -> sc_command::observability::SharedCanonicalLog {
    std::sync::Arc::new(sc_command::observability::NoopCanonicalLog::named_or_default("sc-cron"))
}

/// Constructs a canonical component event without performing emission.
pub(crate) fn component_event(
    service: sc_observability_types::ServiceName,
    target: &'static str,
    action: &'static str,
    level: sc_observability_types::Level,
    outcome: &'static str,
    code: Option<&'static str>,
    fields: impl Into<serde_json::Value>,
) -> Option<sc_observability_types::LogEvent> {
    sc_observability_types::OutcomeLabel::new(outcome).ok()?;
    crate::events::event_row(
        service,
        (target, action, level, Some(outcome), code),
        None,
        fields.into(),
        "Resolve the component failure and retry.",
    )
}

#[cfg(all(test, feature = "async"))]
mod test_observability;

#[cfg(all(test, feature = "async"))]
extern crate self as sc_cron;
#[cfg(all(test, feature = "monty"))]
mod test_monty_hook;
