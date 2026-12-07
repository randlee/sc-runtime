#![cfg(feature = "mysql")]
use sc_runtime_db_sqlx::MySqlStore;
use sqlx::MySqlPool;
use sqlx::mysql::MySqlPoolOptions;
type EngineStore = MySqlStore;
type EnginePoolOptions = MySqlPoolOptions;
const CREATE_STATEMENTS: &[&str] = &[
    "CREATE TABLE conformance_items(id BIGINT PRIMARY KEY,label TEXT NOT NULL,score BIGINT,ratio DOUBLE NOT NULL)",
    "CREATE TABLE conformance_pairs(tenant VARCHAR(191) CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_bin,sequence BIGINT,payload LONGBLOB,PRIMARY KEY(tenant,sequence))",
    "CREATE TABLE conformance_generated(id BIGINT AUTO_INCREMENT PRIMARY KEY,label TEXT NOT NULL)",
];
const NARROW_SQL: &str = "CREATE TABLE narrow_numbers (id INT AUTO_INCREMENT PRIMARY KEY, small SMALLINT NOT NULL, ratio REAL NOT NULL)";
// The generated key cannot be read back as i64, so insert must fail and leave no row.
const UNREADABLE_GENERATED_KEY_SQL: &str = "CREATE TABLE conformance_generated (id BIGINT UNSIGNED AUTO_INCREMENT PRIMARY KEY, label TEXT NOT NULL) AUTO_INCREMENT = 9223372036854775808";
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

include!("support/cases.rs");

#[tokio::test]
async fn transaction_uses_serializable_isolation() {
    use sc_storage::conformance::Item;
    use sc_storage::{StorageError, StorageRow, StorageValue as V, Transactional, Tx};
    struct Isolation(String);
    impl StorageRow for Isolation {
        const TABLE: &'static str = "isolation_probe";
        const COLUMNS: &'static [&'static str] = &["id", "level"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        fn encode(&self) -> Result<Vec<V>, StorageError> {
            Ok(vec![V::Integer(1), V::Text(self.0.clone())])
        }
        fn decode(values: Vec<V>) -> Result<Self, StorageError> {
            match values.as_slice() {
                [V::Integer(1), V::Text(level)] => Ok(Self(level.clone())),
                _ => Err(StorageError::new(
                    sc_storage::StorageErrorKind::Other,
                    "TEST.ISOLATION",
                    "invalid isolation row",
                    false,
                    "check test view",
                )),
            }
        }
    }
    let Some(db) = live_database().await else {
        return;
    };
    let pool = MySqlPoolOptions::new().connect(&db.url()).await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(CREATE_STATEMENTS[0]))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("CREATE VIEW isolation_probe AS SELECT 1 AS id, tx.ISOLATION_LEVEL AS level FROM performance_schema.events_transactions_current tx JOIN performance_schema.threads th ON tx.THREAD_ID = th.THREAD_ID WHERE th.PROCESSLIST_ID = CONNECTION_ID()")
        .execute(&pool).await.unwrap();
    let store = MySqlStore::new(pool);
    let level = store
        .transaction(|tx| {
            Box::pin(async move {
                tx.insert(&Item {
                    id: 7,
                    label: "isolation".into(),
                    score: None,
                    ratio: 1.0,
                })
                .await?;
                Ok(tx
                    .get::<Isolation>(&[V::Integer(1)])
                    .await?
                    .map(|row| row.0))
            })
        })
        .await
        .unwrap();
    assert_eq!(level.as_deref(), Some("SERIALIZABLE"));
    drop(store);
    db.close().await;
}

// MySQL reports a lock wait timeout as error 1205 with SQLSTATE HY000; the
// adapter must classify it by the error number as Unavailable and retryable.
// The lock is held for the whole wait, so the server timeout always fires.
#[tokio::test]
async fn lock_wait_timeout_is_unavailable_and_retryable() {
    use sc_storage::conformance::Item;
    use sc_storage::{StorageErrorKind, Writer};
    let Some(db) = live_database().await else {
        return;
    };
    let admin = MySqlPoolOptions::new().connect(&db.url()).await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(CREATE_STATEMENTS[0]))
        .execute(&admin)
        .await
        .unwrap();
    sqlx::query("INSERT INTO conformance_items VALUES (1,'held',NULL,1.0)")
        .execute(&admin)
        .await
        .unwrap();
    let mut holder = admin.begin().await.unwrap();
    sqlx::query("SELECT id FROM conformance_items WHERE id = 1 FOR UPDATE")
        .fetch_one(&mut *holder)
        .await
        .unwrap();
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|c, _| {
            Box::pin(async move {
                sqlx::query("SET SESSION innodb_lock_wait_timeout = 1")
                    .execute(c)
                    .await
                    .map(|_| ())
            })
        })
        .connect(&db.url())
        .await
        .unwrap();
    let store = MySqlStore::new(pool);
    let error = store
        .upsert(&Item {
            id: 1,
            label: "waiting".into(),
            score: None,
            ratio: 1.0,
        })
        .await
        .unwrap_err();
    assert_eq!(error.kind(), StorageErrorKind::Unavailable, "{error}");
    assert!(error.retryable(), "{error}");
    holder.rollback().await.unwrap();
    drop(store);
    admin.close().await;
    db.close().await;
}
