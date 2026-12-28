//! Row types and the shared [`EngineStore`] trait for paired database engines.
//!
//! Each engine crate keeps that engine's statements. This crate holds the row
//! structs, the table membership description, and the trait the generated
//! stores implement. A consumer may still declare a different trait per store.
//! `EngineStore` is used with static dispatch.
//!
//! [`EngineStore`], [`StoreError`], and [`OpenConfig`] are consumer-owned
//! copies generated into the project. The trait shape is the only
//! cross-project contract. Promoting them into a published crate is a Phase C
//! question, not a b-4 change.
//!
//! `EngineStore` is the adaptor seam (`read_rows` and `write_rows` only).
//! Application operations such as insert and get stay free functions on the
//! concrete store. Adding Postgres means writing those functions again in
//! `store-postgres` and pointing `service` at them. A project that picks an
//! engine at runtime can use an enum that delegates to the concrete stores.
//! `dyn EngineStore` is not a supported form.
//!
//! # Examples
//!
//! ```
//! use {{project-name | replace: "-", "_"}}_schema as schema;
//! use schema::{EngineStore, OpenConfig, RowRecord, StoreError, TableName};
//!
//! struct MemoryStore {
//!     rows: Vec<RowRecord>,
//! }
//!
//! impl EngineStore for MemoryStore {
//!     fn open(
//!         cfg: &OpenConfig,
//!     ) -> impl std::future::Future<Output = Result<Self, sc_error::Error>> + Send {
//!         let _ = cfg;
//!         async move { Ok(Self { rows: Vec::new() }) }
//!     }
//!
//!     fn read_rows(
//!         &self,
//!         table: &TableName,
//!     ) -> impl std::future::Future<Output = Result<Vec<RowRecord>, sc_error::Error>> + Send {
//!         let rows = self
//!             .rows
//!             .iter()
//!             .filter(|row| &row.table == table)
//!             .cloned()
//!             .collect();
//!         async move { Ok(rows) }
//!     }
//!
//!     fn write_rows(
//!         &self,
//!         table: &TableName,
//!         rows: &[RowRecord],
//!     ) -> impl std::future::Future<Output = Result<(), sc_error::Error>> + Send {
//!         let _ = (table, rows);
//!         async move { Ok(()) }
//!     }
//! }
//! ```
//!
//! A type that does not implement [`EngineStore`] cannot be used as one:
//!
//! ```compile_fail
//! use {{project-name | replace: "-", "_"}}_schema as schema;
//! use schema::EngineStore;
//!
//! struct PathStore;
//!
//! fn require_engine_store<T: EngineStore>() {}
//!
//! fn check() {
//!     require_engine_store::<PathStore>();
//! }
//! ```

use std::path::PathBuf;

mod membership;

pub use membership::{EngineMembership, Membership, MembershipError};

/// Most rows one [`EngineStore::read_rows`] or [`EngineStore::write_rows`] call may move.
pub const MAX_PAIRING_ROWS: usize = 10_000;

/// Largest [`RowRecord::payload`] [`EngineStore::write_rows`] accepts.
pub const MAX_ROW_PAYLOAD_BYTES: usize = 1024 * 1024;

/// Table shared by the generated widget stores.
pub const WIDGETS_TABLE: &str = "widgets";

/// Name of the database schema documentation folder.
pub const STORE_NAME: &str = "widgets";

/// How to open one engine's database.
///
/// The target keeps a SQLite filesystem path distinct from a Postgres URL and
/// a MySQL URL. A path cannot be passed to Postgres or MySQL without choosing
/// that engine's constructor, and a database URL cannot be passed to SQLite
/// without [`OpenConfig::sqlite`].
///
/// * [`StoreTarget::SqlitePath`] is a filesystem path (for example `widgets.db`).
///   This template does not parse a `sqlite:` URL.
/// * [`StoreTarget::PostgresUrl`] is a `postgres://` or `postgresql://` URL.
/// * [`StoreTarget::MysqlUrl`] is a `mysql://` URL.
///
/// Pool size, TLS, and other engine options belong in that URL's query until
/// a second field is justified.
///
/// The struct is [`non_exhaustive`]. Crates other than this one construct it
/// with [`OpenConfig::sqlite`], [`OpenConfig::postgres`], or [`OpenConfig::mysql`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct OpenConfig {
    /// Connection target. The variant is the engine shape.
    pub target: StoreTarget,
}

