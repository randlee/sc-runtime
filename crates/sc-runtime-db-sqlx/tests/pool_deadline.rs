#![cfg(any(feature = "mysql", feature = "postgres"))]

use sc_storage::{StorageError, StorageRow, StorageValue};

#[derive(Debug)]
struct PoolProbe;

impl StorageRow for PoolProbe {
    const TABLE: &'static str = "pool_probe";
    const COLUMNS: &'static [&'static str] = &["id"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![StorageValue::Integer(1)])
    }

    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match values.as_slice() {
            [StorageValue::Integer(1)] => Ok(Self),
            _ => Err(StorageError::new(
                sc_storage::StorageErrorKind::Other,
                "TEST.POOL_PROBE",
                "invalid pool probe",
                false,
                "fix the test input",
            )),
        }
    }
}

fn database_url(url_name: &str, required_name: &str) -> Option<String> {
    let url = std::env::var(url_name).ok().filter(|url| !url.is_empty());
    if url.is_some() {
        return url;
    }
    if std::env::var(required_name).is_ok_and(|value| value == "1") {
        panic!("{required_name}=1 but {url_name} is unset");
    }
    eprintln!("skipping: {url_name} is unset");
    None
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn postgres_pool_deadline_is_retryable_when_every_connection_is_held() {
    use sc_runtime_db_sqlx::PostgresStore;
    use sc_storage::{Reader, StorageErrorKind};
    use sqlx::postgres::PgPoolOptions;

    let Some(url) = database_url("POSTGRES_DATABASE_URL", "REQUIRE_POSTGRES") else {
        return;
    };
    let deadline = std::time::Duration::from_millis(250);
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(deadline)
        .connect(&url)
        .await
        .expect("connect PostgreSQL pool");
    let held = pool.acquire().await.expect("hold only pool connection");
    let store = PostgresStore::new(pool.clone());

    let error = Reader::<PoolProbe>::get(&store, &[StorageValue::Integer(1)])
        .await
        .expect_err("exhausted pool must reach its configured deadline");
    assert_eq!(error.kind(), StorageErrorKind::Unavailable);
    assert!(error.retryable());

    drop(held);
    pool.close().await;
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn mysql_pool_deadline_is_retryable_when_every_connection_is_held() {
    use sc_runtime_db_sqlx::MySqlStore;
    use sc_storage::{Reader, StorageErrorKind};
    use sqlx::mysql::MySqlPoolOptions;

    let Some(url) = database_url("MYSQL_DATABASE_URL", "REQUIRE_MYSQL") else {
        return;
    };
    let deadline = std::time::Duration::from_millis(250);
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(deadline)
        .connect(&url)
        .await
        .expect("connect MySQL pool");
    let held = pool.acquire().await.expect("hold only pool connection");
    let store = MySqlStore::new(pool.clone());

    let error = Reader::<PoolProbe>::get(&store, &[StorageValue::Integer(1)])
        .await
        .expect_err("exhausted pool must reach its configured deadline");
    assert_eq!(error.kind(), StorageErrorKind::Unavailable);
    assert!(error.retryable());

    drop(held);
    pool.close().await;
}

// The postgres feature must carry a TLS backend so a URL's sslmode is honoured.
// Without one, sqlx refuses sslmode=require before it reaches the server.
#[cfg(feature = "postgres")]
#[tokio::test]
async fn postgres_sslmode_require_reaches_tls_negotiation() {
    let Some(url) = database_url("POSTGRES_DATABASE_URL", "REQUIRE_POSTGRES") else {
        return;
    };
    let separator = if url.contains('?') { '&' } else { '?' };
    let result = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&format!("{url}{separator}sslmode=require"))
        .await;
    if let Err(error) = result {
        assert!(
            !error.to_string().contains("without TLS support"),
            "{error}"
        );
    }
}
