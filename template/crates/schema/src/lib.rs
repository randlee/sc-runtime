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
//! use schema::{EngineStore, OpenConfig, RowRecord, StoreError, TableName};
//!
//! struct MemoryStore {
//!     rows: Vec<RowRecord>,
//! }
//!
//! impl EngineStore for MemoryStore {
//!     fn open(
//!         cfg: &OpenConfig,
//!     ) -> impl std::future::Future<Output = Result<Self, StoreError>> + Send {
//!         let _ = cfg;
//!         async move { Ok(Self { rows: Vec::new() }) }
//!     }
//!
//!     fn read_rows(
//!         &self,
//!         table: &TableName,
//!     ) -> impl std::future::Future<Output = Result<Vec<RowRecord>, StoreError>> + Send {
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
//!     ) -> impl std::future::Future<Output = Result<(), StoreError>> + Send {
//!         let _ = (table, rows);
//!         async move { Ok(()) }
//!     }
//! }
//! ```
//!
//! A type that does not implement [`EngineStore`] cannot be used as one:
//!
//! ```compile_fail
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

use sc_storage::{Dir, Filter, Query, Reader, StorageValue, Tx};

mod membership;

pub use membership::{EngineMembership, Membership, MembershipError};

/// Most rows one [`EngineStore::read_rows`] or [`EngineStore::write_rows`] call may move.
pub const MAX_PAIRING_ROWS: usize = 10_000;

/// Largest [`RowRecord::payload`] [`EngineStore::write_rows`] accepts.
pub const MAX_ROW_PAYLOAD_BYTES: usize = 1024 * 1024;

/// Table shared by the generated widget stores.
pub const WIDGETS_TABLE: &str = "widgets";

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

    /// Path or URL text for diagnostics, with URL passwords redacted.
    #[must_use]
    pub fn target_text(&self) -> String {
        match &self.target {
            StoreTarget::SqlitePath(path) => path.display().to_string(),
            StoreTarget::PostgresUrl(url) | StoreTarget::MysqlUrl(url) => {
                redact_url_credentials(url)
            }
        }
    }
}

/// Which store operation failed.
///
/// The set is closed for this phase and marked [`non_exhaustive`] so a later
/// engine crate can add a variant without breaking matches in this crate's
/// callers. Match with a wildcard outside this crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StoreCode {
    /// Opening the database or a pooled connection failed.
    Connection,
    /// Reading or writing rows failed, including a batch or payload over the limit.
    Query,
    /// Applying migrations failed.
    Migration,
    /// The named table is not stored by this engine.
    NotFound,
    /// A constraint rejected the write.
    Conflict,
    /// The pool or engine was temporarily unavailable. This variant is retryable.
    Unavailable,
    /// `membership.toml` failed to parse or broke the engine, table, or column rule.
    Membership,
}

impl StoreCode {
    /// What the caller should do next.
    #[must_use]
    pub fn remediation(self) -> &'static str {
        match self {
            Self::Connection => {
                "check the database path or URL, credentials, permissions, and free disk"
            }
            Self::Query => {
                "fix the table, the payload, or the batch size; do not retry the same request"
            }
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

    /// Whether the same call can succeed later without a change to its inputs.
    #[must_use]
    pub fn is_retryable(self) -> bool {
        matches!(self, Self::Unavailable)
    }
}

/// Failure returned by an engine store.
///
/// The engine maps its driver error into [`StoreCode`] and `message` before
/// it returns. `message` is that driver text, so the caller can act on the
/// code and still read the cause. This type does not wrap the driver value:
/// the schema crate must not name sqlx or rusqlite, so
/// [`Error::source`](std::error::Error::source) is absent.
///
/// # Examples
///
/// ```
/// use schema::{StoreCode, StoreError};
///
/// let err = StoreError::new(StoreCode::Unavailable, "sqlite pool acquire timed out");
/// assert!(err.is_retryable());
/// assert!(!err.remediation().is_empty());
/// assert!(std::error::Error::source(&err).is_none());
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct StoreError {
    /// Kind of failure.
    pub code: StoreCode,
    /// Engine message, with the driver error already rendered into text.
    pub message: String,
}

impl StoreError {
    /// Builds an error whose driver cause is already rendered into `message`.
    #[must_use]
    pub fn new(code: StoreCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// Recovery text for [`StoreError::code`].
    #[must_use]
    pub fn remediation(&self) -> &'static str {
        self.code.remediation()
    }

