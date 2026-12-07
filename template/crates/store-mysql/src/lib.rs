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

use futures_util::TryStreamExt;
use schema::{EngineStore, RowRecord, StoreTarget, TableName, check_read_limit, check_write_limit};
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};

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
        self.read_widget_rows().await
    }

    async fn write_rows(&self, table: &TableName, rows: &[RowRecord]) -> Result<(), StoreError> {
        table.require_widgets()?;
        check_write_limit(rows)?;
        self.write_widget_rows(rows).await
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
pub async fn open(config: &OpenConfig) -> Result<Store, StoreError> {
    Store::connect(config).await
}

/// Inserts one widget and returns the stored row.
///
/// Duplicate names are allowed. The identifier comes from MySQL `UUID()`.
/// The insert reads that value back with a following `SELECT` because this
/// engine's insert statement does not yield the new row.
///
/// # Errors
///
/// Returns [`StoreCode::Query`] when the insert fails, `UUID()` returns no id,
/// the name exceeds the `MEDIUMTEXT` limit, or the generated id exceeds the
/// 255-character limit,
/// [`StoreCode::Conflict`] when a constraint rejects it, and
/// [`StoreCode::Unavailable`] when the pool times out, the pool is closed, the
/// driver reports an I/O failure, or MySQL returns SQLSTATE `40001`, `08S01`,
/// or `08004` (or error number 1040, 1205, 1213, 2006, or 2013).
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
/// Returns [`StoreCode::Query`] when the query fails, and
/// [`StoreCode::Unavailable`] when the pool times out, the pool is closed,
/// the driver reports an I/O failure, or MySQL returns SQLSTATE `40001`,
/// `08S01`, or `08004` (or error number 1040, 1205, 1213, 2006, or 2013).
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
    let result = sqlx::query("DELETE FROM widgets WHERE id = ?")
        .bind(id)
        .execute(&store.pool)
        .await
        .map_err(|err| Store::from_driver(StoreCode::Query, err))?;
    Ok(result.rows_affected() > 0)
}

