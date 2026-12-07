//! Typed operations: statement text is constructed only on a native worker.
use crate::revision3::{names, quote};
use crate::{
    SqlValue,
    error::{prepare_error, writer_error},
};
use rusqlite::{Connection, params_from_iter};
use sc_storage::{StorageError, StorageErrorKind, StorageRow, StorageValue};

#[derive(Clone)]
pub(crate) struct RowType {
    pub(crate) table: &'static str,
    pub(crate) columns: &'static [&'static str],
    pub(crate) keys: &'static [&'static str],
}
impl RowType {
    pub(crate) fn of<T: StorageRow>() -> Result<Self, StorageError> {
        crate::revision3::row_type::<T>()?;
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
#[derive(Clone)]
pub(crate) enum WriteOp {
    #[cfg(all(test, feature = "async"))]
    Panic,
    #[cfg(test)]
    Raw { sql: String, params: Vec<SqlValue> },
    UserRaw {
        sql: String,
        params: Vec<StorageValue>,
    },
    Write {
        row: RowType,
        values: Vec<StorageValue>,
    },
    Delete {
        row: RowType,
        key: Vec<StorageValue>,
    },
}
impl WriteOp {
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
        crate::revision3::key_sql::<T>(key)?;
        Ok(Self::Delete {
            row: RowType::of::<T>()?,
            key: key.to_vec(),
        })
    }
    pub(crate) fn stored(&self, changed: u64) -> bool {
        !matches!(self, Self::Write { .. }) || changed == 1
    }
    pub(crate) fn execute(&self, connection: &Connection) -> Result<u64, StorageError> {
        let (sql, params) = match self {
            #[cfg(all(test, feature = "async"))]
            Self::Panic => panic_operation_for_test(),
            #[cfg(test)]
            Self::Raw { sql, params } => return crate::batch::execute_sql(connection, sql, params),
            Self::UserRaw { sql, params } => {
                let _guard = crate::revision3::raw_guard::Guard::enter();
                return crate::batch::execute_sql(
                    connection,
                    sql,
                    &native_values(params).map_err(writer_error)?,
                );
            }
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
                                rusqlite::Error::InvalidParameterName("missing key column".into())
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(writer_error)?;
                // SQLite unique constraints do not conflict on NULL. Keep the
                // storage key's replacement semantics in that case as well.
                if key.iter().any(|v| matches!(v, StorageValue::Null)) {
                    delete(connection, row, &key)?;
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
            Self::Delete { row, key } => return delete(connection, row, key),
        };
        crate::batch::execute_sql(
            connection,
            &sql,
            &native_values(params).map_err(writer_error)?,
        )
    }
}
pub(crate) type ReadOutput = Vec<Vec<StorageValue>>;
pub(crate) struct ReadOp {
    sql: String,
    params: Vec<StorageValue>,
}
impl ReadOp {
    pub(crate) fn raw(sql: String, params: Vec<StorageValue>) -> Self {
        Self { sql, params }
    }
    pub(crate) fn execute(&self, connection: &Connection) -> Result<ReadOutput, StorageError> {
        let _guard = crate::revision3::raw_guard::Guard::enter();
        let values = native_values(&self.params).map_err(writer_error)?;
        let mut statement = connection.prepare(&self.sql).map_err(prepare_error)?;
        let count = statement.column_count();
        let rows = statement
            .query_map(params_from_iter(&values), |row| {
                (0..count)
                    .map(|i| row.get::<_, SqlValue>(i).map(storage_value))
                    .collect()
            })
            .map_err(writer_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(writer_error)
    }
}
fn native_values(values: &[StorageValue]) -> Result<Vec<SqlValue>, rusqlite::Error> {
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
                    return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                        std::io::Error::other("unsupported storage value"),
                    )));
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
) -> Result<WriteOpResult, StorageError> {
    let changed = op.execute(connection)?;
    if !op.stored(changed) {
        written(changed)?;
    }
    Ok(changed)
}

fn delete(
    connection: &Connection,
    row: &RowType,
    key: &[StorageValue],
) -> Result<u64, StorageError> {
    let params = native_values(key).map_err(writer_error)?;
    let changed = crate::batch::execute_sql(
        connection,
        &format!("DELETE FROM {} WHERE {}", row.table(), row.predicate()),
        &params,
    )?;
    if changed == 0 {
        let remains = connection
            .prepare_cached(&format!(
                "SELECT 1 FROM {} WHERE {}",
                row.table(),
                row.predicate()
            ))
            .and_then(|mut statement| statement.exists(params_from_iter(params)))
            .map_err(writer_error)?;
        if remains {
            return Err(StorageError::new(
                StorageErrorKind::Constraint,
                crate::constants::CODE_SQLITE,
                "row was not deleted; its full key still exists",
                false,
                "Inspect DELETE triggers and table constraints that refused this operation.",
            ));
        }
    }
    Ok(changed)
}

#[cfg(feature = "async")]
#[cfg(test)]
fn panic_operation_for_test() -> ! {
    panic!("controlled native operation panic")
}
