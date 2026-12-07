//! MySQL store for the example widget operation.
//!
//! [`schema::StoreTarget::MysqlUrl`] is a `mysql://` database URL. This crate does not
//! re-export [`EngineStore`] or [`RowRecord`]: the adaptor imports those from
//! the schema crate. It re-exports the open config, the error, and
//! [`WidgetRow`] because a one-store `service` depends on this crate and not
//! on the schema crate.
//!
//! [`EngineStore`] is the adaptor seam (`read_rows` and `write_rows`).
//! [`insert_widget`] and [`get_widget`] are the application functions for this
//! engine. They are not on the trait. A SQLite store writes its own functions
//! and `service` points at those.
//!
//! MySQL uses one pool of [`POOL_SIZE`] connections. Reads and writes share
//! it. There is no write actor and no queue. TLS settings such as `ssl-mode`
//! belong in the database URL. This crate enables sqlx `mysql-rsa` and
//! `tls-rustls-ring-webpki`, so MySQL 8 `caching_sha2_password` can finish
//! without a TLS server, and an `ssl-mode` URL can negotiate TLS. Pool size
//! and acquire timeout are the constants in this crate.
//!
//! Text key columns in externally managed tables need bytewise, no-padding
//! unique indexes. Query collation cannot repair an incompatible unique index.
//!
//! Live tests read `MYSQL_DATABASE_URL` and skip when it is unset.
//! `REQUIRE_MYSQL=1` makes those tests panic instead of skipping. The
//! `store-mysql live SQL` job in `.github/workflows/store-mysql.yml` sets
//! that variable and the URL against a MySQL service, and fails if the suite
//! skips.

use std::time::Duration;

use sc_storage::{Filter, Query, Reader, StorageValue, Transactional, Tx, Writer};
use schema::{EngineStore, RowRecord, StoreTarget, TableName, check_write_limit};
#[cfg(test)]
use sqlx::mysql::MySqlPool;
use sqlx::mysql::MySqlPoolOptions;

#[doc(inline)]
pub use schema::{OpenConfig, StoreCode, StoreError, WidgetId, WidgetRow};

/// Example choice: how many connections the single pool opens.
const POOL_SIZE: u32 = 10;

/// How long a handler waits for a pooled connection before failing.
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

/// MySQL `VARCHAR(255)` primary key, in characters.
///
/// A longer id cannot be stored without widening the column. Widening it to
/// `TEXT` makes MySQL refuse the key (error 1170).
const MAX_WIDGET_ID_CHARS: usize = 255;

/// MySQL `MEDIUMTEXT` byte limit.
///
/// `TEXT` is 64 KiB, which is smaller than the 1 MiB pairing payload. This
/// column is `MEDIUMTEXT` so a legal payload fits.
const MAX_WIDGET_NAME_BYTES: usize = 16_777_215;

/// One MySQL pool on the database named by [`OpenConfig::url`].
#[derive(Debug, Clone)]
pub struct Store {
    #[cfg(test)]
    pool: MySqlPool,
    storage: sc_runtime_db_sqlx::MySqlStore,
}

impl Store {
    /// Returns the storage adapter sharing this store's connection pool.
    pub fn storage(&self) -> &sc_runtime_db_sqlx::MySqlStore {
        &self.storage
    }
}

impl EngineStore for Store {
    fn open(
        cfg: &OpenConfig,
    ) -> impl std::future::Future<Output = Result<Self, StoreError>> + Send {
        Self::connect(cfg)
    }

    async fn read_rows(&self, table: &TableName) -> Result<Vec<RowRecord>, StoreError> {
        table.require_widgets()?;
        let limit = u64::try_from(schema::MAX_PAIRING_ROWS + 1).expect("pairing limit fits u64");
        let widgets =
            Reader::<WidgetRow>::select(&self.storage, &Query::new(Filter::all()).limit(limit))
                .await
                .map_err(StoreError::from)?;
        schema::check_read_limit(&TableName::widgets(), widgets.len())?;
        widgets
            .into_iter()
            .map(|widget| schema::widget_record_from_columns(widget.id.to_string(), widget.name))
            .collect()
    }

