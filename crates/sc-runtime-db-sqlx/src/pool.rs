use crate::error::map_error;
use sc_storage::StorageError;
#[cfg(feature = "mysql")]
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};
#[cfg(feature = "postgres")]
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::time::Duration;

#[cfg(feature = "postgres")]
/// Limits for a PostgreSQL connection pool.
#[derive(Clone, Debug)]
pub struct PostgresOpenOptions {
    /// Maximum duration to acquire a pool connection.
    pub pool_deadline: Duration,
    /// Maximum number of pooled connections.
    pub max_connections: u32,
    /// Maximum retries following a serialization conflict.
    pub serialization_retries: u32,
}
#[cfg(feature = "postgres")]
impl Default for PostgresOpenOptions {
    fn default() -> Self {
        Self {
            pool_deadline: Duration::from_secs(10),
            max_connections: 5,
            serialization_retries: 3,
        }
    }
}
#[cfg(feature = "postgres")]
/// A PostgreSQL storage adapter backed by a SQLx pool.
#[derive(Clone, Debug)]
pub struct PostgresDatabase {
    pub(crate) pool: PgPool,
    pub(crate) retries: u32,
}
#[cfg(feature = "postgres")]
impl PostgresDatabase {
    /// Opens a pool for a PostgreSQL connection URL.
    ///
    /// # Errors
    /// Returns a typed error if the connection cannot be established.
    pub async fn open(url: &str, options: PostgresOpenOptions) -> Result<Self, StorageError> {
        let pool = PgPoolOptions::new()
            .max_connections(options.max_connections)
            .acquire_timeout(options.pool_deadline)
            .connect(url)
            .await
            .map_err(map_error)?;
        Ok(Self {
            pool,
            retries: options.serialization_retries,
        })
    }
}
#[cfg(all(test, feature = "postgres"))]
mod tests {
    use super::*;
    use sc_storage::StorageErrorKind;
    #[test]
    fn pool_timeout_is_retryable() {
        let e = map_error(sqlx::Error::PoolTimedOut);
        assert_eq!(e.kind(), StorageErrorKind::Timeout);
        assert!(e.retryable());
    }
    #[derive(Debug)]
    struct SerializationFailure;
    impl std::fmt::Display for SerializationFailure {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("serialization failure")
        }
    }
    impl std::error::Error for SerializationFailure {}
    impl sqlx::error::DatabaseError for SerializationFailure {
        fn message(&self) -> &str {
            "serialization failure"
        }
        fn code(&self) -> Option<std::borrow::Cow<'_, str>> {
            Some("40001".into())
        }
        fn as_error(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
            self
        }
        fn as_error_mut(&mut self) -> &mut (dyn std::error::Error + Send + Sync + 'static) {
            self
        }
        fn into_error(self: Box<Self>) -> Box<dyn std::error::Error + Send + Sync + 'static> {
            self
        }
        fn kind(&self) -> sqlx::error::ErrorKind {
            sqlx::error::ErrorKind::Other
        }
    }
    #[test]
    fn serialization_failure_maps_to_conflict() {
        let e = map_error(sqlx::Error::Database(Box::new(SerializationFailure)));
        assert_eq!(e.kind(), StorageErrorKind::Conflict);
        assert!(e.retryable());
    }
    #[test]
    fn options_expose_pool_deadline_and_default_limits() {
        let defaults = PostgresOpenOptions::default();
        assert_eq!(defaults.max_connections, 5);
        assert_eq!(defaults.serialization_retries, 3);

        let o = PostgresOpenOptions {
            pool_deadline: Duration::from_secs(7),
            ..Default::default()
        };
        assert_eq!(o.pool_deadline, Duration::from_secs(7));
    }
}

#[cfg(all(test, feature = "postgres"))]
mod live_tests {
    use super::*;
    use sc_storage::{Storage, StorageError, StorageErrorKind, StorageRow, StorageValue};
    use sqlx::Row;

