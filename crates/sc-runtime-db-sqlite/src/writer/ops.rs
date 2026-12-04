//! Typed operations: statement text is constructed only on a native worker.
use crate::{SqlValue, SqliteWriterError};
use rusqlite::{
    Connection, params_from_iter,
    types::{ToSql, ToSqlOutput, ValueRef},
};
use sc_storage::{
    Filter, FilterOperator, Order, StorageError, StorageErrorKind, StorageRow, StorageValue,
    validate_key,
};

use super::sql::{RowType, quote};
use std::borrow::Cow;

pub(crate) enum WriteOp {
    #[cfg(any(test, feature = "blocking"))]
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
    #[cfg(feature = "async")]
    pub(crate) fn delete_description(
        row: sc_storage::RowDescription,
        key: Vec<StorageValue>,
    ) -> Self {
        Self::Delete {
            row: RowType::from_description(row),
            key,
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
            #[cfg(any(test, feature = "blocking"))]
            Self::Raw { sql, params } => return crate::batch::execute_sql(connection, sql, params),
            #[cfg(feature = "async")]
            Self::Insert { row, values } => return insert(connection, row, values),
            Self::Write { row, values } => {
                let key_values = || {
                    row.keys.iter().map(|name| {
                        row.columns
                            .iter()
                            .position(|c| c == name)
                            .and_then(|i| values.get(i))
                            .ok_or_else(|| {
                                SqliteWriterError::sqlite(rusqlite::Error::InvalidParameterName(
                                    "missing key column".into(),
                                ))
                            })
                    })
                };
                // SQLite unique constraints do not conflict on NULL. Keep the
                // storage key's replacement semantics in that case as well.
                let has_null = key_values().try_fold(false, |has_null, value| {
                    value.map(|value| has_null || matches!(value, StorageValue::Null))
                })?;
                if has_null {
                    let key = key_values().collect::<Result<Vec<_>, _>>()?;
                    crate::batch::execute_sql(
                        connection,
                        &row.statements().delete,
                        key.into_iter().map(BoundValue),
                    )?;
                }
                (row.statements(), values)
            }
            Self::Delete { row, key } => {
                let sql = row.statements();
                return crate::batch::execute_sql(
                    connection,
                    &sql.delete,
                    key.iter().map(BoundValue),
                );
            }
        };
        crate::batch::execute_sql(connection, &sql.write, params.iter().map(BoundValue))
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
        let cached = self.row.statements();
        let sql = match &self.kind {
            ReadKind::Key(_) => Cow::Borrowed(cached.key.as_str()),
            ReadKind::All => Cow::Borrowed(cached.select.as_str()),
            ReadKind::Where(filter, order, limit) => {
                let clause = filter_sql(filter)?;
                let direction = if order.is_descending() { "DESC" } else { "ASC" };
                Cow::Owned(format!(
                    "{}{clause} ORDER BY {} COLLATE BINARY {direction},{} LIMIT {limit}",
                    cached.select,
                    quote(order.column()),
                    cached.ties
                ))
            }
            ReadKind::Count(filter) => {
                let clause = filter_sql(filter)?;
                Cow::Owned(format!("{}{clause}", cached.count))
            }
        };
        let (key, filter) = match &self.kind {
            ReadKind::Key(key) => (key.as_slice(), None),
            ReadKind::Where(filter, ..) | ReadKind::Count(filter) => (&[][..], Some(filter)),
            ReadKind::All => (&[][..], None),
        };
        let values = params_from_iter(
            key.iter()
                .chain(
                    filter
                        .into_iter()
                        .flat_map(|f| f.conditions())
                        .flat_map(|c| c.values()),
                )
                .map(BoundValue),
        );
        let mut statement = connection
            .prepare_cached(&sql)
            .map_err(SqliteWriterError::sqlite)?;
        if matches!(self.kind, ReadKind::Count(_)) {
            return statement
                .query_row(values, |r| {
                    r.get::<_, i64>(0).and_then(|count| {
                        u64::try_from(count)
                            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, count))
                    })
                })
                .map(ReadOutput::Count)
                .map_err(SqliteWriterError::sqlite);
        }
        let rows = statement
            .query_map(values, |row| {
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
#[cfg(feature = "async")]
fn key_values<'a>(
    row: &'a RowType,
    values: &'a [StorageValue],
) -> impl Iterator<Item = Result<&'a StorageValue, SqliteWriterError>> {
    row.keys.iter().map(|name| {
        row.columns
            .iter()
            .position(|column| column == name)
            .and_then(|index| values.get(index))
            .ok_or_else(|| {
                SqliteWriterError::sqlite(rusqlite::Error::InvalidParameterName(
                    "missing key column".into(),
                ))
            })
    })
}
#[cfg(feature = "async")]
fn insert(
    connection: &Connection,
    row: &RowType,
    values: &[StorageValue],
) -> Result<u64, SqliteWriterError> {
    let sql = row.statements();
    let has_null = key_values(row, values).try_fold(false, |has_null, value| {
        value.map(|value| has_null || matches!(value, StorageValue::Null))
    })?;
    if has_null {
        let key = key_values(row, values).collect::<Result<Vec<_>, _>>()?;
        let exists = connection
            .prepare_cached(&sql.key)
            .and_then(|mut statement| {
                statement.exists(params_from_iter(key.into_iter().map(BoundValue)))
            })
            .map_err(SqliteWriterError::sqlite)?;
        if exists {
            return Err(SqliteWriterError::sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY),
                Some("full storage key already exists".into()),
            )));
        }
    }
    crate::batch::execute_sql(connection, &sql.insert, values.iter().map(BoundValue))
}
fn filter_sql(filter: &Filter) -> Result<String, SqliteWriterError> {
    let mut parts = Vec::new();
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
    }
    Ok(if parts.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", parts.join(" AND "))
    })
}
struct BoundValue<'a>(&'a StorageValue);
impl ToSql for BoundValue<'_> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::Borrowed(match self.0 {
            StorageValue::Null => ValueRef::Null,
            StorageValue::Integer(v) => ValueRef::Integer(*v),
            StorageValue::Real(v) => ValueRef::Real(*v),
            StorageValue::Text(v) => ValueRef::Text(v.as_bytes()),
            StorageValue::Blob(v) => ValueRef::Blob(v),
            _ => {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    std::io::Error::other("unsupported storage value"),
                )));
            }
        }))
    }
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
            crate::constants::CODE_SQLITE,
            "row was not stored; its unique key conflicts under a different comparison",
            false,
            "Use a binary primary or unique key for the row's declared key columns.",
        ))
    }
}

#[cfg(test)]
mod tests;
