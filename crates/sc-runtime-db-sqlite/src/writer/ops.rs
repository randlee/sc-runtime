//! Typed operations: statement text is constructed only on a native worker.
use crate::{SqlValue, SqliteWriterError};
use rusqlite::{Connection, params_from_iter};
use sc_storage::{
    Filter, FilterOperator, Order, StorageError, StorageErrorKind, StorageRow, StorageValue,
    validate_key, validate_row_type,
};

#[derive(Clone)]
pub(crate) struct RowType {
    table: &'static str,
    columns: &'static [&'static str],
    keys: &'static [&'static str],
}
impl RowType {
    #[cfg(feature = "async")]
    fn from_description(row: sc_storage::RowDescription) -> Self {
        Self {
            table: row.table,
            columns: row.columns,
            keys: row.key_columns,
        }
    }
    pub(crate) fn of<T: StorageRow>() -> Result<Self, StorageError> {
        validate_row_type::<T>()?;
        Ok(Self {
            table: T::TABLE,
            columns: T::COLUMNS,
            keys: T::KEY_COLUMNS,
        })
    }
    fn table(&self) -> String {
        quote(self.table)
    }
    fn columns(&self) -> String {
        names(self.columns)
    }
    fn predicate(&self) -> String {
        self.keys
            .iter()
            .map(|name| format!("{} COLLATE BINARY IS ?", quote(name)))
            .collect::<Vec<_>>()
            .join(" AND ")
    }
}
pub(crate) enum WriteOp {
    #[cfg(test)]
    Raw { sql: String, params: Vec<SqlValue> },
    Write {
        row: RowType,
        values: Vec<StorageValue>,
    },
    #[cfg(feature = "async")]
    Insert {
        row: RowType,
        values: Vec<StorageValue>,
    },
    Delete {
        row: RowType,
        key: Vec<StorageValue>,
    },
}
impl WriteOp {
    #[cfg(feature = "async")]
    pub(crate) fn from_description(
        row: sc_storage::RowDescription,
        values: Vec<StorageValue>,
        insert: bool,
    ) -> Self {
        let row = RowType::from_description(row);
        if insert {
            Self::Insert { row, values }
        } else {
            Self::Write { row, values }
        }
    }
    pub(crate) fn write<T: StorageRow>(value: &T) -> Result<Self, StorageError> {
        let row = RowType::of::<T>()?;
        let values = value.encode()?;
        if values.len() != T::COLUMNS.len() {
            return Err(invalid_value("encoded value count differs from columns"));
        }
        values.iter().try_for_each(StorageValue::validate)?;
        Ok(Self::Write { row, values })
    }
    pub(crate) fn delete<T: StorageRow>(key: &[StorageValue]) -> Result<Self, StorageError> {
        validate_key::<T>(key)?;
        Ok(Self::Delete {
            row: RowType::of::<T>()?,
            key: key.to_vec(),
        })
    }
    pub(crate) fn stored(&self, changed: u64) -> bool {
        match self {
            Self::Write { .. } => changed == 1,
            #[cfg(feature = "async")]
            Self::Insert { .. } => changed == 1,
            _ => true,
        }
    }
    pub(crate) fn execute(&self, connection: &Connection) -> Result<u64, SqliteWriterError> {
        let (sql, params) = match self {
            #[cfg(feature = "async")]
            Self::Insert { row, values } => return insert(connection, row, values),
            #[cfg(test)]
            Self::Raw { sql, params } => return crate::batch::execute_sql(connection, sql, params),
            Self::Write { row, values } => {
                let key = row
                    .keys
                    .iter()
                    .map(|name| {
                        row.columns
                            .iter()
                            .position(|c| c == name)
                            .and_then(|i| values.get(i))
                            .cloned()
                            .ok_or_else(|| {
                                SqliteWriterError::sqlite(rusqlite::Error::InvalidParameterName(
                                    "missing key column".into(),
                                ))
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                // SQLite unique constraints do not conflict on NULL. Keep the
                // storage key's replacement semantics in that case as well.
                if key.iter().any(|v| matches!(v, StorageValue::Null)) {
                    crate::batch::execute_sql(
                        connection,
                        &format!("DELETE FROM {} WHERE {}", row.table(), row.predicate()),
                        &native_values(&key)?,
                    )?;
                }
                let binds = vec!["?"; row.columns.len()].join(",");
                let updates = row
                    .columns
                    .iter()
                    .map(|c| format!("{}=excluded.{}", quote(c), quote(c)))
                    .collect::<Vec<_>>()
                    .join(",");
                let identity = row
                    .keys
                    .iter()
                    .map(|key| {
                        format!(
                            "{}.{} COLLATE BINARY IS excluded.{} COLLATE BINARY",
                            row.table(),
                            quote(key),
                            quote(key)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" AND ");
                (
                    format!(
                        "INSERT INTO {} ({}) VALUES ({binds}) ON CONFLICT ({}) DO UPDATE SET {updates} WHERE {identity}",
                        row.table(),
                        row.columns(),
                        names(row.keys)
                    ),
                    values,
                )
            }
            Self::Delete { row, key } => (
                format!("DELETE FROM {} WHERE {}", row.table(), row.predicate()),
                key,
            ),
        };
        crate::batch::execute_sql(connection, &sql, &native_values(params)?)
    }
}
pub(crate) enum ReadKind {
    Key(Vec<StorageValue>),
    All,
    Where(Filter, Order, u32),
    Count(Filter),
}
pub(crate) struct ReadOp {
    row: RowType,
    kind: ReadKind,
}
pub(crate) enum ReadOutput {
    Rows(Vec<Vec<StorageValue>>),
    Count(u64),
}
impl ReadOp {
    #[cfg(feature = "async")]
    pub(crate) fn from_description(row: sc_storage::RowDescription, kind: ReadKind) -> Self {
        Self {
            row: RowType::from_description(row),
            kind,
        }
    }
    pub(crate) fn new<T: StorageRow>(kind: ReadKind) -> Result<Self, StorageError> {
        let row = RowType::of::<T>()?;
        match &kind {
            ReadKind::Key(key) => validate_key::<T>(key)?,
            ReadKind::Where(filter, order, _) => {
                filter.validate::<T>()?;
                order.validate::<T>()?;
            }
            ReadKind::Count(filter) => filter.validate::<T>()?,
            ReadKind::All => {}
        }
        Ok(Self { row, kind })
    }
    pub(crate) fn execute(&self, connection: &Connection) -> Result<ReadOutput, SqliteWriterError> {
        let (suffix, values) = match &self.kind {
            ReadKind::Key(key) => (format!(" WHERE {}", self.row.predicate()), key.clone()),
            ReadKind::All => (String::new(), vec![]),
            ReadKind::Where(filter, order, limit) => {
                let (clause, values) = filter_sql(filter)?;
                let direction = if order.is_descending() { "DESC" } else { "ASC" };
                let ties = self
                    .row
                    .keys
                    .iter()
                    .map(|k| format!("{} COLLATE BINARY ASC", quote(k)))
                    .collect::<Vec<_>>()
                    .join(",");
                (
                    format!(
                        "{clause} ORDER BY {} COLLATE BINARY {direction},{ties} LIMIT {limit}",
                        quote(order.column())
                    ),
                    values,
                )
            }
            ReadKind::Count(filter) => filter_sql(filter)?,
        };
        let columns = if matches!(self.kind, ReadKind::Count(_)) {
            "COUNT(*)".to_owned()
        } else {
            self.row.columns()
        };
        let sql = format!("SELECT {columns} FROM {}{suffix}", self.row.table());
        let values = native_values(&values)?;
        if matches!(self.kind, ReadKind::Count(_)) {
            return connection
                .query_row(&sql, params_from_iter(&values), |r| {
                    r.get::<_, i64>(0).and_then(|count| {
                        u64::try_from(count)
                            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, count))
                    })
                })
                .map(ReadOutput::Count)
                .map_err(|error| SqliteWriterError::generated(connection, &sql, error));
        }
        let mut statement = connection
            .prepare(&sql)
            .map_err(SqliteWriterError::prepared)?;
        let rows = statement
            .query_map(params_from_iter(&values), |row| {
                (0..self.row.columns.len())
                    .map(|i| row.get::<_, SqlValue>(i).map(storage_value))
                    .collect()
            })
            .map_err(SqliteWriterError::sqlite)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map(ReadOutput::Rows)
            .map_err(SqliteWriterError::sqlite)
    }
}
fn filter_sql(filter: &Filter) -> Result<(String, Vec<StorageValue>), SqliteWriterError> {
    let mut parts = Vec::new();
    let mut values = Vec::new();
    for condition in filter.conditions() {
        let col = format!("{} COLLATE BINARY", quote(condition.column()));
        let part = match condition.operator() {
            FilterOperator::IsNull => format!("{col} IS NULL"),
            FilterOperator::IsNotNull => format!("{col} IS NOT NULL"),
            FilterOperator::In if condition.values().is_empty() => "0".into(),
            FilterOperator::In => format!(
                "{col} IN ({})",
                vec!["?"; condition.values().len()].join(",")
            ),
            operator => {
                let op = match operator {
                    FilterOperator::Eq => "=",
                    FilterOperator::Lt => "<",
                    FilterOperator::Le => "<=",
                    FilterOperator::Gt => ">",
                    FilterOperator::Ge => ">=",
                    _ => {
                        return Err(SqliteWriterError::sqlite(
                            rusqlite::Error::InvalidParameterName(
                                "unsupported storage operator".into(),
                            ),
                        ));
                    }
                };
                format!("{col} {op} ?")
            }
        };
        parts.push(part);
        values.extend_from_slice(condition.values());
    }
    Ok((
        if parts.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", parts.join(" AND "))
        },
        values,
    ))
}
fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
fn names(columns: &[&str]) -> String {
    columns
        .iter()
        .map(|c| quote(c))
        .collect::<Vec<_>>()
        .join(",")
}
fn native_values(values: &[StorageValue]) -> Result<Vec<SqlValue>, SqliteWriterError> {
    values
        .iter()
        .map(|value| {
            Ok(match value {
                StorageValue::Null => SqlValue::Null,
                StorageValue::Integer(v) => SqlValue::Integer(*v),
                StorageValue::Real(v) => SqlValue::Real(*v),
                StorageValue::Text(v) => SqlValue::Text(v.clone()),
                StorageValue::Blob(v) => SqlValue::Blob(v.clone()),
                _ => {
                    return Err(SqliteWriterError::sqlite(
                        rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::other(
                            "unsupported storage value",
                        ))),
                    ));
                }
            })
        })
        .collect()
}
fn storage_value(value: SqlValue) -> StorageValue {
    match value {
        SqlValue::Null => StorageValue::Null,
        SqlValue::Integer(v) => StorageValue::Integer(v),
        SqlValue::Real(v) => StorageValue::Real(v),
        SqlValue::Text(v) => StorageValue::Text(v),
        SqlValue::Blob(v) => StorageValue::Blob(v),
    }
}
pub(crate) fn invalid_value(message: &str) -> StorageError {
    StorageError::new(
        StorageErrorKind::Other,
        "STO.INVALID_VALUE",
        message,
        false,
        "Supply the declared column values.",
    )
}
pub(crate) fn decode<T: StorageRow>(output: ReadOutput) -> Result<Vec<T>, StorageError> {
    match output {
        ReadOutput::Rows(rows) => rows.into_iter().map(T::decode).collect(),
        ReadOutput::Count(_) => Err(invalid_value("expected rows")),
    }
}
pub(crate) fn count(output: ReadOutput) -> Result<u64, StorageError> {
    match output {
        ReadOutput::Count(count) => Ok(count),
        ReadOutput::Rows(_) => Err(invalid_value("expected count")),
    }
}

pub(crate) fn written(changed: u64) -> Result<(), StorageError> {
    if changed == 1 {
        Ok(())
    } else {
        Err(StorageError::new(
            StorageErrorKind::Constraint,
            "DBSQ.SQLITE",
            "row was not stored; its unique key conflicts under a different comparison",
            false,
            "Use a binary primary or unique key for the row's declared key columns.",
        ))
    }
}

pub(crate) type WriteOpResult = u64;
pub(crate) fn execute(
    op: &WriteOp,
    connection: &Connection,
    _cache: &mut super::stmt_cache::WriterStatementCache,
    _target: &crate::shared_db::SharedDbTarget,
) -> Result<WriteOpResult, crate::AtmError> {
    let changed = op.execute(connection).map_err(|error| {
        crate::AtmError::mailbox_write(error.to_string())
            .with_kind(crate::error::writer_kind(&error))
            .with_cause(error)
    })?;
    if !op.stored(changed) {
        written(changed).map_err(|error| crate::AtmError::validation(error.to_string()))?;
    }
    Ok(changed)
}

#[cfg(feature = "async")]
fn insert(
    connection: &Connection,
    row: &RowType,
    values: &[StorageValue],
) -> Result<u64, SqliteWriterError> {
    let key = row
        .keys
        .iter()
        .map(|name| {
            row.columns
                .iter()
                .position(|column| column == name)
                .and_then(|index| values.get(index))
                .cloned()
                .ok_or_else(|| {
                    SqliteWriterError::sqlite(rusqlite::Error::InvalidParameterName(
                        "missing key column".into(),
                    ))
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if key.iter().any(|v| matches!(v, StorageValue::Null)) {
        let key = native_values(&key)?;
        let sql = format!(
            "SELECT {} FROM {} WHERE {}",
            row.columns(),
            row.table(),
            row.predicate()
        );
        let exists = connection
            .prepare_cached(&sql)
            .and_then(|mut statement| statement.exists(params_from_iter(key)))
            .map_err(|error| SqliteWriterError::generated(connection, &sql, error))?;
        if exists {
            return Err(SqliteWriterError::sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY),
                Some("full storage key already exists".into()),
            )));
        }
    }
    crate::batch::execute_sql(
        connection,
        &format!(
            "INSERT INTO {} ({}) VALUES ({})",
            row.table(),
            row.columns(),
            vec!["?"; row.columns.len()].join(",")
        ),
        &native_values(values)?,
    )
}
