//! Postgres store for the example widget operation.
//!
//! [`schema::StoreTarget::PostgresUrl`] is a `postgres://` or `postgresql://` database URL.
//! This crate does not re-export [`EngineStore`] or [`RowRecord`]: the adaptor
//! imports those from the schema crate. It re-exports the open config, the
//! error, and [`WidgetRow`] because a one-store `service` depends on this
//! crate and not on the schema crate.
//!
//! [`EngineStore`] is the adaptor seam (`read_rows` and `write_rows`).
//! [`insert_widget`] and [`get_widget`] are the application functions for this
//! engine. They are not on the trait. A SQLite store writes its own functions
//! and `service` points at those.
//!
//! Postgres uses one pool of [`POOL_SIZE`] connections. Reads and writes share
//! it. There is no write actor and no queue. TLS settings such as `sslmode`
//! belong in the database URL. Pool size and acquire timeout are the constants
//! in this crate.
//!
//! Text key columns in externally managed tables need bytewise, no-padding
//! unique indexes. Query collation cannot repair an incompatible unique index.
//!
//! Live tests read `POSTGRES_DATABASE_URL` and skip when it is unset.
//! `REQUIRE_POSTGRES=1` makes those tests panic instead of skipping. The
//! `store-postgres live SQL` job in `.github/workflows/store-postgres.yml`
//! sets that variable and the URL against a Postgres service, and fails if
//! the suite skips. Sibling engine crates copy the same switch,
//! `REQUIRE_<ENGINE>=1`.

use std::time::Duration;

use sc_storage::{Filter, Query, Reader, StorageValue, Transactional, Tx, Writer};
use schema::{EngineStore, RowRecord, StoreTarget, TableName, check_write_limit};
#[cfg(test)]
use sqlx::postgres::PgPool;
use sqlx::postgres::PgPoolOptions;

#[doc(inline)]
pub use schema::{OpenConfig, StoreError, WidgetId, WidgetRow};

/// Example choice: how many connections the single pool opens.
const POOL_SIZE: u32 = 10;

/// How long a handler waits for a pooled connection before failing.
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

/// One Postgres pool on the database named by [`OpenConfig::url`].
#[derive(Debug, Clone)]
pub struct Store {
    #[cfg(test)]
    pool: PgPool,
    storage: sc_runtime_db_sqlx::PostgresStore,
}

impl Store {
    /// Returns the storage adapter sharing this store's connection pool.
    pub fn storage(&self) -> &sc_runtime_db_sqlx::PostgresStore {
        &self.storage
    }
}

impl EngineStore for Store {
    fn open(
        cfg: &OpenConfig,
    ) -> impl std::future::Future<Output = Result<Self, sc_error::Error>> + Send {
        Self::connect(cfg)
    }

    async fn read_rows(&self, table: &TableName) -> Result<Vec<RowRecord>, sc_error::Error> {
        table.require_widgets()?;
        let limit = u64::try_from(schema::MAX_PAIRING_ROWS + 1).expect("pairing limit fits u64");
        let widgets =
            Reader::<WidgetRow>::select(&self.storage, &Query::new(Filter::all()).limit(limit))
                .await?;
        schema::check_read_limit(&TableName::widgets(), widgets.len())?;
        widgets
            .into_iter()
            .map(|widget| schema::widget_record_from_columns(widget.id.to_string(), widget.name))
            .collect()
    }

    async fn write_rows(
        &self,
        table: &TableName,
        rows: &[RowRecord],
    ) -> Result<(), sc_error::Error> {
        table.require_widgets()?;
        check_write_limit(rows)?;
        let widgets = rows
            .iter()
            .map(|row| {
                if row.table != TableName::widgets() {
                    return Err(schema::query()
                        .with_message("row table does not match the destination table"));
                }
                schema::widget_from_payload(&row.payload)
            })
            .collect::<Result<Vec<_>, _>>()?;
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
    }
}

