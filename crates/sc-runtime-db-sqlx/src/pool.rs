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
    /// Maximum wait for each schema registration lock.
    pub schema_lock_wait: Duration,
    /// Maximum retries following a serialization conflict.
    pub serialization_retries: u32,
}
#[cfg(feature = "postgres")]
impl Default for PostgresOpenOptions {
    fn default() -> Self {
        Self {
            pool_deadline: Duration::from_secs(10),
            max_connections: 5,
            schema_lock_wait: Duration::from_secs(10),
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
    pub(crate) schema_lock_wait: Duration,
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
            schema_lock_wait: options.schema_lock_wait,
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
    fn options_expose_pool_deadline() {
        assert_eq!(
            PostgresOpenOptions::default().schema_lock_wait,
            Duration::from_secs(10)
        );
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
    use sc_storage::StorageErrorKind;
    use std::future::{Future, poll_fn};
    use std::task::Poll;
    #[tokio::test]
    #[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
    async fn held_pool_expires_with_retryable_timeout() {
        let url = std::env::var("SC_SQLX_POSTGRES_URL").expect("SC_SQLX_POSTGRES_URL is required");
        let options = PostgresOpenOptions {
            max_connections: 1,
            pool_deadline: Duration::from_secs(10),
            ..Default::default()
        };
        let db = tokio::time::timeout(
            Duration::from_secs(60),
            PostgresDatabase::open(&url, options),
        )
        .await
        .expect("pool open guard")
        .expect("open live pool");
        let mut held = tokio::time::timeout(Duration::from_secs(60), db.pool.acquire())
            .await
            .expect("connection acquisition guard")
            .expect("hold only connection");
        let schema = format!("sqlx_pool_{}", std::process::id());
        tokio::time::timeout(
            Duration::from_secs(60),
            sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA \"{schema}\"")))
                .execute(&mut *held),
        )
        .await
        .expect("schema creation guard")
        .expect("create isolated schema");
        let (release, released) = tokio::sync::oneshot::channel::<()>();
        let holder = tokio::spawn(async move {
            tokio::time::timeout(Duration::from_secs(60), released)
                .await
                .expect("pool release signal guard")
                .expect("pool release signal");
            sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA \"{schema}\"")))
                .execute(&mut *held)
                .await
                .expect("drop isolated schema");
        });
        tokio::time::pause();
        let mut acquire = Box::pin(db.pool.acquire());
        poll_fn(|cx| {
            assert!(matches!(acquire.as_mut().poll(cx), Poll::Pending));
            Poll::Ready(())
        })
        .await;
        tokio::time::advance(Duration::from_secs(10)).await;
        let e = map_error(acquire.await.expect_err("held pool must expire"));
        assert_eq!(e.kind(), StorageErrorKind::Timeout);
        assert!(e.retryable());
        tokio::time::resume();
        release.send(()).expect("release held connection");
        tokio::time::timeout(Duration::from_secs(60), holder)
            .await
            .expect("holder completion guard")
            .expect("holder task");
        tokio::time::timeout(Duration::from_secs(60), db.pool.close())
            .await
            .expect("pool close guard");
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
    /// Maximum wait for each schema registration lock.
    pub schema_lock_wait: Duration,
    /// Maximum retries following a serialization conflict.
    pub serialization_retries: u32,
}
#[cfg(feature = "mysql")]
impl Default for MySqlOpenOptions {
    fn default() -> Self {
        Self {
            pool_deadline: Duration::from_secs(10),
            max_connections: 5,
            schema_lock_wait: Duration::from_secs(10),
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
    pub(crate) schema_lock_wait: Duration,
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
            schema_lock_wait: options.schema_lock_wait,
        })
    }
}

#[cfg(all(test, feature = "mysql"))]
mod mysql_options_tests {
    use super::*;
    #[test]
    fn pool_deadline_can_be_set_and_read() {
        assert_eq!(
            MySqlOpenOptions::default().schema_lock_wait,
            Duration::from_secs(10)
        );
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
    use sc_storage::StorageErrorKind;
    use std::future::{Future, poll_fn};
    use std::task::Poll;
    #[tokio::test]
    #[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
    async fn held_pool_expires_with_retryable_timeout() {
        let url = std::env::var("SC_SQLX_MYSQL_URL").expect("SC_SQLX_MYSQL_URL is required");
        let options = MySqlOpenOptions {
            max_connections: 1,
            pool_deadline: Duration::from_secs(10),
            ..Default::default()
        };
        let db = tokio::time::timeout(Duration::from_secs(60), MySqlDatabase::open(&url, options))
            .await
            .expect("pool open guard")
            .expect("open live pool");
        let mut held = tokio::time::timeout(Duration::from_secs(60), db.pool.acquire())
            .await
            .expect("connection acquisition guard")
            .expect("hold only connection");
        let schema = format!("mysql_pool_{}", std::process::id());
        tokio::time::timeout(
            Duration::from_secs(60),
            sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA `{schema}`")))
                .execute(&mut *held),
        )
        .await
        .expect("schema creation guard")
        .expect("create isolated schema");
        let (release, released) = tokio::sync::oneshot::channel::<()>();
        let holder = tokio::spawn(async move {
            tokio::time::timeout(Duration::from_secs(60), released)
                .await
                .expect("pool release signal guard")
                .expect("pool release signal");
            sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA `{schema}`")))
                .execute(&mut *held)
                .await
                .expect("drop isolated schema");
        });
        tokio::time::pause();
        let mut acquire = Box::pin(db.pool.acquire());
        poll_fn(|cx| {
            assert!(matches!(acquire.as_mut().poll(cx), Poll::Pending));
            Poll::Ready(())
        })
        .await;
        tokio::time::advance(Duration::from_secs(10)).await;
        let e = map_error(acquire.await.expect_err("held pool must expire"));
        assert_eq!(e.kind(), StorageErrorKind::Timeout);
        assert!(e.retryable());
        tokio::time::resume();
        release.send(()).expect("release held connection");
        tokio::time::timeout(Duration::from_secs(60), holder)
            .await
            .expect("holder completion guard")
            .expect("holder task");
        tokio::time::timeout(Duration::from_secs(60), db.pool.close())
            .await
            .expect("pool close guard");
    }
}
