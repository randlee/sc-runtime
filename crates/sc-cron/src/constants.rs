//! Fixed crate data; public items keep their existing facade exports.

#[cfg(doc)]
use crate::HookOutput;
use crate::worker::Event;
use sc_observability_types::Level;
use std::time::Duration;

/// Longest single sleep, so wall-clock changes are noticed promptly.
pub(crate) const MAX_SLEEP_SLICE: Duration = Duration::from_secs(30);

/// Maximum variables in a policy or resolved snapshot.
pub(crate) const MAX_ENV_ENTRIES: usize = 128;

/// Maximum ordered dotenv sources in a schedule.
pub(crate) const MAX_ENV_DOTENV_SOURCES: usize = 16;

/// Maximum UTF-8 bytes in an environment name.
pub(crate) const MAX_ENV_NAME_BYTES: usize = 256;

/// Maximum UTF-8 bytes in one environment value.
pub const MAX_ENV_VALUE_BYTES: usize = 16 * 1024;

/// Maximum UTF-8 bytes in an opaque reference locator.
pub(crate) const MAX_ENV_REFERENCE_BYTES: usize = 4 * 1024;

/// Maximum UTF-8 bytes in a dotenv path.
pub(crate) const MAX_ENV_PATH_BYTES: usize = 4 * 1024;

/// Portable encoded environment block ceiling, including terminators.
pub(crate) const MAX_ENV_SNAPSHOT_BYTES: usize = 32_000;

/// Maximum bytes in canonical persisted policy JSON.
pub(crate) const MAX_ENV_DOCUMENT_BYTES: usize = 256 * 1024;

/// Maximum bytes read from one dotenv file.
pub(crate) const MAX_ENV_FILE_BYTES: usize = 1024 * 1024;

/// Day names in crontab order: 0 and 7 are Sunday, 1 is Monday.
pub(crate) const WEEKDAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

/// The `protocol` member of every hook request.
pub(crate) const HOOK_PROTOCOL: &str = "sc-cron.hook.v1";

/// Most bytes of a hook's stdout, and of its stderr, that are kept.
///
/// Equal to [`MAX_PAYLOAD_BYTES`](crate::MAX_PAYLOAD_BYTES): a reply is a
/// small JSON object, and a hook that prints more than the largest payload
/// is misbehaving. Raising it only lets a runaway hook hold more memory.
pub const MAX_HOOK_OUTPUT_BYTES: usize = crate::MAX_PAYLOAD_BYTES;

/// Longest slice of a hook's stderr put into a failure message, in bytes.
///
/// A failure message is stored as the schedule's last outcome; the whole of
/// stderr is available from [`HookOutput`] to a caller that wants it.
pub(crate) const STDERR_IN_MESSAGE: usize = 512;

/// Stable code when a `cron.stop` reply is not one of the three actions.
///
/// Same token and recovery sentence as the Monty `HOST_REPLY` path.
pub(crate) const CODE_HOST_REPLY: &str = "HOST_REPLY";

/// Recovery appended to a failed stop-reply parse.
pub(crate) const STOP_REPLY_RECOVERY: &str = "Return an object with string \"action\" (continue, disable, or delete) and a non-empty \"reason\" when disabling or deleting.";

/// Largest jitter any schedule gets.
pub(crate) const MAX_JITTER: Duration = Duration::from_mins(30);

/// Longest schedule name, in bytes.
pub const MAX_NAME_LEN: usize = 128;

/// Longest cron expression, in bytes.
pub const MAX_EXPR_LEN: usize = 256;

/// Largest payload, in bytes of its compact JSON encoding.
pub const MAX_PAYLOAD_BYTES: usize = 64 * 1024;

/// Largest trusted Monty hook source, in UTF-8 bytes.
///
/// This intentionally matches [`MAX_PAYLOAD_BYTES`]: both values are loaded
/// with every active schedule row, and neither should dominate reload memory.
pub const MAX_HOOK_SOURCE_BYTES: usize = MAX_PAYLOAD_BYTES;

/// Longest run timeout.
pub const MAX_TIMEOUT: Duration = Duration::from_hours(24);

#[cfg(feature = "monty")]
pub(crate) const POLL: Duration = Duration::from_millis(2);

#[cfg(feature = "monty")]
pub(crate) const STOP_FN: &str = "cron_stop";

#[cfg(feature = "monty")]
pub(crate) const TICK_FN: &str = "cron_tick";