    async fn write_rows(&self, table: &TableName, rows: &[RowRecord]) -> Result<(), StoreError> {
        table.require_widgets()?;
        check_write_limit(rows)?;
        let widgets = rows
            .iter()
            .map(|row| {
                if row.table != TableName::widgets() {
                    return Err(StoreError::new(
                        StoreCode::Query,
                        "row table does not match the destination table",
                    ));
                }
                schema::widget_from_payload(&row.payload)
            })
            .collect::<Result<Vec<_>, _>>()?;
        for widget in &widgets {
            Self::check_column_limits(widget.id.as_str(), &widget.name)?;
        }
        self.storage
            .transaction(|tx| {
                let widgets = widgets.clone();
                Box::pin(async move {
                    for widget in &widgets {
                        tx.upsert(widget).await?;
                    }
                    Ok(())
                })
            })
            .await
            .map_err(StoreError::from)
    }
}

/// Opens the database at `config.url` and runs migrations.
///
/// `url` is a `mysql://` database URL. TLS settings such as `ssl-mode` belong
/// in that URL's query. sqlx is built with `mysql-rsa` and
/// `tls-rustls-ring-webpki`, so `caching_sha2_password` can finish when the
/// server has no TLS, and `ssl-mode` can negotiate TLS. Pool size
/// ([`POOL_SIZE`]) and the acquire timeout ([`ACQUIRE_TIMEOUT`]) are constants
/// in this consumer-owned crate, not URL parameters. A filesystem path is
/// rejected.
///
/// # Examples
///
/// ```no_run
/// use store_mysql::{OpenConfig, open};
///
/// # async fn demo() -> Result<(), store_mysql::StoreError> {
/// let store = open(&OpenConfig::mysql("mysql://localhost/widgets")).await?;
/// let row = store_mysql::insert_widget(&store, "bolt").await?;
/// let loaded = store_mysql::get_widget(&store, &row.id).await?;
/// assert!(loaded.is_some());
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns [`StoreCode::Connection`] when `url` is not a MySQL URL or a pool
/// cannot be opened, [`StoreCode::Unavailable`] when the pool or engine is
/// temporarily unavailable, and [`StoreCode::Migration`] when a migration fails.
pub async fn open(config: &OpenConfig) -> Result<Store, StoreError> {
    Store::connect(config).await
}

/// Inserts one widget and returns the stored row.
///
/// Duplicate names are allowed. The identifier is generated in Rust before
/// the row is written.
///
/// # Errors
///
/// Returns [`StoreCode::Query`] when the insert fails, the name exceeds the
/// `MEDIUMTEXT` limit, or the generated id exceeds the 255-character limit,
/// [`StoreCode::Conflict`] when a constraint rejects it, and
/// [`StoreCode::Unavailable`] when the pool or engine is temporarily unavailable.
pub async fn insert_widget(store: &Store, name: &str) -> Result<WidgetRow, StoreError> {
    store.insert_widget(name).await
}

/// Reads one widget by id.
///
/// `id` is a [`WidgetId`] or any other column text, including a value the
/// application newtype already validated.
///
/// # Errors
///
/// Returns [`StoreCode::Query`] when the query fails and
/// [`StoreCode::Unavailable`] when the pool or engine is temporarily unavailable.
pub async fn get_widget(
    store: &Store,
    id: impl AsRef<str>,
) -> Result<Option<WidgetRow>, StoreError> {
    store.get_widget(id).await
}

/// Deletes one widget by id and reports whether a row was removed.
///
/// # Errors
///
/// Returns a mapped store error when the delete statement fails.
pub async fn delete_widget(store: &Store, id: &str) -> Result<bool, StoreError> {
    Writer::<WidgetRow>::delete(&store.storage, &[StorageValue::Text(id.to_owned())])
        .await
        .map_err(StoreError::from)
}

/// Checks that the pool can run a statement.
///
/// # Errors
///
/// Returns [`StoreCode::Query`] when the probe statement fails, and
/// [`StoreCode::Unavailable`] when the pool times out.
pub async fn probe(store: &Store) -> Result<(), StoreError> {
    Reader::<WidgetRow>::count(&store.storage, &Filter::all())
        .await
        .map(|_| ())
        .map_err(StoreError::from)
}