/// Filesystem path or database URL for one engine.
///
/// SQLite, Postgres, and MySQL do not share one string shape.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum StoreTarget {
    /// Filesystem path. Not a database URL.
    SqlitePath(PathBuf),
    /// `postgres://` or `postgresql://` database URL.
    PostgresUrl(String),
    /// `mysql://` database URL.
    MysqlUrl(String),
}

impl std::fmt::Debug for StoreTarget {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SqlitePath(path) => formatter.debug_tuple("SqlitePath").field(path).finish(),
            Self::PostgresUrl(url) => formatter
                .debug_tuple("PostgresUrl")
                .field(&redact_url_credentials(url))
                .finish(),
            Self::MysqlUrl(url) => formatter
                .debug_tuple("MysqlUrl")
                .field(&redact_url_credentials(url))
                .finish(),
        }
    }
}

impl OpenConfig {
    /// SQLite config for a filesystem `path`.
    #[must_use]
    pub fn sqlite(path: impl Into<PathBuf>) -> Self {
        Self {
            target: StoreTarget::SqlitePath(path.into()),
        }
    }

    /// Postgres config for a database `url`.
    ///
    /// The store rejects a value that is not `postgres://` or `postgresql://`
    /// when it opens.
    #[must_use]
    pub fn postgres(url: impl Into<String>) -> Self {
        Self {
            target: StoreTarget::PostgresUrl(url.into()),
        }
    }

    /// MySQL config for a database `url`.
    ///
    /// The store rejects a value that is not `mysql://` when it opens.
    #[must_use]
    pub fn mysql(url: impl Into<String>) -> Self {
        Self {
            target: StoreTarget::MysqlUrl(url.into()),
        }
    }
}

sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        NOT_FOUND = "The named table or item does not exist.",
        CONFLICT = "The operation conflicts with the current state; correct it before retrying.",
        UNAVAILABLE = "The store is temporarily unavailable; retrying later may succeed.",
        INTERNAL = "An unexpected store failure; report it with its message.",
    }
    pub enum StoreError;

    CONNECTION wire "STORE.CONNECTION"
        => UNAVAILABLE, Error, "the database connection failed", "Check the database path or URL, credentials, permissions, and free disk.";
    QUERY wire "STORE.QUERY"
        => INTERNAL, Error, "the store query failed", "Fix the table, payload, or batch size; do not retry the same request.";
    MIGRATION wire "STORE.MIGRATION"
        => INTERNAL, Error, "the store migration failed", "Repair the migration files; do not retry a failed migration unchanged.";
    TABLE_MISSING wire "STORE.NOT_FOUND"
        => NOT_FOUND, Error, "the named table is not stored by this engine", "Use a table this engine stores.";
    CONFLICT_REJECTED wire "STORE.CONFLICT"
        => CONFLICT, Error, "the store rejected the conflicting write", "Change the row so it meets the table constraints.";
    STORE_UNAVAILABLE wire "STORE.UNAVAILABLE"
        => UNAVAILABLE, Error, "the store is temporarily unavailable", "Retry after a short wait; the pool or engine was temporarily unavailable.";
    MEMBERSHIP_INVALID wire "STORE.MEMBERSHIP"
        => INTERNAL, Error, "the store membership is invalid", "Edit membership.toml: engine keys are sqlite, postgres, or mysql.";
}