/// Opens the database at `config.url` and runs migrations.
///
/// `url` is a `postgres://` or `postgresql://` database URL. TLS settings such
/// as `sslmode` belong in that URL's query. Pool size ([`POOL_SIZE`]) and the
/// acquire timeout ([`ACQUIRE_TIMEOUT`]) are constants in this consumer-owned
/// crate, not URL parameters. A filesystem path is rejected.
///
/// # Examples
///
/// ```no_run
/// use store_postgres::{OpenConfig, open};
///
/// # async fn demo() -> Result<(), sc_error::Error> {
/// let store = open(&OpenConfig::postgres("postgres://localhost/widgets")).await?;
/// let row = store_postgres::insert_widget(&store, "bolt").await?;
/// let loaded = store_postgres::get_widget(&store, &row.id).await?;
/// assert!(loaded.is_some());
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns [`StoreError::Connection`] for an invalid database URL/configuration
/// or a connection failure, and [`StoreError::Migration`] for a failed migration.
pub async fn open(config: &OpenConfig) -> Result<Store, sc_error::Error> {
    Store::connect(config).await
}

/// Inserts one widget and returns the stored row.
///
/// Duplicate names are allowed. The identifier is generated in Rust before
/// the row is written.
///
/// # Errors
///
/// Propagates the original storage code and cause for write failures; classify
/// them with [`sc_storage::StorageError::of`].
pub async fn insert_widget(store: &Store, name: &str) -> Result<WidgetRow, sc_error::Error> {
    store.insert_widget(name).await
}

/// Reads one widget by id.
///
/// `id` is a [`WidgetId`] or any other column text, including a value the
/// application newtype already validated.
///
/// # Errors
///
/// Propagates the database error with its original code and cause; classify
/// it with [`sc_storage::StorageError::of`].
pub async fn get_widget(
    store: &Store,
    id: impl AsRef<str>,
) -> Result<Option<WidgetRow>, sc_error::Error> {
    store.get_widget(id).await
}

/// Deletes one widget by id and reports whether a row was removed.
///
/// # Errors
///
/// Propagates the database error with its original code and cause; classify
/// it with [`sc_storage::StorageError::of`].
pub async fn delete_widget(store: &Store, id: &str) -> Result<bool, sc_error::Error> {
    Writer::<WidgetRow>::delete(&store.storage, &[StorageValue::Text(id.to_owned())]).await
}

/// Checks that the pool can run a statement.
///
/// # Errors
///
/// Propagates the database error with its original code and cause; classify
/// it with [`sc_storage::StorageError::of`].
pub async fn probe(store: &Store) -> Result<(), sc_error::Error> {
    Reader::<WidgetRow>::count(&store.storage, &Filter::all())
        .await
        .map(|_| ())
}