    #[derive(Debug)]
    struct ReadOnlyProbe {
        id: i64,
        value: i64,
    }
    impl StorageRow for ReadOnlyProbe {
        const TABLE: &'static str = "sc_sqlx_read_only_probe";
        const COLUMNS: &'static [&'static str] = &["id", "value"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];

        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![
                StorageValue::Integer(self.id),
                StorageValue::Integer(self.value),
            ])
        }

        fn decode(_: Vec<StorageValue>) -> Result<Self, StorageError> {
            Err(StorageError::new(
                StorageErrorKind::Other,
                "STO.INVALID_VALUE",
                "read-only probe is used only for writes",
                false,
                "",
            ))
        }
    }

    #[tokio::test]
    #[ignore = "requires SC_SQLX_POSTGRES_URL and a real server"]
    async fn held_pool_expires_with_retryable_timeout() {
        let url = std::env::var("SC_SQLX_POSTGRES_URL").expect("live database URL required");
        let guard = Duration::from_secs(60);
        let options = PostgresOpenOptions {
            max_connections: 1,
            pool_deadline: Duration::from_secs(10),
            ..Default::default()
        };
        let db = tokio::time::timeout(guard, PostgresDatabase::open(&url, options))
            .await
            .expect("open guard")
            .expect("open pool");
        let held = tokio::time::timeout(guard, db.pool.acquire())
            .await
            .expect("acquire guard")
            .expect("hold only connection");
        tokio::time::pause();
        tokio::time::timeout(
            guard,
            sc_storage::conformance::deadline_failure_is_typed(
                sc_storage::Storage::<sc_storage::conformance::Item>::read_all(&db),
                tokio::time::advance(Duration::from_secs(10)),
                "DBSX.POOL_TIMEOUT",
                true,
            ),
        )
        .await
        .expect("controlled deadline conformance guard");
        tokio::time::resume();
        drop(held);
        tokio::time::timeout(guard, db.pool.close())
            .await
            .expect("close guard");
    }

    #[tokio::test]
    #[ignore = "requires SC_SQLX_POSTGRES_URL and a real server"]
    async fn read_only_session_write_is_unavailable() {
        let url = std::env::var("SC_SQLX_POSTGRES_URL").expect("live database URL required");
        let db = PostgresDatabase::open(
            &url,
            PostgresOpenOptions {
                max_connections: 1,
                ..Default::default()
            },
        )
        .await
        .expect("open pool");
        let mut connection = db.pool.acquire().await.expect("acquire test session");
        sqlx::query("DROP TABLE IF EXISTS sc_sqlx_read_only_probe")
            .execute(&mut *connection)
            .await
            .expect("remove stale probe table");
        sqlx::query(
            "CREATE TABLE sc_sqlx_read_only_probe (id BIGINT PRIMARY KEY, value BIGINT NOT NULL)",
        )
        .execute(&mut *connection)
        .await
        .expect("create probe table");
        sqlx::query("SET default_transaction_read_only = on")
            .execute(&mut *connection)
            .await
            .expect("make this pooled session read-only");
        drop(connection);

        let error = Storage::<ReadOnlyProbe>::write(&db, &ReadOnlyProbe { id: 1, value: 2 })
            .await
            .expect_err("read-only session refuses the write");
        assert_eq!(error.kind(), StorageErrorKind::Unavailable);

        let mut connection = db.pool.acquire().await.expect("reacquire test session");
        sqlx::query("SET default_transaction_read_only = off")
            .execute(&mut *connection)
            .await
            .expect("restore writable session");
        sqlx::query("DROP TABLE sc_sqlx_read_only_probe")
            .execute(&mut *connection)
            .await
            .expect("remove probe table");
        drop(connection);
        db.pool.close().await;
    }

    #[tokio::test]
    #[ignore = "requires SC_SQLX_POSTGRES_URL and a real server"]
    async fn stored_text_value_decoded_as_integer_is_schema_mismatch() {
        let url = std::env::var("SC_SQLX_POSTGRES_URL").expect("live database URL required");
        let db = PostgresDatabase::open(&url, PostgresOpenOptions::default())
            .await
            .expect("open pool");
        let mut connection = db.pool.acquire().await.expect("acquire test session");
        sqlx::query("DROP TABLE IF EXISTS sc_sqlx_column_decode_probe")
            .execute(&mut *connection)
            .await
            .expect("remove stale probe table");
        sqlx::query("CREATE TABLE sc_sqlx_column_decode_probe (value TEXT NOT NULL)")
            .execute(&mut *connection)
            .await
            .expect("create probe table");
        sqlx::query("INSERT INTO sc_sqlx_column_decode_probe (value) VALUES ('not an integer')")
            .execute(&mut *connection)
            .await
            .expect("store incompatible value");
        let row = sqlx::query("SELECT value FROM sc_sqlx_column_decode_probe")
            .fetch_one(&mut *connection)
            .await
            .expect("read stored value");
        let source = row
            .try_get::<i64, _>("value")
            .expect_err("SQLx cannot decode stored text as an integer");
        let error = crate::error::map_error(source);
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);

        sqlx::query("DROP TABLE sc_sqlx_column_decode_probe")
            .execute(&mut *connection)
            .await
            .expect("remove probe table");
        drop(connection);
        db.pool.close().await;
    }
}