impl Store {
    /// Rejects an id or name the `widgets` columns cannot store.
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::Query`] when `id` is longer than
    /// [`MAX_WIDGET_ID_CHARS`] or `name` is longer than [`MAX_WIDGET_NAME_BYTES`].
    fn check_column_limits(id: &str, name: &str) -> Result<(), StoreError> {
        let id_chars = id.chars().count();
        if id_chars > MAX_WIDGET_ID_CHARS {
            return Err(StoreError::new(
                StoreCode::Query,
                format!(
                    "widget id of {id_chars} characters exceeds the {MAX_WIDGET_ID_CHARS}-character limit"
                ),
            ));
        }
        if name.len() > MAX_WIDGET_NAME_BYTES {
            return Err(StoreError::new(
                StoreCode::Query,
                format!(
                    "widget name of {} bytes exceeds the MEDIUMTEXT limit of {MAX_WIDGET_NAME_BYTES}",
                    name.len()
                ),
            ));
        }
        Ok(())
    }

    fn require_mysql_url(url: &str) -> Result<(), StoreError> {
        if url.starts_with("mysql://") {
            Ok(())
        } else {
            Err(StoreError::new(
                StoreCode::Connection,
                "mysql OpenConfig.url must be a mysql:// database URL",
            ))
        }
    }

    /// Opens the database at `config.url` and runs migrations.
    ///
    /// `url` is a `mysql://` database URL. TLS settings such as `ssl-mode` belong
    /// in that URL's query. sqlx is built with `mysql-rsa` and
    /// `tls-rustls-ring-webpki`, so `caching_sha2_password` can finish when the
    /// server has no TLS, and `ssl-mode` can negotiate TLS. Pool size
    /// ([`POOL_SIZE`]) and the acquire timeout ([`ACQUIRE_TIMEOUT`]) are constants
    /// in this consumer-owned crate, not URL parameters. A filesystem path is
    /// rejected.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use store_mysql::{OpenConfig, open};
    ///
    /// # async fn demo() -> Result<(), store_mysql::StoreError> {
    /// let store = open(&OpenConfig::mysql("mysql://localhost/widgets")).await?;
    /// let row = store_mysql::insert_widget(&store, "bolt").await?;
    /// let loaded = store_mysql::get_widget(&store, &row.id).await?;
    /// assert!(loaded.is_some());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::Connection`] when `url` is not a MySQL URL or a pool
    /// cannot be opened, [`StoreCode::Unavailable`] when a pool acquire times out,
    /// the pool is closed, the driver reports an I/O failure, or MySQL returns
    /// SQLSTATE `40001`, `08S01`, or `08004` (or error number 1040, 1205, 1213,
    /// 2006, or 2013), and [`StoreCode::Migration`] when a migration fails.
    async fn connect(config: &OpenConfig) -> Result<Store, StoreError> {
        let StoreTarget::MysqlUrl(url) = &config.target else {
            return Err(StoreError::new(
                StoreCode::Connection,
                "mysql OpenConfig must be a mysql:// database URL",
            ));
        };
        Self::require_mysql_url(url)?;
        let pool = MySqlPoolOptions::new()
            .max_connections(POOL_SIZE)
            .acquire_timeout(ACQUIRE_TIMEOUT)
            .connect(url)
            .await
            .map_err(|err| {
                StoreError::new(
                    StoreCode::Connection,
                    schema::redact_url_credentials(&err.to_string()),
                )
            })?;
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|err| {
                StoreError::new(
                    StoreCode::Migration,
                    schema::redact_url_credentials(&err.to_string()),
                )
            })?;
        let storage = sc_runtime_db_sqlx::MySqlStore::new(pool.clone());
        Ok(Store {
            #[cfg(test)]
            pool,
            storage,
        })
    }

    /// Inserts one widget and returns the stored row.
    ///
    /// Duplicate names are allowed. The identifier is generated in Rust before
    /// the row is written.
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::Query`] when the insert fails, the name exceeds the
    /// `MEDIUMTEXT` limit, or the generated id exceeds the 255-character limit,
    /// [`StoreCode::Conflict`] when a constraint rejects it, and
    /// [`StoreCode::Unavailable`] when the pool or engine is temporarily unavailable.
    async fn insert_widget(&self, name: &str) -> Result<WidgetRow, StoreError> {
        let row = WidgetRow {
            id: WidgetId::from_column(uuid::Uuid::new_v4().to_string()),
            name: name.to_owned(),
        };
        Self::check_column_limits(row.id.as_str(), &row.name)?;
        Writer::<WidgetRow>::insert(&self.storage, &row)
            .await
            .map_err(StoreError::from)?;
        Ok(row)
    }

    /// Reads one widget by id.
    ///
    /// `id` is a [`WidgetId`] or any other column text, including a value the
    /// application newtype already validated.
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::Query`] when the query fails and
    /// [`StoreCode::Unavailable`] when the pool or engine is temporarily unavailable.
    async fn get_widget(&self, id: impl AsRef<str>) -> Result<Option<WidgetRow>, StoreError> {
        Reader::<WidgetRow>::get(&self.storage, &[StorageValue::Text(id.as_ref().to_owned())])
            .await
            .map_err(StoreError::from)
    }

    /// Counts widgets.
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::Query`] when the query fails.
    #[cfg(test)]
    async fn count_widgets(&self) -> Result<u64, StoreError> {
        let count = Reader::<WidgetRow>::count(&self.storage, &Filter::all())
            .await
            .map_err(StoreError::from)?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    mod shared {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../schema/tests/support/store_helpers.rs"
        ));
    }
    mod contract {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../schema/tests/support/engine_store_contract.rs"
        ));
    }
    use shared::{
        enforce_live_database, fresh_database_name, is_uuid, replace_database, statement_for_ident,
    };

    use super::*;
    use schema::MAX_ROW_PAYLOAD_BYTES;
    use sqlx::mysql::MySqlPoolOptions;

    const MYSQL_CREATE_STATEMENTS: &[&str] = &[
        "CREATE TABLE conformance_items(id BIGINT PRIMARY KEY,label TEXT NOT NULL,score BIGINT,ratio DOUBLE NOT NULL)",
        "CREATE TABLE conformance_pairs(tenant VARCHAR(191) CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_bin,sequence BIGINT,payload LONGBLOB,PRIMARY KEY(tenant,sequence))",
        "CREATE TABLE conformance_generated(id BIGINT AUTO_INCREMENT PRIMARY KEY,label TEXT NOT NULL)",
    ];

    fn configured_url() -> Option<String> {
        std::env::var("MYSQL_DATABASE_URL")
            .ok()
            .filter(|url| !url.is_empty())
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
                '`',
                " CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci",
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
                '`',
                "",
            )))
            .execute(&self.admin)
            .await
            .expect("drop database");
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
        shared::live_database_gate(
            url,
            required,
            "REQUIRE_MYSQL=1 but MYSQL_DATABASE_URL is unset",
        )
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
    async fn engine_store_contract() {
        let Some(db) = live_database().await else {
            return;
        };
        contract::run::<Store>(&OpenConfig::mysql(db.url())).await;
        db.close().await;
    }

    #[tokio::test]
    async fn upsert_does_not_replace_a_different_primary_key_on_unique_conflict() {
        use sc_storage::conformance::Item;
        use sc_storage::{Filter, Reader, StorageValue, Writer};
        let Some(db) = live_database().await else {
            return;
        };
        let pool = MySqlPoolOptions::new()
            .connect(&db.url())
            .await
            .expect("connect");
        sqlx::query(sqlx::AssertSqlSafe(MYSQL_CREATE_STATEMENTS[0]))
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE UNIQUE INDEX unique_label ON conformance_items(label(64))")
            .execute(&pool)
            .await
            .unwrap();
        let store = sc_runtime_db_sqlx::MySqlStore::new(pool);
        let first = Item {
            id: 1,
            label: "same".into(),
            score: None,
            ratio: 1.0,
        };
        let other = Item {
            id: 2,
            label: "same".into(),
            score: Some(8),
            ratio: 2.0,
        };
        Writer::<Item>::insert(&store, &first).await.unwrap();
        let error = Writer::<Item>::upsert(&store, &other)
            .await
            .expect_err("secondary uniqueness must fail");
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::Constraint);
        assert!(
            Reader::<Item>::get(&store, &[StorageValue::Integer(2)])
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            Reader::<Item>::get(&store, &[StorageValue::Integer(1)])
                .await
                .unwrap(),
            Some(first)
        );
        assert_eq!(
            Reader::<Item>::count(&store, &Filter::all()).await.unwrap(),
            1
        );
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn widget_schema_keeps_distinct_text_key_bytes() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::mysql(db.url())).await.expect("open");
        for id in ["A", "a", "A "] {
            sqlx::query("INSERT INTO widgets (id, name) VALUES (?, ?)")
                .bind(id)
                .bind("name")
                .execute(&store.pool)
                .await
                .expect("distinct key");
        }
        let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM widgets")
            .fetch_one(&store.pool)
            .await
            .unwrap();
        assert_eq!(rows, 3);
        // The typed adapter operates on the same migrated pool as the widget API.
        sqlx::query(sqlx::AssertSqlSafe(MYSQL_CREATE_STATEMENTS[0]))
            .execute(&store.pool)
            .await
            .unwrap();
        sc_storage::Writer::<sc_storage::conformance::Item>::insert(
            store.storage(),
            &sc_storage::conformance::Item {
                id: 19,
                label: "shared".into(),
                score: None,
                ratio: 1.0,
            },
        )
        .await
        .unwrap();
        let stored: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM conformance_items")
            .fetch_one(&store.pool)
            .await
            .unwrap();
        assert_eq!(stored, 1);
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn text_comparison_and_order_use_bytes() {
        use sc_storage::conformance::Item;
        use sc_storage::{Dir, Filter, Query, Reader, StorageValue, Writer};
        let Some(db) = live_database().await else {
            return;
        };
        let pool = MySqlPoolOptions::new()
            .connect(&db.url())
            .await
            .expect("connect");
        sqlx::query(sqlx::AssertSqlSafe(MYSQL_CREATE_STATEMENTS[0]))
            .execute(&pool)
            .await
            .unwrap();
        let store = sc_runtime_db_sqlx::MySqlStore::new(pool);
        for (id, label) in [(1, "a"), (2, "A"), (3, "é"), (4, "A ")] {
            Writer::<Item>::insert(
                &store,
                &Item {
                    id,
                    label: label.into(),
                    score: None,
                    ratio: 1.0,
                },
            )
            .await
            .unwrap();
        }
        let only = Reader::<Item>::select(
            &store,
            &Query::new(Filter::all().eq("label", StorageValue::Text("A".into()))),
        )
        .await
        .unwrap();
        assert_eq!(only.iter().map(|row| row.id).collect::<Vec<_>>(), [2]);
        let rows =
            Reader::<Item>::select(&store, &Query::new(Filter::all()).order("label", Dir::Asc))
                .await
                .unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["A", "A ", "a", "é"]
        );
        drop(store);
        db.close().await;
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
            for statement in MYSQL_CREATE_STATEMENTS {
                sqlx::query(sqlx::AssertSqlSafe(*statement))
                    .execute(&pool)
                    .await
                    .expect("create conformance table");
            }
            stores.push_back(sc_runtime_db_sqlx::MySqlStore::new(pool));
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

    #[test]
    fn column_limits_reject_an_id_over_255_characters() {
        let ok_id = "a".repeat(MAX_WIDGET_ID_CHARS);
        assert!(Store::check_column_limits(&ok_id, "bolt").is_ok());
        let wide = "é".repeat(MAX_WIDGET_ID_CHARS);
        assert!(Store::check_column_limits(&wide, "bolt").is_ok());

        let id = "a".repeat(MAX_WIDGET_ID_CHARS + 1);
        let err = Store::check_column_limits(&id, "bolt").expect_err("id");
        assert_eq!(err.code, StoreCode::Query);
        assert!(!err.is_retryable());
        assert!(err.message.contains("255-character limit"));
        assert!(std::error::Error::source(&err).is_none());

        let name = "n".repeat(MAX_WIDGET_NAME_BYTES + 1);
        let err = Store::check_column_limits("abc", &name).expect_err("name");
        assert_eq!(err.code, StoreCode::Query);
        assert!(err.message.contains("MEDIUMTEXT"));
        assert!(!err.is_retryable());
    }

    #[test]
    fn widgets_migration_uses_binary_ids_and_mediumtext() {
        let sql = include_str!("../migrations/0001_widgets.sql");
        assert!(sql.contains("VARCHAR(255)"));
        assert!(sql.contains("utf8mb4_0900_bin"));
        assert!(sql.contains("MEDIUMTEXT"));
        let workspace = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let output = std::process::Command::new("cargo")
            .current_dir(&workspace)
            .args([
                "tree",
                "--locked",
                "--offline",
                "--manifest-path",
                "Cargo.toml",
                "-p",
                env!("CARGO_PKG_NAME"),
                "-e",
                "features",
                "--format",
                "{p} [{f}]",
            ])
            .output()
            .expect("cargo tree is available for the generated workspace");
        assert!(
            output.status.success(),
            "cargo tree failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let tree = String::from_utf8(output.stdout).expect("cargo tree output is UTF-8");
        let sqlx = tree
            .lines()
            .filter(|line| line.contains("sqlx v0.9."))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!sqlx.is_empty(), "sqlx 0.9.0 is resolved:\n{tree}");
        assert!(sqlx.contains("mysql-rsa"), "MySQL RSA is enabled:\n{sqlx}");
        assert!(
            sqlx.contains("tls-rustls-ring-webpki"),
            "MySQL rustls support is enabled:\n{sqlx}"
        );
    }

    #[test]
    fn read_rows_rejects_payload_over_one_mib() {
        let name = "n".repeat(MAX_ROW_PAYLOAD_BYTES);
        let err = schema::widget_record_from_columns("id".to_owned(), name).expect_err("payload");
        assert_eq!(err.code, StoreCode::Query);
        assert!(!err.is_retryable());
        assert!(err.message.contains("exceeds the limit"));

        let record = schema::widget_record_from_columns("abc".to_owned(), "bolt".to_owned())
            .expect("record");
        assert!(record.payload.len() <= MAX_ROW_PAYLOAD_BYTES);
        assert_eq!(record.table, schema::WIDGETS_TABLE);
    }

    #[test]
    fn require_mysql_skips_unless_forced() {
        assert!(!live_database_gate(None, false).expect("skip"));
        assert!(live_database_gate(Some("mysql://localhost/widgets"), false).expect("present"));
        assert_eq!(
            live_database_gate(Some(""), true).expect_err("empty"),
            "REQUIRE_MYSQL=1 but MYSQL_DATABASE_URL is unset"
        );
    }

    #[test]
    #[should_panic(expected = "REQUIRE_MYSQL=1 but MYSQL_DATABASE_URL is unset")]
    fn require_mysql_panics_when_the_url_is_unset() {
        enforce_live_database(live_database_gate(None, true));
    }

    #[tokio::test]
    async fn open_rejects_a_non_mysql_url() {
        for url in ["widgets.db", "", "postgres://localhost/widgets"] {
            let err = open(&OpenConfig::mysql(url)).await.expect_err("open");
            assert_eq!(err.code, StoreCode::Connection);
            assert!(err.to_string().starts_with("Connection:"));
            assert!(std::error::Error::source(&err).is_none());
            assert!(!err.is_retryable());
        }
    }

    #[tokio::test]
    async fn open_failure_uses_connection_code() {
        let err = open(&OpenConfig::mysql("mysql://localhost:not-a-port/widgets"))
            .await
            .expect_err("open");
        assert_eq!(err.code, StoreCode::Connection);
        assert!(err.to_string().starts_with("Connection:"));
        assert!(std::error::Error::source(&err).is_none());
        assert!(!err.is_retryable());
    }

    #[tokio::test]
    async fn open_does_not_echo_url_credentials() {
        let err = open(&OpenConfig::mysql(
            "mysql://widget_user:super-secret-password@localhost:not-a-port/widgets",
        ))
        .await
        .expect_err("open");
        assert_eq!(err.code, StoreCode::Connection);
        assert!(!err.message.contains("super-secret-password"));
        assert!(!err.to_string().contains("super-secret-password"));
        assert!(!err.is_retryable());
    }

    #[tokio::test]
    async fn fresh_database_assigns_uuid() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::mysql(db.url())).await.expect("open");
        let row = store.insert_widget("bolt").await.expect("insert");
        assert!(is_uuid(row.id.as_str()), "{}", row.id.as_str());
        let loaded = store.get_widget(&row.id).await.expect("get");
        assert_eq!(loaded.expect("row").name, "bolt");
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn delete_widget_removes_only_the_requested_row_and_is_idempotent() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::mysql(db.url())).await.expect("open");
        let first = insert_widget(&store, "first").await.expect("first");
        let second = insert_widget(&store, "second").await.expect("second");
        assert!(
            delete_widget(&store, first.id.as_str())
                .await
                .expect("delete")
        );
        assert!(
            get_widget(&store, first.id.as_str())
                .await
                .expect("get")
                .is_none()
        );
        assert!(
            get_widget(&store, second.id.as_str())
                .await
                .expect("get")
                .is_some()
        );
        assert!(
            !delete_widget(&store, first.id.as_str())
                .await
                .expect("delete again")
        );
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn empty_database_migrates() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::mysql(db.url())).await.expect("open");
        assert_eq!(store.count_widgets().await.expect("count"), 0);
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn concurrent_inserts_do_not_lock() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::mysql(db.url())).await.expect("open");
        let mut tasks = Vec::new();
        for index in 0..100 {
            let store = store.clone();
            tasks.push(tokio::spawn(async move {
                store.insert_widget(&format!("widget-{index}")).await
            }));
        }
        for task in tasks {
            let row = task.await.expect("join").expect("insert");
            assert!(!row.id.is_empty());
        }
        assert_eq!(store.count_widgets().await.expect("count"), 100);
        drop(store);
        db.close().await;
    }
}