    /// Whether [`StoreError::code`] is retryable.
    #[must_use]
    pub fn is_retryable(&self) -> bool {
        self.code.is_retryable()
    }
}

impl From<sc_storage::StorageError> for StoreError {
    fn from(error: sc_storage::StorageError) -> Self {
        map_storage_error(error)
    }
}

fn map_storage_error(error: sc_storage::StorageError) -> StoreError {
    use sc_storage::StorageErrorKind as Kind;

    let code = match error.kind() {
        Kind::Constraint => StoreCode::Conflict,
        Kind::Conflict if error.retryable() => StoreCode::Unavailable,
        Kind::Conflict => StoreCode::Conflict,
        Kind::Timeout | Kind::Closed | Kind::Unavailable => StoreCode::Unavailable,
        _ => StoreCode::Query,
    };
    StoreError::new(code, error.to_string())
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for StoreError {}

/// Identity of one store table.
///
/// This is not a column (`table.column`), a connection URL, or a filesystem
/// path. [`EngineStore`] and [`RowRecord`] pass this type so a table name is
/// not a bare [`String`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TableName(String);

impl TableName {
    /// Wraps `name` when it is a single table identifier.
    ///
    /// # Errors
    ///
    /// Returns [`StoreCode::NotFound`] when `name` is empty or contains `.`.
    /// A dotted name is a column, written `table.column` in membership.
    pub fn new(name: impl AsRef<str>) -> Result<Self, StoreError> {
        let name = name.as_ref();
        if name.is_empty() || name.contains('.') {
            return Err(StoreError::new(
                StoreCode::NotFound,
                format!(
                    "table name {name:?} must be one identifier, not a column or an empty name"
                ),
            ));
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
    /// Returns [`StoreCode::NotFound`] for a different table.
    pub fn require_widgets(&self) -> Result<(), StoreError> {
        if self.as_str() == WIDGETS_TABLE {
            Ok(())
        } else {
            Err(StoreError::new(
                StoreCode::NotFound,
                format!("unknown table {self}"),
            ))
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

    fn encode(&self) -> Result<Vec<sc_storage::StorageValue>, sc_storage::StorageError> {
        Ok(vec![
            sc_storage::StorageValue::Text(self.id.to_string()),
            sc_storage::StorageValue::Text(self.name.clone()),
        ])
    }

    fn decode(values: Vec<sc_storage::StorageValue>) -> Result<Self, sc_storage::StorageError> {
        match values.as_slice() {
            [
                sc_storage::StorageValue::Text(id),
                sc_storage::StorageValue::Text(name),
            ] => Ok(Self {
                id: WidgetId::from_column(id.clone()),
                name: name.clone(),
            }),
            _ => Err(sc_storage::StorageError::invalid("widget row columns")),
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
/// Returns [`StoreCode::Query`] if the payload exceeds the limit.
fn widget_record(payload: Vec<u8>) -> Result<RowRecord, StoreError> {
    if payload.len() > MAX_ROW_PAYLOAD_BYTES {
        return Err(StoreError::new(
            StoreCode::Query,
            format!(
                "row payload of {} bytes exceeds the limit of {MAX_ROW_PAYLOAD_BYTES}",
                payload.len()
            ),
        ));
    }
    Ok(RowRecord {
        table: TableName::widgets(),
        payload,
    })
}

/// Encodes widget columns as a bounded pairing row.
///
/// # Errors
/// Returns [`StoreCode::Query`] if encoding or the payload limit fails.
pub fn widget_record_from_columns(id: String, name: String) -> Result<RowRecord, StoreError> {
    let payload = serde_json::to_vec(&WidgetRow {
        id: WidgetId::from_column(id),
        name,
    })
    .map_err(|error| StoreError::new(StoreCode::Query, error.to_string()))?;
    widget_record(payload)
}

/// Decodes a widget row payload.
///
/// # Errors
/// Returns [`StoreCode::Query`] when the payload is invalid.
fn widget_from_payload(payload: &[u8]) -> Result<WidgetRow, StoreError> {
    serde_json::from_slice(payload)
        .map_err(|error| StoreError::new(StoreCode::Query, error.to_string()))
}

/// Rejects a [`EngineStore::write_rows`] batch that is over the pairing limits.
///
/// # Errors
///
/// Returns [`StoreCode::Query`] when `rows` is longer than [`MAX_PAIRING_ROWS`]
/// or one payload is longer than [`MAX_ROW_PAYLOAD_BYTES`].
pub fn check_write_limit(rows: &[RowRecord]) -> Result<(), StoreError> {
    if rows.len() > MAX_PAIRING_ROWS {
        return Err(StoreError::new(
            StoreCode::Query,
            format!(
                "batch of {} rows exceeds the limit of {MAX_PAIRING_ROWS}",
                rows.len()
            ),
        ));
    }
    for row in rows {
        if row.payload.len() > MAX_ROW_PAYLOAD_BYTES {
            return Err(StoreError::new(
                StoreCode::Query,
                format!(
                    "row payload of {} bytes exceeds the limit of {MAX_ROW_PAYLOAD_BYTES}",
                    row.payload.len()
                ),
            ));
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
/// Returns [`StoreCode::Query`] when `rows` is greater than [`MAX_PAIRING_ROWS`].
pub fn check_read_limit(table: &TableName, rows: usize) -> Result<(), StoreError> {
    if rows > MAX_PAIRING_ROWS {
        return Err(StoreError::new(
            StoreCode::Query,
            format!("table {table} exceeds the limit of {MAX_PAIRING_ROWS} rows"),
        ));
    }
    Ok(())
}

/// Reads the bounded widget table from one storage adapter.
pub async fn read_rows<S>(storage: &S, table: &TableName) -> Result<Vec<RowRecord>, StoreError>
where
    S: sc_storage::Reader<WidgetRow>,
{
    table.require_widgets()?;
    let limit = u64::try_from(MAX_PAIRING_ROWS + 1).expect("pairing limit fits u64");
    let rows = Reader::<WidgetRow>::select(
        storage,
        &Query::new(Filter::all()).order("id", Dir::Asc).limit(limit),
    )
    .await
    .map_err(StoreError::from)?;
    check_read_limit(table, rows.len())?;
    rows.into_iter()
        .map(|row| widget_record_from_columns(row.id.to_string(), row.name))
        .collect()
}

/// Validates and transactionally upserts one bounded widget batch.
pub async fn write_rows<S, F>(
    storage: &S,
    table: &TableName,
    rows: &[RowRecord],
    validate: F,
) -> Result<(), StoreError>
where
    S: sc_storage::Writer<WidgetRow> + sc_storage::Transactional,
    F: Fn(&WidgetRow) -> Result<(), StoreError>,
{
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
            let widget = widget_from_payload(&row.payload)?;
            validate(&widget)?;
            Ok(widget)
        })
        .collect::<Result<Vec<_>, _>>()?;
    storage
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

/// Inserts one already-constructed widget row.
pub async fn insert_widget<S>(storage: &S, row: &WidgetRow) -> Result<(), StoreError>
where
    S: sc_storage::Writer<WidgetRow>,
{
    sc_storage::Writer::<WidgetRow>::insert(storage, row)
        .await
        .map(|_| ())
        .map_err(StoreError::from)
}

/// Reads one widget by its column-text identifier.
pub async fn get_widget<S>(storage: &S, id: &str) -> Result<Option<WidgetRow>, StoreError>
where
    S: sc_storage::Reader<WidgetRow>,
{
    Reader::<WidgetRow>::get(storage, &[StorageValue::Text(id.to_owned())])
        .await
        .map_err(StoreError::from)
}

/// Deletes one widget by its column-text identifier.
pub async fn delete_widget<S>(storage: &S, id: &str) -> Result<bool, StoreError>
where
    S: sc_storage::Writer<WidgetRow>,
{
    sc_storage::Writer::<WidgetRow>::delete(storage, &[StorageValue::Text(id.to_owned())])
        .await
        .map_err(StoreError::from)
}

/// Checks that one storage adapter can query the widget table.
pub async fn probe<S>(storage: &S) -> Result<(), StoreError>
where
    S: sc_storage::Reader<WidgetRow>,
{
    Reader::<WidgetRow>::count(storage, &Filter::all())
        .await
        .map(|_| ())
        .map_err(StoreError::from)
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
    /// Returns [`StoreError`] with [`StoreCode::Connection`] when the database
    /// cannot be opened, [`StoreCode::Unavailable`] when a pool acquire times
    /// out, and [`StoreCode::Migration`] when migrations fail.
    fn open(cfg: &OpenConfig) -> impl std::future::Future<Output = Result<Self, StoreError>> + Send
    where
        Self: Sized;

    /// Reads rows of `table`, stopping at [`MAX_PAIRING_ROWS`].
    ///
    /// Each [`RowRecord::payload`] follows the encoding table on [`RowRecord`].
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] with [`StoreCode::NotFound`] when this engine
    /// does not store `table`, and [`StoreCode::Query`] when the read fails
    /// or the table is over the row limit.
    fn read_rows(
        &self,
        table: &TableName,
    ) -> impl std::future::Future<Output = Result<Vec<RowRecord>, StoreError>> + Send;

    /// Writes `rows` into `table`.
    ///
    /// The batch must be at most [`MAX_PAIRING_ROWS`] long, and each payload
    /// at most [`MAX_ROW_PAYLOAD_BYTES`].
    ///
    /// ADR-RUN-0307 amends the `write_rows` sentence in ADR-RUN-0301 point 2.
    /// A scheduled copy or host aggregate writes the rows it read. Distinct
    /// identities accumulate: the store does not clear `table`. An identity
    /// already stored is replaced, so a second copy of those rows does not
    /// return [`StoreCode::Conflict`]. Identities absent from the batch stay.
    /// A constraint other than that replacement, such as a check that the new
    /// row itself fails, still returns [`StoreCode::Conflict`].
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] with [`StoreCode::Query`] when a row cannot be
    /// written or a limit is exceeded, [`StoreCode::Conflict`] when a
    /// constraint rejects a row, and [`StoreCode::NotFound`] when this engine
    /// does not store `table`.
    fn write_rows(
        &self,
        table: &TableName,
        rows: &[RowRecord],
    ) -> impl std::future::Future<Output = Result<(), StoreError>> + Send;
}

#[cfg(test)]
mod widget_record_tests {
    use super::{MAX_ROW_PAYLOAD_BYTES, StoreCode, widget_record};
    #[test]
    fn widget_record_rejects_payload_over_limit() {
        let limit = MAX_ROW_PAYLOAD_BYTES;
        let error = widget_record(vec![b'x'; limit + 1]).expect_err("oversized payload");
        assert_eq!(error.code, StoreCode::Query);
        assert_eq!(
            error.message,
            format!(
                "row payload of {} bytes exceeds the limit of {limit}",
                limit + 1
            )
        );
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
        let diagnostic = config.target_text();
        assert!(!debug.contains(password), "{debug}");
        assert!(!diagnostic.contains(password), "{diagnostic}");
        assert!(debug.contains("operator:***@"), "{debug}");
        assert!(diagnostic.contains("operator:***@"), "{diagnostic}");
        assert!(matches!(&config.target, StoreTarget::PostgresUrl(raw) if raw == &url));
    }
}