/// Limits for a MySQL connection pool.
#[cfg(feature = "mysql")]
#[derive(Clone, Debug)]
pub struct MySqlOpenOptions {
    /// Maximum duration to acquire a pool connection.
    pub pool_deadline: Duration,
    /// Maximum number of pooled connections.
    pub max_connections: u32,
    /// Maximum retries following a serialization conflict.
    pub serialization_retries: u32,
}
#[cfg(feature = "mysql")]
impl Default for MySqlOpenOptions {
    fn default() -> Self {
        Self {
            pool_deadline: Duration::from_secs(10),
            max_connections: 5,
            serialization_retries: 3,
        }
    }
}
/// A MySQL storage adapter backed by a SQLx pool.
#[cfg(feature = "mysql")]
#[derive(Clone, Debug)]
pub struct MySqlDatabase {
    pub(crate) pool: MySqlPool,
    pub(crate) retries: u32,
}
#[cfg(feature = "mysql")]
impl MySqlDatabase {
    /// Opens a pool for a MySQL connection URL.
    ///
    /// # Errors
    /// Returns a typed error if the connection cannot be established.
    pub async fn open(url: &str, options: MySqlOpenOptions) -> Result<Self, StorageError> {
        let pool = MySqlPoolOptions::new()
            .max_connections(options.max_connections)
            .acquire_timeout(options.pool_deadline)
            .connect(url)
            .await
            .map_err(map_error)?;
        Ok(Self {
            pool,
            retries: options.serialization_retries,
        })
    }
}

#[cfg(all(test, feature = "mysql"))]
mod mysql_options_tests {
    use super::*;
    #[test]
    fn pool_deadline_can_be_set_and_default_limits_are_recorded() {
        let defaults = MySqlOpenOptions::default();
        assert_eq!(defaults.max_connections, 5);
        assert_eq!(defaults.serialization_retries, 3);

        let options = MySqlOpenOptions {
            pool_deadline: Duration::from_secs(7),
            ..Default::default()
        };
        assert_eq!(options.pool_deadline, Duration::from_secs(7));
    }
}

#[cfg(all(test, feature = "mysql"))]
mod mysql_live_tests {
    use super::*;
    use sc_storage::{Storage, StorageError, StorageErrorKind, StorageRow, StorageValue};
    use sqlx::Row;