/// Which store operation failed. The wire definition is in [`StoreError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreCode {
    /// Opening the database or a pooled connection failed.
    Connection,
    /// Reading or writing rows failed.
    Query,
    /// Applying migrations failed.
    Migration,
    /// The named table is not stored by this engine.
    NotFound,
    /// A constraint rejected the write.
    Conflict,
    /// The pool or engine was temporarily unavailable.
    Unavailable,
    /// Store membership data is invalid.
    Membership,
}

impl StoreCode {
    #[must_use]
    pub fn remediation(self) -> &'static str {
        match self {
            Self::Connection => {
                "check the database path or URL, credentials, permissions, and free disk"
            }
            Self::Query => "fix the table, payload, or batch size; do not retry the same request",
            Self::Migration => {
                "repair the migration files; do not retry a failed migration unchanged"
            }
            Self::NotFound => {
                "use a table this engine stores; one-sided tables are named by membership"
            }
            Self::Conflict => {
                "change the row so it meets the table constraints; do not retry the same write"
            }
            Self::Unavailable => {
                "retry after a short wait; the pool or engine was temporarily unavailable"
            }
            Self::Membership => {
                "edit membership.toml: engine keys are sqlite, postgres, or mysql; tables are bare names; columns are table.column"
            }
        }
    }

    #[must_use]
    pub fn is_retryable(self) -> bool {
        matches!(self, Self::Unavailable)
    }
}

impl StoreError {
    pub fn connection(detail: impl std::fmt::Display) -> sc_error::Error {
        Self::from_code(StoreCode::Connection, detail)
    }

    pub fn query(detail: impl std::fmt::Display) -> sc_error::Error {
        Self::from_code(StoreCode::Query, detail)
    }

    pub fn migration(detail: impl std::fmt::Display) -> sc_error::Error {
        Self::from_code(StoreCode::Migration, detail)
    }

    pub fn not_found(detail: impl std::fmt::Display) -> sc_error::Error {
        Self::from_code(StoreCode::NotFound, detail)
    }

    pub fn conflict(detail: impl std::fmt::Display) -> sc_error::Error {
        Self::from_code(StoreCode::Conflict, detail)
    }

    pub fn unavailable(detail: impl std::fmt::Display) -> sc_error::Error {
        Self::from_code(StoreCode::Unavailable, detail)
    }

    pub fn membership(detail: impl std::fmt::Display) -> sc_error::Error {
        Self::from_code(StoreCode::Membership, detail)
    }

    /// Whether retrying may make an unavailable store succeed.
    #[must_use]
    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::StoreUnavailable {})
    }

    pub fn from_code(code: StoreCode, detail: impl std::fmt::Display) -> sc_error::Error {
        let error: sc_error::Error = match code {
            StoreCode::Connection => Self::Connection {}.into(),
            StoreCode::Query => Self::Query {}.into(),
            StoreCode::Migration => Self::Migration {}.into(),
            StoreCode::NotFound => Self::TableMissing {}.into(),
            StoreCode::Conflict => Self::ConflictRejected {}.into(),
            StoreCode::Unavailable => Self::StoreUnavailable {}.into(),
            StoreCode::Membership => Self::MembershipInvalid {}.into(),
        };
        error.with_message(detail.to_string())
    }
}

/// Identity of one store table.
///
/// This is not a column (`table.column`), a connection URL, or a filesystem
/// path. [`EngineStore`] and [`RowRecord`] pass this type so a table name is
/// not a bare [`String`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TableName(String);

fn valid_identifier(name: &str) -> bool {
    !name.is_empty() && !name.contains('.')
}

impl TableName {
    /// Wraps `name` when it is a single table identifier.
    ///
    /// # Errors
    ///
    /// Returns [`STORE.NOT_FOUND`] when `name` is empty or contains `.`.
    /// A dotted name is a column, written `table.column` in membership.
    pub fn new(name: impl AsRef<str>) -> Result<Self, sc_error::Error> {
        let name = name.as_ref();
        if !valid_identifier(name) {
            return Err(StoreError::not_found(format!(
                "table name {name:?} must be one identifier, not a column or an empty name"
            )));
        }
        Ok(Self(name.to_owned()))
    }