/// Checks that the pool can run a statement.
///
/// # Errors
///
/// Returns [`StoreCode::Query`] when the probe statement fails, and
/// [`StoreCode::Unavailable`] when the pool times out.
pub async fn probe(store: &Store) -> Result<(), StoreError> {
    store.probe().await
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

    /// SQLSTATE values that can succeed later with the same inputs.
    ///
    /// `40001` is a deadlock (`ER_LOCK_DEADLOCK`), `08S01` is a communication
    /// link failure, and `08004` is a rejected connection.
    const TRANSIENT_SQLSTATES: &[&str] = &["40001", "08S01", "08004"];

    /// MySQL error numbers whose SQLSTATE is too broad to match on its own.
    ///
    /// `1205` is `ER_LOCK_WAIT_TIMEOUT` (`HY000`). The others repeat a SQLSTATE
    /// above so a driver that reports only the number is still retryable.
    const TRANSIENT_ERRNOS: &[u16] = &[1040, 1205, 1213, 2006, 2013];

    fn transient_driver(err: &sqlx::Error) -> bool {
        matches!(
            err,
            sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed | sqlx::Error::Io(_)
        ) || err.as_database_error().is_some_and(|db| {
            db.code()
                .is_some_and(|code| Self::TRANSIENT_SQLSTATES.contains(&code.as_ref()))
                || db
                    .try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
                    .is_some_and(|mysql| Self::TRANSIENT_ERRNOS.contains(&mysql.number()))
        })
    }

    fn constraint_violation(err: &sqlx::Error) -> bool {
        err.as_database_error().is_some_and(|db| {
            db.is_unique_violation() || db.is_foreign_key_violation() || db.is_check_violation()
        })
    }

    fn driver_message(err: &sqlx::Error) -> String {
        schema::redact_url_credentials(&err.to_string())
    }

    fn from_driver(fallback: StoreCode, err: sqlx::Error) -> StoreError {
        if matches!(err, sqlx::Error::PoolTimedOut) {
            return StoreError::new(StoreCode::Unavailable, "mysql pool acquire timed out");
        }
        if Self::transient_driver(&err) {
            return StoreError::new(StoreCode::Unavailable, Self::driver_message(&err));
        }
        if Self::constraint_violation(&err) {
            return StoreError::new(StoreCode::Conflict, Self::driver_message(&err));
        }
        StoreError::new(fallback, Self::driver_message(&err))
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
            .map_err(|err| Self::from_driver(StoreCode::Connection, err))?;
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|err| Self::from_driver(StoreCode::Migration, err.into()))?;
        let storage = sc_runtime_db_sqlx::MySqlStore::new(pool.clone());
        Ok(Store { pool, storage })
    }

    /// Inserts one widget and returns the stored row.
    ///
    /// Duplicate names are allowed. The identifier comes from MySQL `UUID()`.
    /// The insert reads that value back with a following `SELECT` because this
    /// engine's insert statement does not yield the new row.
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::Query`] when the insert fails, `UUID()` returns no id,
    /// the name exceeds the `MEDIUMTEXT` limit, or the generated id exceeds the
    /// 255-character limit,
    /// [`StoreCode::Conflict`] when a constraint rejects it, and
    /// [`StoreCode::Unavailable`] when the pool times out, the pool is closed, the
    /// driver reports an I/O failure, or MySQL returns SQLSTATE `40001`, `08S01`,
    /// or `08004` (or error number 1040, 1205, 1213, 2006, or 2013).
    async fn insert_widget(&self, name: &str) -> Result<WidgetRow, StoreError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|err| Self::from_driver(StoreCode::Connection, err))?;
        let generated = sqlx::query!("SELECT UUID() AS id")
            .fetch_one(&mut *tx)
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        let Some(id) = generated.id else {
            return Err(StoreError::new(
                StoreCode::Query,
                "mysql UUID() returned no id",
            ));
        };
        Self::check_column_limits(&id, name)?;
        sqlx::query!("INSERT INTO widgets (id, name) VALUES (?, ?)", id, name)
            .execute(&mut *tx)
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        let row = sqlx::query!("SELECT id, name FROM widgets WHERE id = ?", id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        tx.commit()
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        Ok(WidgetRow {
            id: WidgetId::from_column(row.id),
            name: row.name,
        })
    }

    /// Reads one widget by id.
    ///
    /// `id` is a [`WidgetId`] or any other column text, including a value the
    /// application newtype already validated.
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::Query`] when the query fails, and
    /// [`StoreCode::Unavailable`] when the pool times out, the pool is closed,
    /// the driver reports an I/O failure, or MySQL returns SQLSTATE `40001`,
    /// `08S01`, or `08004` (or error number 1040, 1205, 1213, 2006, or 2013).
    async fn get_widget(&self, id: impl AsRef<str>) -> Result<Option<WidgetRow>, StoreError> {
        let id = id.as_ref();
        let row = sqlx::query!("SELECT id, name FROM widgets WHERE id = ?", id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        Ok(row.map(|row| WidgetRow {
            id: WidgetId::from_column(row.id),
            name: row.name,
        }))
    }

    async fn read_widget_rows(&self) -> Result<Vec<RowRecord>, StoreError> {
        let mut fetched = sqlx::query!("SELECT id, name FROM widgets").fetch(&self.pool);
        let mut rows = Vec::new();
        while let Some(row) = fetched
            .try_next()
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?
        {
            check_read_limit(&TableName::widgets(), rows.len() + 1)?;
            rows.push(schema::widget_record_from_columns(row.id, row.name)?);
        }
        Ok(rows)
    }

    async fn write_widget_rows(&self, rows: &[RowRecord]) -> Result<(), StoreError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|err| Self::from_driver(StoreCode::Connection, err))?;
        for row in rows {
            if row.table != schema::WIDGETS_TABLE {
                return Err(StoreError::new(
                    StoreCode::Query,
                    "row table does not match the destination table",
                ));
            }
            let widget = schema::widget_from_payload(&row.payload)?;
            let id = widget.id.as_str();
            let name = widget.name.as_str();
            Self::check_column_limits(id, name)?;
            // ADR-RUN-0307: upsert this identity only. Deleting the table would drop
            // a distinct id such as `abc` when a later call writes `ABC`. The same
            // id still replaces, so a second copy does not conflict on insert.
            sqlx::query(
                "INSERT INTO widgets (id, name) VALUES (?, ?) AS new \
             ON DUPLICATE KEY UPDATE name = new.name",
            )
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        }
        tx.commit()
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        Ok(())
    }

    /// Checks that the pool can run a statement.
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::Query`] when the probe statement fails, and
    /// [`StoreCode::Unavailable`] when the pool times out.
    async fn probe(&self) -> Result<(), StoreError> {
        sqlx::query("SELECT 1")
            .fetch_optional(&self.pool)
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
        Ok(())
    }

    /// Counts widgets.
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::Query`] when the query fails.
    #[cfg(test)]
    async fn count_widgets(&self) -> Result<i64, StoreError> {
        let count = sqlx::query_scalar!(r#"SELECT COUNT(*) as "count!: i64" FROM widgets"#)
            .fetch_one(&self.pool)
            .await
            .map_err(|err| Self::from_driver(StoreCode::Query, err))?;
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
    use shared::{enforce_live_database, fresh_database_name, is_uuid};

    use super::*;
    use schema::MAX_PAIRING_ROWS;
    use schema::MAX_ROW_PAYLOAD_BYTES;
    use sqlx::mysql::MySqlPoolOptions;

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
                && name.bytes().all(|byte| {
                    byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'
                }),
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
        sqlx::query(sqlx::AssertSqlSafe(
            sc_storage::conformance::MYSQL_CREATE_STATEMENTS[0],
        ))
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
        sqlx::query(sqlx::AssertSqlSafe(
            sc_storage::conformance::MYSQL_CREATE_STATEMENTS[0],
        ))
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
        sqlx::query(sqlx::AssertSqlSafe(
            sc_storage::conformance::MYSQL_CREATE_STATEMENTS[0],
        ))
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
            for statement in sc_storage::conformance::MYSQL_CREATE_STATEMENTS {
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

    #[derive(Debug)]
    struct SqlStateError(&'static str);

    impl std::fmt::Display for SqlStateError {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str(self.0)
        }
    }

    impl std::error::Error for SqlStateError {}

    impl sqlx::error::DatabaseError for SqlStateError {
        fn message(&self) -> &str {
            self.0
        }

        fn code(&self) -> Option<std::borrow::Cow<'_, str>> {
            Some(std::borrow::Cow::Borrowed(self.0))
        }

        fn kind(&self) -> sqlx::error::ErrorKind {
            sqlx::error::ErrorKind::Other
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
        let manifest = include_str!("../Cargo.toml");
        assert!(manifest.contains("mysql-rsa"));
        assert!(manifest.contains("tls-rustls-ring-webpki"));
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
    fn transient_driver_errors_are_unavailable() {
        let cases = [
            ("pool closed", sqlx::Error::PoolClosed),
            (
                "io",
                sqlx::Error::Io(std::io::Error::other("connection reset")),
            ),
            ("40001", sqlx::Error::from(SqlStateError("40001"))),
            ("08S01", sqlx::Error::from(SqlStateError("08S01"))),
            ("08004", sqlx::Error::from(SqlStateError("08004"))),
        ];
        for (label, err) in cases {
            let mapped = Store::from_driver(StoreCode::Query, err);
            assert_eq!(mapped.code, StoreCode::Unavailable, "{label}");
            assert!(mapped.is_retryable(), "{label}");
            assert!(std::error::Error::source(&mapped).is_none(), "{label}");
        }

        let timed_out = Store::from_driver(StoreCode::Query, sqlx::Error::PoolTimedOut);
        assert_eq!(timed_out.code, StoreCode::Unavailable);
        assert!(timed_out.is_retryable());
        assert_eq!(timed_out.message, "mysql pool acquire timed out");
    }

    #[test]
    fn driver_message_redacts_url_credentials() {
        let err = sqlx::Error::Io(std::io::Error::other(
            "connect mysql://widget_user:super-secret-password@127.0.0.1:3306/widgets failed",
        ));
        let mapped = Store::from_driver(StoreCode::Connection, err);
        assert!(!mapped.message.contains("super-secret-password"));
        assert!(mapped.message.contains("widget_user"));
        assert!(mapped.message.contains("127.0.0.1"));
        assert!(!mapped.to_string().contains("super-secret-password"));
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

    #[tokio::test]
    async fn engine_store_round_trips_widget_rows() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = <Store as EngineStore>::open(&OpenConfig::mysql(db.url()))
            .await
            .expect("trait open");
        let written = RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"abc","name":"bolt"}"#.to_vec(),
        };
        store
            .write_rows(&TableName::widgets(), &[written])
            .await
            .expect("write");
        let rows = store.read_rows(&TableName::widgets()).await.expect("read");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].table, schema::WIDGETS_TABLE);
        let payload: serde_json::Value =
            serde_json::from_slice(&rows[0].payload).expect("json object");
        assert_eq!(payload["id"], "abc");
        assert_eq!(payload["name"], "bolt");
        let upper = RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"ABC","name":"nut"}"#.to_vec(),
        };
        store
            .write_rows(&TableName::widgets(), &[upper])
            .await
            .expect("case-distinct id");
        assert_eq!(store.count_widgets().await.expect("count"), 2);
        let loaded = store
            .get_widget(WidgetId::from_column("abc"))
            .await
            .expect("get");
        assert_eq!(loaded.expect("row").id.as_str(), "abc");
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn failed_write_rolls_back() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::mysql(db.url())).await.expect("open");
        let good = RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"abc","name":"bolt"}"#.to_vec(),
        };
        let bad = RowRecord {
            table: TableName::widgets(),
            payload: b"not-json".to_vec(),
        };
        let err = store
            .write_rows(&TableName::widgets(), &[good, bad])
            .await
            .expect_err("bad payload");
        assert_eq!(err.code, StoreCode::Query);
        assert!(err.to_string().starts_with("Query:"));
        assert!(std::error::Error::source(&err).is_none());
        assert!(!err.is_retryable());
        let rows = store.read_rows(&TableName::widgets()).await.expect("read");
        assert!(rows.is_empty());
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn second_write_replaces_rows() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::mysql(db.url())).await.expect("open");
        let row = RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"abc","name":"bolt"}"#.to_vec(),
        };
        store
            .write_rows(&TableName::widgets(), std::slice::from_ref(&row))
            .await
            .expect("first");
        let replaced = RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"abc","name":"nut"}"#.to_vec(),
        };
        store
            .write_rows(&TableName::widgets(), std::slice::from_ref(&replaced))
            .await
            .expect("replace");
        let rows = store.read_rows(&TableName::widgets()).await.expect("read");
        assert_eq!(rows.len(), 1);
        let payload: serde_json::Value = serde_json::from_slice(&rows[0].payload).expect("json");
        assert_eq!(payload["name"], "nut");
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn unknown_table_is_not_found() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::mysql(db.url())).await.expect("open");
        let err = store
            .read_rows(&TableName::new("missing").expect("table"))
            .await
            .expect_err("missing");
        assert_eq!(err.code, StoreCode::NotFound);
        let err = store
            .write_rows(&TableName::new("missing").expect("table"), &[])
            .await
            .expect_err("missing write");
        assert_eq!(err.code, StoreCode::NotFound);
        drop(store);
        db.close().await;
    }

    #[tokio::test]
    async fn oversized_batch_and_payload_are_rejected() {
        let Some(db) = live_database().await else {
            return;
        };
        let store = open(&OpenConfig::mysql(db.url())).await.expect("open");
        let too_many = vec![
            RowRecord {
                table: TableName::widgets(),
                payload: br#"{"id":"abc","name":"bolt"}"#.to_vec(),
            };
            MAX_PAIRING_ROWS + 1
        ];
        let err = store
            .write_rows(&TableName::widgets(), &too_many)
            .await
            .expect_err("batch");
        assert_eq!(err.code, StoreCode::Query);
        assert_eq!(store.count_widgets().await.expect("count"), 0);

        let huge = RowRecord {
            table: TableName::widgets(),
            payload: vec![b'x'; MAX_ROW_PAYLOAD_BYTES + 1],
        };
        let err = store
            .write_rows(&TableName::widgets(), &[huge])
            .await
            .expect_err("payload");
        assert_eq!(err.code, StoreCode::Query);
        assert_eq!(store.count_widgets().await.expect("count"), 0);
        drop(store);
        db.close().await;
    }
}