    #[derive(Debug)]
    struct ReadOnlyProbe {
        id: i64,
        value: i64,
    }
    impl StorageRow for ReadOnlyProbe {
        const TABLE: &'static str = "sc_sqlx_read_only_probe";
        const COLUMNS: &'static [&'static str] = &["id", "value"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];

        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![
                StorageValue::Integer(self.id),
                StorageValue::Integer(self.value),
            ])
        }

        fn decode(_: Vec<StorageValue>) -> Result<Self, StorageError> {
            Err(StorageError::new(
                StorageErrorKind::Other,
                "STO.INVALID_VALUE",
                "read-only probe is used only for writes",
                false,
                "",
            ))
        }
    }
    #[tokio::test]
    #[ignore = "requires SC_SQLX_MYSQL_URL and a real server"]
    async fn held_pool_expires_with_retryable_timeout() {
        let url = std::env::var("SC_SQLX_MYSQL_URL").expect("live database URL required");
        let guard = Duration::from_secs(60);
        let options = MySqlOpenOptions {
            max_connections: 1,
            pool_deadline: Duration::from_secs(10),
            ..Default::default()
        };
        let db = tokio::time::timeout(guard, MySqlDatabase::open(&url, options))
            .await
            .expect("open guard")
            .expect("open pool");
        let held = tokio::time::timeout(guard, db.pool.acquire())
            .await
            .expect("acquire guard")
            .expect("hold only connection");
        tokio::time::pause();
        tokio::time::timeout(
            guard,
            sc_storage::conformance::deadline_failure_is_typed(
                sc_storage::Storage::<sc_storage::conformance::Item>::read_all(&db),
                tokio::time::advance(Duration::from_secs(10)),
                "DBSX.POOL_TIMEOUT",
                true,
            ),
        )
        .await
        .expect("controlled deadline conformance guard");
        tokio::time::resume();
        drop(held);
        tokio::time::timeout(guard, db.pool.close())
            .await
            .expect("close guard");
    }

    #[tokio::test]
    #[ignore = "requires SC_SQLX_MYSQL_URL and a real server"]
    async fn read_only_session_write_is_unavailable() {
        let url = std::env::var("SC_SQLX_MYSQL_URL").expect("live database URL required");
        let db = MySqlDatabase::open(
            &url,
            MySqlOpenOptions {
                max_connections: 1,
                ..Default::default()
            },
        )
        .await
        .expect("open pool");
        let mut connection = db.pool.acquire().await.expect("acquire test session");
        sqlx::query("DROP TABLE IF EXISTS sc_sqlx_read_only_probe")
            .execute(&mut *connection)
            .await
            .expect("remove stale probe table");
        sqlx::query(
            "CREATE TABLE sc_sqlx_read_only_probe (id BIGINT PRIMARY KEY, value BIGINT NOT NULL)",
        )
        .execute(&mut *connection)
        .await
        .expect("create probe table");
        sqlx::query("SET SESSION TRANSACTION READ ONLY")
            .execute(&mut *connection)
            .await
            .expect("make this pooled session read-only");
        drop(connection);

        let error = Storage::<ReadOnlyProbe>::write(&db, &ReadOnlyProbe { id: 1, value: 2 })
            .await
            .expect_err("read-only session refuses the write");
        assert_eq!(error.kind(), StorageErrorKind::Unavailable);

        let mut connection = db.pool.acquire().await.expect("reacquire test session");
        sqlx::query("SET SESSION TRANSACTION READ WRITE")
            .execute(&mut *connection)
            .await
            .expect("restore writable session");
        sqlx::query("DROP TABLE sc_sqlx_read_only_probe")
            .execute(&mut *connection)
            .await
            .expect("remove probe table");
        drop(connection);
        db.pool.close().await;
    }

    #[tokio::test]
    #[ignore = "requires SC_SQLX_MYSQL_URL and a real server"]
    async fn stored_text_value_decoded_as_integer_is_schema_mismatch() {
        let url = std::env::var("SC_SQLX_MYSQL_URL").expect("live database URL required");
        let db = MySqlDatabase::open(&url, MySqlOpenOptions::default())
            .await
            .expect("open pool");
        let mut connection = db.pool.acquire().await.expect("acquire test session");
        sqlx::query("DROP TABLE IF EXISTS sc_sqlx_column_decode_probe")
            .execute(&mut *connection)
            .await
            .expect("remove stale probe table");
        sqlx::query("CREATE TABLE sc_sqlx_column_decode_probe (value VARCHAR(32) NOT NULL)")
            .execute(&mut *connection)
            .await
            .expect("create probe table");
        sqlx::query("INSERT INTO sc_sqlx_column_decode_probe (value) VALUES ('not an integer')")
            .execute(&mut *connection)
            .await
            .expect("store incompatible value");
        let row = sqlx::query("SELECT value FROM sc_sqlx_column_decode_probe")
            .fetch_one(&mut *connection)
            .await
            .expect("read stored value");
        let source = row
            .try_get::<i64, _>("value")
            .expect_err("SQLx cannot decode stored text as an integer");
        let error = crate::error::map_error(source);
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);

        sqlx::query("DROP TABLE sc_sqlx_column_decode_probe")
            .execute(&mut *connection)
            .await
            .expect("remove probe table");
        drop(connection);
        db.pool.close().await;
    }
}