    /// The generated `widgets` table.
    #[must_use]
    pub fn widgets() -> Self {
        Self(WIDGETS_TABLE.to_owned())
    }

    /// Rejects tables other than widgets.
    ///
    /// # Errors
    /// Returns [`STORE.NOT_FOUND`] for a different table.
    pub fn require_widgets(&self) -> Result<(), sc_error::Error> {
        if self.as_str() == WIDGETS_TABLE {
            Ok(())
        } else {
            Err(StoreError::not_found(format!("unknown table {self}")))
        }
    }

    /// Table name text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for TableName {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq<str> for TableName {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for TableName {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl std::fmt::Display for TableName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One row moving between stores.
///
/// # Payload encoding
///
/// [`RowRecord::payload`] is a UTF-8 JSON object. Keys are column names.
/// Every engine uses this encoding so a row copied to another engine does not
/// pick a second shape:
///
/// | Column value | JSON value |
/// | --- | --- |
/// | SQL NULL | `null` |
/// | boolean | `true` or `false` |
/// | integer in `-(2^53)+1 ..= 2^53-1` | JSON number |
/// | integer outside that range | decimal string |
/// | text | JSON string |
/// | bytes | standard base64 string, no whitespace |
/// | timestamp | RFC 3339 string |
///
/// The widget example is text-only (`id` and `name` strings), which is this
/// table's text row. Cross-engine copy of other column types is still this
/// encoding; the adaptor does not invent another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowRecord {
    /// Table this row belongs to.
    pub table: TableName,
    /// UTF-8 JSON object. Keys are column names. See the encoding table above.
    pub payload: Vec<u8>,
}

/// Opaque widget identifier stored in the `widgets.id` column.
///
/// This is the store-boundary newtype. `api-types` has its own `WidgetId`
/// that validates application input. Construct this value from a database
/// column or from text the caller already validated.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct WidgetId(String);