impl Store {
    fn require_postgres_url(url: &str) -> Result<(), sc_error::Error> {
        if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            Ok(())
        } else {
            Err(schema::connection().with_message(
                "postgres OpenConfig.url must be a postgres:// or postgresql:// database URL",
            ))
        }
    }

    /// Opens the database at `config.url` and runs migrations.
    ///
    /// `url` is a `postgres://` or `postgresql://` database URL. TLS settings such
    /// as `sslmode` belong in that URL's query. Pool size ([`POOL_SIZE`]) and the
    /// acquire timeout ([`ACQUIRE_TIMEOUT`]) are constants in this consumer-owned
    /// crate, not URL parameters. A filesystem path is rejected.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use store_postgres::{OpenConfig, open};
    ///
    /// # async fn demo() -> Result<(), sc_error::Error> {
    /// let store = open(&OpenConfig::postgres("postgres://localhost/widgets")).await?;
    /// let row = store_postgres::insert_widget(&store, "bolt").await?;
    /// let loaded = store_postgres::get_widget(&store, &row.id).await?;
    /// assert!(loaded.is_some());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Connection`] for an invalid database URL/configuration
    /// or a connection failure, and [`StoreError::Migration`] for a failed migration.
    async fn connect(config: &OpenConfig) -> Result<Store, sc_error::Error> {
        let StoreTarget::PostgresUrl(url) = &config.target else {
            return Err(schema::connection().with_message(
                "postgres OpenConfig must be a postgres:// or postgresql:// database URL",
            ));
        };
        Self::require_postgres_url(url)?;
        let pool = PgPoolOptions::new()
            .max_connections(POOL_SIZE)
            .acquire_timeout(ACQUIRE_TIMEOUT)
            .connect(url)
            .await
            .map_err(|err| {
                schema::connection().with_message(schema::redact_url_credentials(&err.to_string()))
            })?;
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|err| {
                schema::migration().with_message(schema::redact_url_credentials(&err.to_string()))
            })?;
        let storage = sc_runtime_db_sqlx::PostgresStore::new(pool.clone());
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
    /// Propagates the original storage code and cause for write failures; classify
    /// them with [`sc_storage::StorageError::of`].
    async fn insert_widget(&self, name: &str) -> Result<WidgetRow, sc_error::Error> {
        let row = WidgetRow {
            id: WidgetId::from_column(uuid::Uuid::new_v4().to_string()),
            name: name.to_owned(),
        };
        Writer::<WidgetRow>::insert(&self.storage, &row).await?;
        Ok(row)
    }

    /// Reads one widget by id.
    ///
    /// `id` is a [`WidgetId`] or any other column text, including a value the
    /// application newtype already validated.
    ///
    /// # Errors
    ///
    /// Propagates the database error with its original code and cause; classify
    /// it with [`sc_storage::StorageError::of`].
    async fn get_widget(&self, id: impl AsRef<str>) -> Result<Option<WidgetRow>, sc_error::Error> {
        Reader::<WidgetRow>::get(&self.storage, &[StorageValue::Text(id.as_ref().to_owned())]).await
    }

    /// Counts widgets.
    ///
    /// # Errors
    ///
    /// Propagates the database error with its original code and cause; classify
    /// it with [`sc_storage::StorageError::of`].
    #[cfg(test)]
    async fn count_widgets(&self) -> Result<u64, sc_error::Error> {
        let count = Reader::<WidgetRow>::count(&self.storage, &Filter::all()).await?;
        Ok(count)
    }
}

#[cfg(test)]
#[path = "../../schema/tests/support/engine_store_contract.rs"]
mod contract;
#[cfg(test)]
#[path = "../../schema/tests/support/store_helpers.rs"]
mod shared;
#[cfg(test)]
#[path = "../../schema/tests/support/tbls.rs"]
mod tbls;

#[cfg(test)]
mod tests {
    use super::shared::{
        enforce_live_database, fresh_database_name, is_uuid, replace_database, statement_for_ident,
    };

    use super::*;
    use schema::MAX_ROW_PAYLOAD_BYTES;
    use sqlx::postgres::PgPoolOptions;

    const POSTGRES_CREATE_STATEMENTS: &[&str] = &[
        "CREATE TABLE conformance_items(id BIGINT PRIMARY KEY,label TEXT NOT NULL,score BIGINT,ratio DOUBLE PRECISION NOT NULL)",
        "CREATE TABLE conformance_pairs(tenant TEXT COLLATE \"C\",sequence BIGINT,payload BYTEA,PRIMARY KEY(tenant,sequence))",
        "CREATE TABLE conformance_generated(id BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,label TEXT NOT NULL)",
    ];

