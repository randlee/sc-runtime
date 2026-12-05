//! Schema text for the application-owned database.
use crate::constants::{
    MAX_ENV_DOCUMENT_BYTES, MAX_EXPR_LEN, MAX_HOOK_SOURCE_BYTES, MAX_NAME_LEN, MAX_PAYLOAD_BYTES,
};

// Keep the fixed SQL checks aligned with the validated Rust limits.
const _: () = assert!(MAX_NAME_LEN == 128 && MAX_EXPR_LEN == 256);
const _: () = assert!(MAX_PAYLOAD_BYTES == 65536 && MAX_HOOK_SOURCE_BYTES == 65536);
const _: () = assert!(MAX_ENV_DOCUMENT_BYTES == 262144);

// Shared schedule table used by both SQLite stores.
macro_rules! schedule_schema {
    () => { r#"CREATE TABLE IF NOT EXISTS sc_cron_schedule (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    generation   INTEGER NOT NULL CHECK (generation BETWEEN 1 AND 4294967295),
    name         TEXT    NOT NULL UNIQUE
                 CHECK (length(CAST(name AS BLOB)) BETWEEN 1 AND 128),
    expr         TEXT    NOT NULL CHECK (length(CAST(expr AS BLOB)) <= 256),
    timeout_ms   INTEGER NOT NULL CHECK (timeout_ms > 0),
    jitter_ms    INTEGER NOT NULL CHECK (jitter_ms >= 0),
    payload      TEXT    NOT NULL
                 CHECK (length(CAST(payload AS BLOB)) <= 65536),
    created_at   TEXT    NOT NULL,
    next_run_at  TEXT,
    last_run_at  TEXT,
    last_outcome TEXT,
    ended_at     TEXT,
    stop_reason  TEXT,
    enabled      INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    hook_kind    TEXT    NOT NULL DEFAULT 'rust' CHECK (hook_kind IN ('rust', 'python', 'monty')),
    hook_module  TEXT    NOT NULL DEFAULT '',
    hook_source  TEXT    NOT NULL DEFAULT ''
                 CHECK (length(CAST(hook_source AS BLOB)) <= 65536),
    hook_environment TEXT NOT NULL DEFAULT '{"dotenv":[],"variables":{}}'
                 CHECK (length(CAST(hook_environment AS BLOB)) <= 262144),
    CHECK ((ended_at IS NULL) = (next_run_at IS NOT NULL)),
    CHECK ((ended_at IS NULL) = (stop_reason IS NULL))
);
"# };
}
#[cfg(feature = "blocking")]
pub(crate) const SCHEDULE_SCHEMA: &str = schedule_schema!();
/// SQLite first-release schema; the application executes this SQL.
pub const SQLITE_SCHEMA: &str = concat!(
    schedule_schema!(),
    r#"CREATE TABLE IF NOT EXISTS sc_cron_sequence (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    last_id INTEGER NOT NULL CHECK (last_id >= 0)
);"#
);
