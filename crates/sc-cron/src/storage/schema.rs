//! Schema text for the application-owned database.
use crate::constants::{
    MAX_ENV_DOCUMENT_BYTES, MAX_EXPR_LEN, MAX_HOOK_SOURCE_BYTES, MAX_NAME_LEN, MAX_PAYLOAD_BYTES,
};

// Keep the fixed SQL checks aligned with the validated Rust limits.
const _: () = assert!(MAX_NAME_LEN == 128 && MAX_EXPR_LEN == 256);
const _: () = assert!(MAX_PAYLOAD_BYTES == 65536 && MAX_HOOK_SOURCE_BYTES == 65536);
const _: () = assert!(MAX_ENV_DOCUMENT_BYTES == 262144);

/// SQLite first-release schema; the application executes this SQL.
pub const SQLITE_SCHEMA: &str = r#"CREATE TABLE sc_cron_schedule (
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
);"#;

/// PostgreSQL schedule schema; the application executes this SQL.
pub const POSTGRES_SCHEMA: &str = r#"CREATE TABLE IF NOT EXISTS sc_cron_schedule (
    id BIGINT PRIMARY KEY,
    generation BIGINT NOT NULL CHECK (generation BETWEEN 1 AND 4294967295),
    name TEXT COLLATE "C" NOT NULL UNIQUE CHECK (octet_length(name) BETWEEN 1 AND 128),
    expr TEXT NOT NULL CHECK (octet_length(expr) <= 256),
    timeout_ms BIGINT NOT NULL CHECK (timeout_ms > 0),
    jitter_ms BIGINT NOT NULL CHECK (jitter_ms >= 0),
    payload TEXT NOT NULL CHECK (octet_length(payload) <= 65536),
    created_at TEXT NOT NULL,
    next_run_at TEXT,
    last_run_at TEXT,
    last_outcome TEXT,
    ended_at TEXT,
    stop_reason TEXT,
    enabled BIGINT NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    hook_kind TEXT NOT NULL DEFAULT 'rust' CHECK (hook_kind IN ('rust', 'python', 'monty')),
    hook_module TEXT NOT NULL DEFAULT '',
    hook_source TEXT NOT NULL DEFAULT '' CHECK (octet_length(hook_source) <= 65536),
    hook_environment TEXT NOT NULL DEFAULT '{"dotenv":[],"variables":{}}'
        CHECK (octet_length(hook_environment) <= 262144),
    CHECK ((ended_at IS NULL) = (next_run_at IS NOT NULL)),
    CHECK ((ended_at IS NULL) = (stop_reason IS NULL))
);"#;

/// MySQL schedule schema; the application executes this SQL.
pub const MYSQL_SCHEMA: &str = r#"CREATE TABLE IF NOT EXISTS sc_cron_schedule (
    id BIGINT PRIMARY KEY,
    generation BIGINT NOT NULL CHECK (generation BETWEEN 1 AND 4294967295),
    name VARCHAR(128) NOT NULL UNIQUE CHECK (octet_length(name) BETWEEN 1 AND 128),
    expr TEXT NOT NULL CHECK (octet_length(expr) <= 256),
    timeout_ms BIGINT NOT NULL CHECK (timeout_ms > 0),
    jitter_ms BIGINT NOT NULL CHECK (jitter_ms >= 0),
    payload MEDIUMTEXT NOT NULL CHECK (octet_length(payload) <= 65536),
    created_at TEXT NOT NULL,
    next_run_at TEXT,
    last_run_at TEXT,
    last_outcome TEXT,
    ended_at TEXT,
    stop_reason TEXT,
    enabled BIGINT NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    hook_kind VARCHAR(6) NOT NULL DEFAULT 'rust' CHECK (hook_kind IN ('rust', 'python', 'monty')),
    hook_module TEXT NOT NULL DEFAULT (''),
    hook_source MEDIUMTEXT NOT NULL DEFAULT ('') CHECK (octet_length(hook_source) <= 65536),
    hook_environment MEDIUMTEXT NOT NULL DEFAULT ('{"dotenv":[],"variables":{}}')
        CHECK (octet_length(hook_environment) <= 262144),
    CHECK ((ended_at IS NULL) = (next_run_at IS NOT NULL)),
    CHECK ((ended_at IS NULL) = (stop_reason IS NULL))
) DEFAULT CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_bin;"#;
