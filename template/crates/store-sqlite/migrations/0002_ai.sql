CREATE TABLE IF NOT EXISTS sc_ai_sessions (
 id INTEGER PRIMARY KEY AUTOINCREMENT, request_id TEXT NOT NULL UNIQUE, profile VARCHAR(255) NOT NULL, body TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sc_ai_runs (
 id INTEGER PRIMARY KEY AUTOINCREMENT, session_id BIGINT NOT NULL, request_id TEXT NOT NULL, state VARCHAR(32) NOT NULL, body TEXT NOT NULL,
 UNIQUE(session_id, request_id)
);
CREATE TABLE IF NOT EXISTS sc_ai_events (
 session_id BIGINT NOT NULL, seq BIGINT NOT NULL, body TEXT NOT NULL, PRIMARY KEY(session_id, seq)
);
CREATE TABLE IF NOT EXISTS sc_ai_approvals (
 id INTEGER PRIMARY KEY AUTOINCREMENT, session_id BIGINT NOT NULL, run_id BIGINT NOT NULL, state VARCHAR(32) NOT NULL, body TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS sc_ai_runs_session ON sc_ai_runs(session_id);
CREATE INDEX IF NOT EXISTS sc_ai_approvals_session ON sc_ai_approvals(session_id);
CREATE INDEX IF NOT EXISTS sc_ai_approvals_state ON sc_ai_approvals(state);