#[cfg(feature = "monty")]
pub(crate) const DENY_RECOVERY: &str =
    "Fix hook source or register the required application host function.";

#[cfg(feature = "monty")]
pub(crate) const CODE_HOST_DENIED: &str = "HOST_DENIED";

#[cfg(feature = "monty")]
pub(crate) const CODE_HOST_UNDEFINED: &str = "HOST_UNDEFINED";

#[cfg(feature = "monty")]
#[cfg_attr(feature = "monty-test-handshake", allow(dead_code))]
pub(crate) const CODE_HOST_OS: &str = "HOST_OS";

#[cfg(feature = "monty")]
pub(crate) const CODE_HOST_RAISED: &str = "HOST_RAISED";

#[cfg(feature = "monty")]
pub(crate) const CODE_FEED_TASK: &str = "FEED_TASK_FAILED";

#[cfg(feature = "monty")]
pub(crate) const FEED_TASK_RECOVERY: &str =
    "Retry the run; if it persists, inspect blocking-pool capacity and hook source.";

#[cfg(all(test, feature = "monty-test-handshake"))]
pub(crate) const HOLD_SNIPPET: &str = r#"
def cron_stop(hook):
    payload = hook["payload"]
    open(payload["hold"], "w").write("stop")
    while True:
        try:
            open(payload["release"]).close()
            break
        except OSError:
            pass
    return {"action": "continue", "reason": "ok"}

def cron_tick(hook):
    return None
"#;

/// How much of a pipe is read per call.
pub(crate) const READ_CHUNK: usize = 8 * 1024;

/// How long the reap of a killed group or job may take before it is logged
/// and left: a SIGKILL'd member exits at once unless it is stuck in the
/// kernel, so this only bounds that case.
pub const REAP_AFTER_KILL: std::time::Duration = std::time::Duration::from_secs(5);

#[cfg(all(test, unix))]
/// Starts a background process in the child's group that holds the
/// write end of the named pipe `life`, signals the named pipe `ready`
/// and sleeps. Nothing forks after the signal, so every member of the
/// group exists when the test hears it.
pub(crate) const TREE: &str = r#"#!/bin/sh
cd "$1"
exec 3> life
( echo up > ready; exec sleep 3600 ) &
wait
"#;

#[cfg(feature = "monty")]
pub(crate) const CODE_DUE_JOIN_FAILED: &str = "DUE_JOIN_FAILED";

#[cfg(feature = "monty")]
pub(crate) const DUE_JOIN_RECOVERY: &str =
    "Retry the schedule; if it persists, inspect the Monty due task and hook source.";

#[cfg(feature = "monty")]
pub(crate) const CODE_MONTY_RESOLVE: &str = "MONTY_RESOLVE";

#[cfg(feature = "monty")]
pub(crate) const MONTY_RESOLVE_RECOVERY: &str =
    "Run this row on its Rust or Python target, or set HookTarget::Monty.";

#[cfg(feature = "monty")]
pub(crate) const CODE_MONTY_TICK: &str = "MONTY_TICK";

#[cfg(feature = "monty")]
pub(crate) const MONTY_TICK_RECOVERY: &str =
    "Return normally from cron_tick; disable and delete belong in cron_stop.";

pub(crate) const CODE_RUN_TASK: &str = "RUN_TASK_FAILED";

pub(crate) const RUN_TASK_RECOVERY: &str = "Retry the run; if it persists, inspect the job task.";

pub(crate) const TABLE: &str = "sc_cron_schedule";

/// Complete first-release schema. Unreleased development schemas are not migrated.
pub const SCHEMA_VERSION: i64 = 1;

pub(crate) const COLUMNS: &str = "id, generation, name, expr, timeout_ms, jitter_ms, payload, created_at, \
     next_run_at, last_run_at, last_outcome, ended_at, stop_reason, enabled, \
     hook_kind, hook_module, hook_source, hook_environment";

pub(crate) const REQUIRED_COLUMNS: &[(&str, &str, bool, Option<&str>)] = &[
    ("id", "INTEGER", false, None),
    ("generation", "INTEGER", true, None),
    ("name", "TEXT", true, None),
    ("expr", "TEXT", true, None),
    ("timeout_ms", "INTEGER", true, None),
    ("jitter_ms", "INTEGER", true, None),
    ("payload", "TEXT", true, None),
    ("created_at", "TEXT", true, None),
    ("next_run_at", "TEXT", false, None),
    ("last_run_at", "TEXT", false, None),
    ("last_outcome", "TEXT", false, None),
    ("ended_at", "TEXT", false, None),
    ("stop_reason", "TEXT", false, None),
    ("enabled", "INTEGER", true, Some("1")),
    ("hook_kind", "TEXT", true, Some("rust")),
    ("hook_module", "TEXT", true, Some("")),
    ("hook_source", "TEXT", true, Some("")),
    (
        "hook_environment",
        "TEXT",
        true,
        Some("{\"dotenv\":[],\"variables\":{}}"),
    ),
];