impl WidgetId {
    /// Wraps a database-returned identifier without re-validating it.
    #[must_use]
    pub fn from_column(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Column text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for WidgetId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::ops::Deref for WidgetId {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::fmt::Display for WidgetId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// One widget row.
///
/// `id` is the column text wrapped as [`WidgetId`], not a bare [`String`], so
/// a widget identifier is not interchangeable with a name at this boundary.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WidgetRow {
    /// Store-assigned identifier.
    pub id: WidgetId,
    /// Stored name.
    pub name: String,
}

impl sc_storage::StorageRow for WidgetRow {
    const TABLE: &'static str = WIDGETS_TABLE;
    const COLUMNS: &'static [&'static str] = &["id", "name"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<sc_storage::StorageValue>, sc_error::Error> {
        Ok(vec![
            sc_storage::StorageValue::Text(self.id.to_string()),
            sc_storage::StorageValue::Text(self.name.clone()),
        ])
    }

    fn decode(values: Vec<sc_storage::StorageValue>) -> Result<Self, sc_error::Error> {
        match values.as_slice() {
            [
                sc_storage::StorageValue::Text(id),
                sc_storage::StorageValue::Text(name),
            ] => Ok(Self {
                id: WidgetId::from_column(id.clone()),
                name: name.clone(),
            }),
            _ => Err(StoreError::query("widget row columns")),
        }
    }
}

/// Replaces URL passwords so a driver message cannot echo credentials.
#[must_use]
pub fn redact_url_credentials(message: &str) -> String {
    let mut rest = message;
    let mut out = String::new();
    while let Some(scheme) = rest.find("://") {
        let split = scheme + 3;
        out.push_str(&rest[..split]);
        rest = &rest[split..];
        let end = rest
            .find(['/', ' ', '\n', '\r', '\t'])
            .unwrap_or(rest.len());
        out.push_str(&redact_authority(&rest[..end]));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn redact_authority(authority: &str) -> String {
    let Some(at) = authority.rfind('@') else {
        return authority.to_owned();
    };
    let userinfo = &authority[..at];
    let Some(colon) = userinfo.find(':') else {
        return authority.to_owned();
    };
    let mut redacted = String::with_capacity(authority.len());
    redacted.push_str(&userinfo[..colon]);
    redacted.push_str(":***@");
    redacted.push_str(&authority[at + 1..]);
    redacted
}

/// Wraps a serialized widget payload after checking the read limit.
///
/// # Errors
/// Returns [`STORE.QUERY`] if the payload exceeds the limit.
fn widget_record(payload: Vec<u8>) -> Result<RowRecord, sc_error::Error> {
    if payload.len() > MAX_ROW_PAYLOAD_BYTES {
        return Err(StoreError::query(format!(
            "row payload of {} bytes exceeds the limit of {MAX_ROW_PAYLOAD_BYTES}",
            payload.len()
        )));
    }
    Ok(RowRecord {
        table: TableName::widgets(),
        payload,
    })
}

/// Encodes widget columns as a bounded pairing row.
///
/// # Errors
/// Returns [`STORE.QUERY`] if encoding or the payload limit fails.
pub fn widget_record_from_columns(id: String, name: String) -> Result<RowRecord, sc_error::Error> {
    let payload = serde_json::to_vec(&WidgetRow {
        id: WidgetId::from_column(id),
        name,
    })
    .map_err(|error| StoreError::query(error.to_string()))?;
    widget_record(payload)
}

/// Decodes a widget row payload.
///
/// # Errors
/// Returns [`STORE.QUERY`] when the payload is invalid.
pub fn widget_from_payload(payload: &[u8]) -> Result<WidgetRow, sc_error::Error> {
    serde_json::from_slice(payload).map_err(|error| StoreError::query(error.to_string()))
}

/// Rejects a [`EngineStore::write_rows`] batch that is over the pairing limits.
///
/// # Errors
///
/// Returns [`STORE.QUERY`] when `rows` is longer than [`MAX_PAIRING_ROWS`]
/// or one payload is longer than [`MAX_ROW_PAYLOAD_BYTES`].
pub fn check_write_limit(rows: &[RowRecord]) -> Result<(), sc_error::Error> {
    if rows.len() > MAX_PAIRING_ROWS {
        return Err(StoreError::query(format!(
            "batch of {} rows exceeds the limit of {MAX_PAIRING_ROWS}",
            rows.len()
        )));
    }
    for row in rows {
        if row.payload.len() > MAX_ROW_PAYLOAD_BYTES {
            return Err(StoreError::query(format!(
                "row payload of {} bytes exceeds the limit of {MAX_ROW_PAYLOAD_BYTES}",
                row.payload.len()
            )));
        }
    }
    Ok(())
}

/// Rejects a [`EngineStore::read_rows`] result that is over [`MAX_PAIRING_ROWS`].
///
/// `rows` is the number of rows already read, including the one about to be kept.
///
/// # Errors
///
/// Returns [`STORE.QUERY`] when `rows` is greater than [`MAX_PAIRING_ROWS`].
pub fn check_read_limit(table: &TableName, rows: usize) -> Result<(), sc_error::Error> {
    if rows > MAX_PAIRING_ROWS {
        return Err(StoreError::query(format!(
            "table {table} exceeds the limit of {MAX_PAIRING_ROWS} rows"
        )));
    }
    Ok(())
}

/// Shared store operations for a paired engine.
///
/// Generated stores implement this trait. This is the adaptor seam, not the
/// application query API. Consumer code may still use a different trait per
/// store. `dyn EngineStore` is not a supported form.
///
/// Implementations call [`check_read_limit`] and [`check_write_limit`] so a
/// pairing copy cannot load or write an unbounded batch.
pub trait EngineStore: Send + Sync {
    /// Opens the database described by `cfg`.
    ///
    /// # Errors
    ///
    /// Preserves the storage producer's error classification. Invalid targets or
    /// driver setup can return [`STORE.CONNECTION`]; pool acquire timeouts
    /// return [`STORE.UNAVAILABLE`], and migrations can return [`STORE.MIGRATION`].
    fn open(
        cfg: &OpenConfig,
    ) -> impl std::future::Future<Output = Result<Self, sc_error::Error>> + Send
    where
        Self: Sized;

    /// Reads rows of `table`, stopping at [`MAX_PAIRING_ROWS`].
    ///
    /// Each [`RowRecord::payload`] follows the encoding table on [`RowRecord`].
    ///
    /// # Errors
    ///
    /// Returns a structured `STORE.NOT_FOUND` error when this engine
    /// does not store `table`, and [`STORE.QUERY`] when the read fails
    /// or the table is over the row limit.
    fn read_rows(
        &self,
        table: &TableName,
    ) -> impl std::future::Future<Output = Result<Vec<RowRecord>, sc_error::Error>> + Send;

    /// Writes `rows` into `table`.
    ///
    /// The batch must be at most [`MAX_PAIRING_ROWS`] long, and each payload
    /// at most [`MAX_ROW_PAYLOAD_BYTES`].
    ///
    /// ADR-RUN-0307 amends the `write_rows` sentence in ADR-RUN-0301 point 2.
    /// A scheduled copy or host aggregate writes the rows it read. Distinct
    /// identities accumulate: the store does not clear `table`. An identity
    /// already stored is replaced, so a second copy of those rows does not
    /// return `STORE.CONFLICT`. Identities absent from the batch stay.
    /// A constraint other than that replacement, such as a check that the new
    /// row itself fails, still returns `STORE.CONFLICT`.
    ///
    /// # Errors
    ///
    /// Returns a structured `STORE.QUERY` error when a row cannot be
    /// written or a limit is exceeded, `STORE.CONFLICT` when a
    /// constraint rejects a row, and `STORE.NOT_FOUND` when this engine
    /// does not store `table`.
    fn write_rows(
        &self,
        table: &TableName,
        rows: &[RowRecord],
    ) -> impl std::future::Future<Output = Result<(), sc_error::Error>> + Send;
}

#[cfg(test)]
mod widget_record_tests {
    use super::{MAX_ROW_PAYLOAD_BYTES, StoreError, widget_record};
    #[test]
    fn widget_record_rejects_payload_over_limit() {
        let limit = MAX_ROW_PAYLOAD_BYTES;
        let error = widget_record(vec![b'x'; limit + 1]).expect_err("oversized payload");
        assert_eq!(StoreError::of(&error), Some(StoreError::Query {}));
        assert!(error.to_string().contains(&format!(
            "row payload of {} bytes exceeds the limit of {limit}",
            limit + 1
        )));
        assert!(widget_record(vec![b'x'; limit]).is_ok());
    }
}

#[cfg(test)]
mod target_debug_tests {
    use super::{OpenConfig, StoreTarget};

    #[test]
    fn target_debug_and_diagnostic_text_redact_passwords_but_keep_raw_config() {
        let password = "target-password-canary";
        let url = format!("postgres://operator:{password}@db.example/widgets");
        let config = OpenConfig::postgres(url.clone());

        let debug = format!("{config:?}");
        let diagnostic = format!("{:?}", config.target);
        assert!(!debug.contains(password), "{debug}");
        assert!(!diagnostic.contains(password), "{diagnostic}");
        assert!(debug.contains("operator:***@"), "{debug}");
        assert!(diagnostic.contains("operator:***@"), "{diagnostic}");
        assert!(matches!(&config.target, StoreTarget::PostgresUrl(raw) if raw == &url));
    }
}
