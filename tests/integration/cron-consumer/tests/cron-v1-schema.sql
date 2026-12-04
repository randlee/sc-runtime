CREATE TABLE sc_cron_schedule (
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