/// Longest stored Python module path, in bytes.
pub(crate) const MAX_MODULE_LEN: usize = 1024;

/// The longest a worker goes between reloads of the active schedules.
///
/// A schedule started, restarted, enabled or stopped by another process sends
/// this worker no signal, so the reload is the only way it learns of that
/// (REQ-CRON-0014). 30 s keeps the delay before such a change takes effect
/// short against the usual tick (a minute or more) and costs one
/// `list_active` per 30 s. A shorter interval raises that cost; a longer one
/// raises the worst-case delay.
pub const DEFAULT_RELOAD_POLL: Duration = Duration::from_secs(30);

/// The shortest reload poll accepted; anything below is raised to it.
///
/// Below one second the poll would cost a reload per tick of a busy loop for
/// no gain, since the finest schedule resolution is one second.
pub(crate) const MIN_RELOAD_POLL: Duration = Duration::from_secs(1);

/// Stop reason recorded when an expression has no further occurrence.
pub(crate) const EXHAUSTED: &str = "no future occurrence";

pub(crate) const RELOAD_RETRY_MAX_SECS: i64 = 60;

/// Largest shift used for the backoff: 2^6 = 64 s is already past the cap.
pub(crate) const RELOAD_RETRY_MAX_SHIFT: u32 = 6;

pub(crate) const TARGET_RESOLVE_FAILED: Event = Event::new((
    "cron.worker",
    "target.resolve_failed",
    Level::Warn,
    Some("failed"),
    Some("TARGET_RESOLVE_FAILED"),
));

pub(crate) const SCHEDULE_RELOAD_FAILED: Event = Event::new((
    "cron.worker",
    "schedule.reload_failed",
    Level::Error,
    Some("failed"),
    Some("SCHEDULE_RELOAD_FAILED"),
));

pub(crate) const SCHEDULE_CANCELLED: Event = Event::new((
    "cron.worker",
    "schedule.cancelled",
    Level::Info,
    Some("stopped"),
    None,
));

pub(crate) const RUN_TIMED_OUT: Event = Event::new((
    "cron.worker",
    "run.timed_out",
    Level::Warn,
    Some("timeout"),
    Some("RUN_TIMEOUT"),
));

pub(crate) const RUN_SKIPPED_IN_FLIGHT: Event = Event::new((
    "cron.worker",
    "run.skipped_in_flight",
    Level::Info,
    None,
    None,
));

pub(crate) const RUN_MISSED_REPLAYED: Event = Event::new((
    "cron.worker",
    "run.missed_replayed",
    Level::Info,
    None,
    None,
));

pub(crate) const RUN_LAUNCHED: Event =
    Event::new(("cron.worker", "run.launched", Level::Info, None, None));

pub(crate) const RUN_FINISHED: Event =
    Event::new(("cron.worker", "run.finished", Level::Info, None, None));

pub(crate) const RUN_RECORD_FAILED: Event = Event::new((
    "cron.worker",
    "run.record_failed",
    Level::Error,
    Some("failed"),
    Some("RUN_RECORD_FAILED"),
));

pub(crate) const SCHEDULE_NEXT_FAILED: Event = Event::new((
    "cron.worker",
    "schedule.next_failed",
    Level::Error,
    Some("failed"),
    Some("SCHEDULE_NEXT_FAILED"),
));

pub(crate) const SCHEDULE_STOPPED: Event = Event::new((
    "cron.worker",
    "schedule.stopped",
    Level::Info,
    Some("stopped"),
    None,
));

pub(crate) const SCHEDULE_STOP_FAILED: Event = Event::new((
    "cron.worker",
    "schedule.stop_failed",
    Level::Error,
    Some("failed"),
    Some("SCHEDULE_STOP_FAILED"),
));

pub(crate) const SCHEDULE_DISABLED: Event = Event::new((
    "cron.worker",
    "schedule.disabled",
    Level::Info,
    Some("stopped"),
    None,
));

