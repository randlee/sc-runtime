#![cfg(feature = "mysql")]
use sc_runtime_db_sqlx::MySqlStore;
use sqlx::MySqlPool;
use sqlx::mysql::MySqlPoolOptions;
const ACQUIRE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
fn fresh_database_name(prefix: &str) -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    format!(
        "{}_{}_{}",
        prefix,
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}
fn enforce_live_database(result: Result<bool, &'static str>) -> bool {
    result.unwrap_or_else(|error| panic!("{error}"))
}
fn configured_url() -> Option<String> {
    std::env::var("MYSQL_DATABASE_URL")
        .ok()
        .filter(|url| !url.is_empty())
}

fn replace_database(url: &str, database: &str) -> String {
    let (base, query) = match url.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (url, None),
    };
    let scheme_end = base.find("://").map_or(0, |index| index + 3);
    let mut out = match base[scheme_end..].find('/') {
        Some(slash) => format!("{}/{}", &base[..scheme_end + slash], database),
        None => format!("{base}/{database}"),
    };
    if let Some(query) = query {
        out.push('?');
        out.push_str(query);
    }
    out
}

struct Ephemeral {
    admin: MySqlPool,
    name: String,
}

impl Ephemeral {
    async fn create() -> Option<Self> {
        let url = configured_url()?;
        let admin = MySqlPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(ACQUIRE_TIMEOUT)
            .connect(&replace_database(&url, "mysql"))
            .await
            .expect("admin connection");
        let name = fresh_database_name("b6");
        // The name is generated here and checked as an identifier. MySQL
        // cannot bind a database name as a parameter.
        sqlx::query(sqlx::AssertSqlSafe(statement_for_ident(
            "CREATE DATABASE",
            &name,
        )))
        .execute(&admin)
        .await
        .expect("create database");
        Some(Self { admin, name })
    }

    fn url(&self) -> String {
        replace_database(&configured_url().expect("url still set"), &self.name)
    }

    async fn close(self) {
        sqlx::query(sqlx::AssertSqlSafe(statement_for_ident(
            "DROP DATABASE",
            &self.name,
        )))
        .execute(&self.admin)
        .await
        .expect("drop database");
    }
}

fn statement_for_ident(statement: &str, name: &str) -> String {
    assert!(
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| { byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' }),
        "generated database name is an identifier"
    );
    if statement == "CREATE DATABASE" {
        format!("{statement} `{name}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci")
    } else {
        format!("{statement} `{name}`")
    }
}

fn mysql_required() -> bool {
    std::env::var("REQUIRE_MYSQL")
        .ok()
        .is_some_and(|value| value == "1")
}

/// `Ok(true)` runs the live test, `Ok(false)` skips it, and `Err` is the
/// panic text when `REQUIRE_MYSQL=1` and the URL is missing.
fn live_database_gate(url: Option<&str>, required: bool) -> Result<bool, &'static str> {
    let present = url.is_some_and(|value| !value.is_empty());
    if present {
        Ok(true)
    } else if required {
        Err("REQUIRE_MYSQL=1 but MYSQL_DATABASE_URL is unset")
    } else {
        Ok(false)
    }
}

async fn live_database() -> Option<Ephemeral> {
    let url = configured_url();
    if !enforce_live_database(live_database_gate(url.as_deref(), mysql_required())) {
        eprintln!(
            "skipping: MYSQL_DATABASE_URL is unset; set it to run live tests, or REQUIRE_MYSQL=1 to fail instead of skipping"
        );
        return None;
    }
    Ephemeral::create().await
}

#[tokio::test]
async fn shared_storage_conformance_on_live_database() {
    let Some(first) = live_database().await else {
        return;
    };
    let mut databases = vec![first];
    for _ in 1..4 {
        databases.push(Ephemeral::create().await.expect("live database"));
    }
    let mut stores = std::collections::VecDeque::new();
    for db in &databases {
        let pool = MySqlPoolOptions::new()
            .connect(&db.url())
            .await
            .expect("connect conformance database");
        for statement in sc_storage::conformance::MYSQL_CREATE_STATEMENTS {
            sqlx::query(sqlx::AssertSqlSafe(*statement))
                .execute(&pool)
                .await
                .expect("create conformance table");
        }
        stores.push_back(MySqlStore::new(pool));
    }
    let stores = std::sync::Mutex::new(stores);
    let result = sc_storage::conformance::run_async_suite(|| {
        stores.lock().unwrap().pop_front().expect("fresh store")
    })
    .await;
    drop(stores);
    for db in databases {
        db.close().await;
    }
    result.expect("shared storage conformance");
}

#[tokio::test]
async fn narrow_numeric_columns_and_generated_keys_round_trip() {
    use sc_storage::{Reader, StorageError, StorageRow, StorageValue as V, Writer};
    #[derive(Debug, PartialEq)]
    struct Narrow {
        id: i64,
        small: i64,
        ratio: f64,
    }
    impl StorageRow for Narrow {
        const TABLE: &'static str = "narrow_numbers";
        const COLUMNS: &'static [&'static str] = &["id", "small", "ratio"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        const GENERATED_KEY: bool = true;
        fn encode(&self) -> Result<Vec<V>, StorageError> {
            Ok(vec![
                V::Integer(self.id),
                V::Integer(self.small),
                V::Real(self.ratio),
            ])
        }
        fn decode(values: Vec<V>) -> Result<Self, StorageError> {
            match values.as_slice() {
                [V::Integer(id), V::Integer(small), V::Real(ratio)] => Ok(Self {
                    id: *id,
                    small: *small,
                    ratio: *ratio,
                }),
                _ => Err(StorageError::new(
                    sc_storage::StorageErrorKind::Other,
                    "TEST.ROW",
                    "bad narrow row",
                    false,
                    "check values",
                )),
            }
        }
    }
    let Some(db) = live_database().await else {
        return;
    };
    let pool = MySqlPoolOptions::new()
        .connect(&db.url())
        .await
        .expect("connect");
    sqlx::query("CREATE TABLE narrow_numbers (id INT AUTO_INCREMENT PRIMARY KEY, small SMALLINT NOT NULL, ratio REAL NOT NULL)").execute(&pool).await.unwrap();
    let store = MySqlStore::new(pool);
    let key = Writer::<Narrow>::insert(
        &store,
        &Narrow {
            id: 0,
            small: 7,
            ratio: 1.5,
        },
    )
    .await
    .expect("insert");
    assert!(matches!(key.as_slice(), [V::Integer(_)]));
    let row = Reader::<Narrow>::get(&store, &key).await.unwrap().unwrap();
    assert_eq!(row.small, 7);
    assert_eq!(row.ratio, 1.5);
    drop(store);
    db.close().await;
}