    #[tokio::test]
    async fn store_read_propagates_retryable_pool_timeout() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "postgres://user:pass@{}/db?sslmode=disable",
            listener.local_addr().unwrap()
        );
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::ZERO)
            .connect_lazy(&url)
            .expect("parse PostgreSQL URL");
        let store = Store {
            pool: pool.clone(),
            storage: sc_runtime_db_sqlx::PostgresStore::new(pool.clone()),
        };
        let error = store
            .get_widget("missing")
            .await
            .expect_err("pool deadline");
        assert_eq!(error.code(), sc_storage::codes::TIMEOUT);
        assert!(sc_storage::StorageError::of(&error).unwrap().retryable());
        assert!(
            error
                .message()
                .contains(&sqlx::Error::PoolTimedOut.to_string())
        );
        pool.close().await;
    }

    fn configured_url() -> Option<String> {
        std::env::var("POSTGRES_DATABASE_URL")
            .ok()
            .filter(|url| !url.is_empty())
    }

    struct Ephemeral {
        admin: PgPool,
        name: String,
        url: String,
    }

    impl Ephemeral {
        async fn create() -> Option<Self> {
            let url = configured_url()?;
            let admin = PgPoolOptions::new()
                .max_connections(1)
                .acquire_timeout(ACQUIRE_TIMEOUT)
                .connect(&replace_database(&url, "postgres"))
                .await
                .expect("admin connection");
            let name = fresh_database_name("b5");
            // The name is generated here and checked as an identifier. Postgres
            // cannot bind a database name as a parameter.
            sqlx::query(sqlx::AssertSqlSafe(statement_for_ident(
                "CREATE DATABASE",
                &name,
                '"',
                "",
            )))
            .execute(&admin)
            .await
            .expect("create database");
            Some(Self {
                admin,
                url: replace_database(&url, &name),
                name,
            })
        }

        async fn close(self) {
            sqlx::query(sqlx::AssertSqlSafe(statement_for_ident(
                "DROP DATABASE",
                &self.name,
                '"',
                " WITH (FORCE)",
            )))
            .execute(&self.admin)
            .await
            .expect("drop database");
        }
    }

    /// `Ok(true)` runs the live test, `Ok(false)` skips it, and `Err` is the
    /// panic text when `REQUIRE_POSTGRES=1` and the URL is missing.
    fn live_database_gate(url: Option<&str>, required: bool) -> Result<bool, &'static str> {
        shared::live_database_gate(
            url,
            required,
            "REQUIRE_POSTGRES=1 but POSTGRES_DATABASE_URL is unset",
        )
    }

    async fn live_database() -> Option<Ephemeral> {
        if !shared::live_database_enabled(
            "POSTGRES_DATABASE_URL",
            "REQUIRE_POSTGRES",
            "REQUIRE_POSTGRES=1 but POSTGRES_DATABASE_URL is unset",
        ) {
            return None;
        }
        Ephemeral::create().await
    }

    #[tokio::test]
    async fn membership_matches_migrated_schema() {
        let Some(db) = live_database().await else {
            eprintln!(
                "skipping membership_matches_migrated_schema: POSTGRES_DATABASE_URL is unset"
            );
            return;
        };
        let url = db.url.clone();
        let store = open(&OpenConfig::postgres(url.clone()))
            .await
            .expect("open migrated postgres store");
        tbls::assert_membership(&url, "postgres");
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn engine_store_contract() {
        let Some(db) = live_database().await else {
            return;
        };
        contract::run::<Store>(&OpenConfig::postgres(db.url.clone())).await;
        db.close().await;
    }

    #[tokio::test]
    async fn widget_schema_keeps_distinct_text_key_bytes() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::postgres(db.url.clone()))
            .await
            .expect("open");
        for id in ["A", "a", "A "] {
            sqlx::query("INSERT INTO widgets (id, name) VALUES ($1, $2)")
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
        sqlx::query(sqlx::AssertSqlSafe(POSTGRES_CREATE_STATEMENTS[0]))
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
        let pool = PgPoolOptions::new()
            .connect(&db.url.clone())
            .await
            .expect("connect");
        sqlx::query(sqlx::AssertSqlSafe(POSTGRES_CREATE_STATEMENTS[0]))
            .execute(&pool)
            .await
            .unwrap();
        let store = sc_runtime_db_sqlx::PostgresStore::new(pool);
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
            let pool = PgPoolOptions::new()
                .connect(&db.url.clone())
                .await
                .expect("connect conformance database");
            for statement in POSTGRES_CREATE_STATEMENTS {
                sqlx::query(sqlx::AssertSqlSafe(*statement))
                    .execute(&pool)
                    .await
                    .expect("create conformance table");
            }
            stores.push_back(sc_runtime_db_sqlx::PostgresStore::new(pool));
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
    fn read_rows_rejects_payload_over_one_mib() {
        let name = "n".repeat(MAX_ROW_PAYLOAD_BYTES);
        let err = schema::widget_record_from_columns("id".to_owned(), name).expect_err("payload");
        assert_eq!(StoreError::of(&err), Some(StoreError::Query {}));
        assert!(sc_storage::StorageError::of(&err).is_none());
        assert!(err.message().contains("exceeds the limit"));

        let record = schema::widget_record_from_columns("abc".to_owned(), "bolt".to_owned())
            .expect("record");
        assert!(record.payload.len() <= MAX_ROW_PAYLOAD_BYTES);
        assert_eq!(record.table, schema::WIDGETS_TABLE);
    }

    #[test]
    fn require_postgres_skips_unless_forced() {
        assert!(!live_database_gate(None, false).expect("skip"));
        assert!(live_database_gate(Some("postgres://localhost/widgets"), false).expect("present"));
        assert_eq!(
            live_database_gate(Some(""), true).expect_err("empty"),
            "REQUIRE_POSTGRES=1 but POSTGRES_DATABASE_URL is unset"
        );
    }

    #[test]
    #[should_panic(expected = "REQUIRE_POSTGRES=1 but POSTGRES_DATABASE_URL is unset")]
    fn require_postgres_panics_when_the_url_is_unset() {
        enforce_live_database(live_database_gate(None, true));
    }

    #[tokio::test]
    async fn open_rejects_a_non_postgres_url() {
        for url in ["widgets.db", "", "mysql://localhost/widgets"] {
            let err = open(&OpenConfig::postgres(url)).await.expect_err("open");
            assert_eq!(StoreError::of(&err), Some(StoreError::Connection {}));
            assert_eq!(err.to_string(), err.message());
            assert!(std::error::Error::source(&err).is_none());
            assert!(sc_storage::StorageError::of(&err).is_none());
        }
    }

    #[tokio::test]
    async fn open_failure_uses_connection_code() {
        for url in [
            "postgres://localhost:not-a-port/widgets",
            "postgresql://localhost:not-a-port/widgets",
        ] {
            let err = open(&OpenConfig::postgres(url)).await.expect_err("open");
            assert_eq!(
                StoreError::of(&err),
                Some(StoreError::Connection {}),
                "{url}"
            );
            assert_eq!(err.to_string(), err.message());
            assert!(std::error::Error::source(&err).is_none());
            assert!(sc_storage::StorageError::of(&err).is_none());
        }
    }

    #[tokio::test]
    async fn open_does_not_echo_url_credentials() {
        let err = open(&OpenConfig::postgres(
            "postgres://widget_user:super-secret-password@localhost:not-a-port/widgets",
        ))
        .await
        .expect_err("open");
        assert_eq!(StoreError::of(&err), Some(StoreError::Connection {}));
        assert!(!err.message().contains("super-secret-password"));
        assert!(!err.to_string().contains("super-secret-password"));
        assert!(sc_storage::StorageError::of(&err).is_none());
    }

    #[tokio::test]
    async fn fresh_database_accepts_rust_generated_uuid() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::postgres(db.url.clone()))
            .await
            .expect("open");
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
        let store = open(&OpenConfig::postgres(db.url.clone()))
            .await
            .expect("open");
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
        let store = open(&OpenConfig::postgres(db.url.clone()))
            .await
            .expect("open");
        assert_eq!(store.count_widgets().await.expect("count"), 0);
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn concurrent_inserts_do_not_lock() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::postgres(db.url.clone()))
            .await
            .expect("open");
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
