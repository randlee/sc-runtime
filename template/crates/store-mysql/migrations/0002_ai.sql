CREATE TABLE IF NOT EXISTS sc_ai_sessions (
 id BIGINT PRIMARY KEY AUTO_INCREMENT, request_id VARCHAR(512) COLLATE utf8mb4_0900_bin NOT NULL UNIQUE, profile VARCHAR(255) NOT NULL, body LONGTEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sc_ai_runs (
 id BIGINT PRIMARY KEY AUTO_INCREMENT, session_id BIGINT NOT NULL, request_id VARCHAR(512) COLLATE utf8mb4_0900_bin NOT NULL, state VARCHAR(32) NOT NULL, body LONGTEXT NOT NULL,
 UNIQUE(session_id, request_id), INDEX sc_ai_runs_session(session_id)
);
CREATE TABLE IF NOT EXISTS sc_ai_events (
 session_id BIGINT NOT NULL, seq BIGINT NOT NULL, body LONGTEXT NOT NULL, PRIMARY KEY(session_id, seq)
);
CREATE TABLE IF NOT EXISTS sc_ai_approvals (
 id BIGINT PRIMARY KEY AUTO_INCREMENT, session_id BIGINT NOT NULL, run_id BIGINT NOT NULL, state VARCHAR(32) NOT NULL, body LONGTEXT NOT NULL, INDEX sc_ai_approvals_session(session_id), INDEX sc_ai_approvals_state(state)
);
