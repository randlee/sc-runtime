#![cfg(any(feature = "mysql", feature = "postgres"))]

use sc_storage::{StorageRow, StorageValue};

#[derive(Debug)]
struct PoolProbe;

impl StorageRow for PoolProbe {
    const TABLE: &'static str = "pool_probe";
    const COLUMNS: &'static [&'static str] = &["id"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<StorageValue>, sc_error::Error> {
        Ok(vec![StorageValue::Integer(1)])
    }

    fn decode(values: Vec<StorageValue>) -> Result<Self, sc_error::Error> {
        match values.as_slice() {
            [StorageValue::Integer(1)] => Ok(Self),
            _ => Err(sc_storage::codes::other("invalid pool probe")),
        }
    }
}

#[cfg(feature = "postgres")]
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
async fn postgres_zero_pool_deadline_is_retryable() {
    use sc_runtime_db_sqlx::PostgresStore;
    use sc_storage::Reader;
    use sqlx::postgres::PgPoolOptions;

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "postgres://user:pass@{}/db?sslmode=disable",
        listener.local_addr().unwrap()
    );
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::ZERO)
        .connect_lazy(&url)
        .expect("parse PostgreSQL URL");
    let store = PostgresStore::new(pool.clone());

    let error = Reader::<PoolProbe>::get(&store, &[StorageValue::Integer(1)])
        .await
        .expect_err("pool must reach its configured deadline");
    assert_eq!(error.code(), sc_storage::codes::TIMEOUT);
    assert!(
        error
            .fields()
            .details
            .contains(&("adapter_code", "STO.SQLX".into()))
    );
    assert!(
        error
            .to_string()
            .contains(&sqlx::Error::PoolTimedOut.to_string())
    );
    assert!(sc_storage::StorageError::of(&error).unwrap().retryable());

    pool.close().await;
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn mysql_zero_pool_deadline_is_retryable() {
    use sc_runtime_db_sqlx::MySqlStore;
    use sc_storage::Reader;
    use sqlx::mysql::MySqlPoolOptions;

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("mysql://user:pass@{}/db", listener.local_addr().unwrap());
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::ZERO)
        .connect_lazy(&url)
        .expect("parse MySQL URL");
    let store = MySqlStore::new(pool.clone());

    let error = Reader::<PoolProbe>::get(&store, &[StorageValue::Integer(1)])
        .await
        .expect_err("pool must reach its configured deadline");
    assert_eq!(error.code(), sc_storage::codes::TIMEOUT);
    assert!(
        error
            .fields()
            .details
            .contains(&("adapter_code", "STO.SQLX".into()))
    );
    assert!(
        error
            .to_string()
            .contains(&sqlx::Error::PoolTimedOut.to_string())
    );
    assert!(sc_storage::StorageError::of(&error).unwrap().retryable());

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
