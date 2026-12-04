//! Schema data for the application to register before starting cron.
use sc_storage::{SchemaSpec, StorageEngine};

/// Returns the schedule schema for each supported engine.
#[must_use]
pub fn schema_spec() -> SchemaSpec {
    fn statement(name_type: &str, text_type: &str, create: &str, sqlite: bool) -> String {
        let bytes = |column: &str| {
            if sqlite {
                format!("length(CAST({column} AS BLOB))")
            } else {
                format!("octet_length({column})")
            }
        };
        let name_bytes = bytes("name");
        let expr_bytes = bytes("expr");
        let payload_bytes = bytes("payload");
        let source_bytes = bytes("hook_source");
        let environment_bytes = bytes("hook_environment");
        let name_limit = crate::MAX_NAME_LEN;
        let expr_limit = crate::MAX_EXPR_LEN;
        let payload_limit = crate::MAX_PAYLOAD_BYTES;
        let source_limit = crate::MAX_HOOK_SOURCE_BYTES;
        let environment_limit = crate::constants::MAX_ENV_DOCUMENT_BYTES;
        format!(
            "{create} sc_cron_schedule (
            id BIGINT NOT NULL PRIMARY KEY,
            generation BIGINT NOT NULL CHECK (generation BETWEEN 1 AND 4294967295),
            name {name_type} NOT NULL UNIQUE CHECK ({name_bytes} BETWEEN 1 AND {name_limit}),
            expr {text_type} NOT NULL CHECK ({expr_bytes} <= {expr_limit}),
            timeout_ms BIGINT NOT NULL CHECK (timeout_ms > 0),
            jitter_ms BIGINT NOT NULL CHECK (jitter_ms >= 0),
            payload {text_type} NOT NULL CHECK ({payload_bytes} <= {payload_limit}),
            created_at {text_type} NOT NULL,
            next_run_at {text_type},
            last_run_at {text_type},
            last_outcome {text_type},
            ended_at {text_type},
            stop_reason {text_type},
            enabled BIGINT NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
            hook_kind {text_type} NOT NULL DEFAULT ('rust') CHECK (hook_kind IN ('rust', 'python', 'monty')),
            hook_module {text_type} NOT NULL DEFAULT (''),
            hook_source {text_type} NOT NULL DEFAULT ('') CHECK ({source_bytes} <= {source_limit}),
            hook_environment {text_type} NOT NULL DEFAULT ('{{\"dotenv\":[],\"variables\":{{}}}}') CHECK ({environment_bytes} <= {environment_limit}),
            CHECK ((ended_at IS NULL) = (next_run_at IS NOT NULL)),
            CHECK ((ended_at IS NULL) = (stop_reason IS NULL))
        )"
        )
    }
    SchemaSpec::new("sc-cron", "1")
        .add_create_statement(
            StorageEngine::Sqlite,
            statement("TEXT", "TEXT", "CREATE TABLE", true),
        )
        .add_create_statement(
            StorageEngine::Postgres,
            statement("TEXT", "TEXT", "CREATE TABLE", false),
        )
        .add_create_statement(
            StorageEngine::MySql,
            statement(
                "VARCHAR(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin",
                "LONGTEXT",
                "CREATE TABLE IF NOT EXISTS",
                false,
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_names_owner_and_covers_each_engine() {
        let spec = schema_spec();
        assert_eq!(spec.owner(), "sc-cron");
        assert_eq!(spec.target_version(), "1");
        for engine in [
            StorageEngine::Sqlite,
            StorageEngine::Postgres,
            StorageEngine::MySql,
        ] {
            let statements = spec.create_statements(engine).expect("engine schema");
            assert_eq!(statements.len(), 1);
            assert!(statements[0].contains("id BIGINT NOT NULL PRIMARY KEY"));
            assert!(statements[0].contains("NOT NULL UNIQUE"));
        }
        assert!(spec.create_statements(StorageEngine::MySql).unwrap()[0].contains("IF NOT EXISTS"));
    }
}