pub(crate) const SCHEDULE_DISABLE_FAILED: Event = Event::new((
    "cron.worker",
    "schedule.disable_failed",
    Level::Error,
    Some("failed"),
    Some("SCHEDULE_DISABLE_FAILED"),
));

pub(crate) const RUN_FENCED: Event = Event::new((
    "cron.worker",
    "run.fenced",
    Level::Warn,
    Some("fenced"),
    Some("SCHEDULE_FENCED"),
));

pub(crate) const DUE_LAUNCHED: Event =
    Event::new(("cron.scheduler", "due.launched", Level::Info, None, None));

pub(crate) const DUE_FINISHED: Event =
    Event::new(("cron.scheduler", "due.finished", Level::Info, None, None));

pub(crate) const DUE_FENCED: Event = Event::new((
    "cron.scheduler",
    "due.fenced",
    Level::Warn,
    Some("fenced"),
    Some("SCHEDULE_FENCED"),
));

pub(crate) const DUE_PARTIAL_WRITE: Event = Event::new((
    "cron.scheduler",
    "due.partial_write",
    Level::Warn,
    Some("partial"),
    Some("FOLLOW_UP_FENCED"),
));

pub(crate) const DUE_FOLLOW_UP_FAILED: Event = Event::new((
    "cron.scheduler",
    "due.follow_up_failed",
    Level::Error,
    Some("partial"),
    Some("FOLLOW_UP_WRITE_FAILED"),
));

pub(crate) const DUE_RECORD_FAILED: Event = Event::new((
    "cron.scheduler",
    "due.record_failed",
    Level::Error,
    Some("failed"),
    Some("RUN_RECORD_FAILED"),
));

pub(crate) const DUE_STOPPED: Event = Event::new((
    "cron.scheduler",
    "due.stopped",
    Level::Info,
    Some("stopped"),
    None,
));

pub(crate) const DUE_STOP_FAILED: Event = Event::new((
    "cron.scheduler",
    "due.stop_failed",
    Level::Error,
    Some("failed"),
    Some("SCHEDULE_STOP_FAILED"),
));

pub(crate) const DUE_NEXT_FAILED: Event = Event::new((
    "cron.scheduler",
    "due.next_failed",
    Level::Error,
    Some("failed"),
    Some("SCHEDULE_NEXT_FAILED"),
));

pub(crate) const JOB_JOIN_FAILED: Event = Event::new((
    "cron.worker",
    "job.join_failed",
    Level::Error,
    Some("failed"),
    Some("JOB_JOIN_FAILED"),
));

#[cfg(feature = "monty")]
pub(crate) const DUE_JOIN_FAILED: Event = Event::new((
    "cron.scheduler",
    "due.join_failed",
    Level::Error,
    Some("failed"),
    Some(CODE_DUE_JOIN_FAILED),
));

pub(crate) const DUE_TASK_FAILED: Event = Event::new((
    "cron.scheduler",
    "due.task_failed",
    Level::Error,
    Some("failed"),
    Some(CODE_RUN_TASK),
));

#[cfg(feature = "monty")]
pub(crate) const MONTY_RESOLVE_FAILED: Event = Event::new((
    "cron.scheduler",
    "monty.resolve_failed",
    Level::Error,
    Some("failed"),
    Some(CODE_MONTY_RESOLVE),
));

#[cfg(feature = "monty")]
pub(crate) const MONTY_TICK_FAILED: Event = Event::new((
    "cron.scheduler",
    "monty.tick_failed",
    Level::Error,
    Some("failed"),
    Some(CODE_MONTY_TICK),
));

#[cfg(feature = "monty")]
pub(crate) const FEED_JOIN_FAILED: Event = Event::new((
    "cron.monty",
    "feed.join_failed",
    Level::Error,
    Some("failed"),
    Some(CODE_FEED_JOIN_FAILED),
));

pub(crate) const RUN_MISSED_SKIPPED: Event =
    Event::new(("cron.worker", "run.missed_skipped", Level::Info, None, None));

#[cfg(feature = "monty")]
pub(crate) const CODE_FEED_JOIN_FAILED: &str = "FEED_JOIN_FAILED";

#[cfg(feature = "monty")]
pub(crate) const FEED_JOIN_RECOVERY: &str =
    "Fix the panic in the hook or host and retry the schedule.";

/// Largest native schedule query page.
pub(crate) const MAX_QUERY_LIMIT: u32 = 1000;
