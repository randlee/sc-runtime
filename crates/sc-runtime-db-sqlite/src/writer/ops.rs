//! Typed operations: statement text is constructed only on a native worker.
use crate::sql::{names, quote};
use crate::{
    SqlValue,
    error::{prepare_error, writer_error},
};
use rusqlite::{Connection, params_from_iter};
use sc_storage::{
    Filter, StorageRow, StorageValue, compat::StorageError, compat::StorageErrorKind,
};

#[derive(Clone)]
pub(crate) struct RowType {
    pub(crate) table: &'static str,
    pub(crate) columns: &'static [&'static str],
    pub(crate) keys: &'static [&'static str],
}
impl RowType {
    pub(crate) fn of<T: StorageRow>() -> Self {
        Self {
            table: T::TABLE,
            columns: T::COLUMNS,
            keys: T::KEY_COLUMNS,
        }
    }
    fn table(&self) -> String {
        quote(self.table)
    }
    fn columns(&self) -> String {
        names(self.columns)
    }
    pub(crate) fn predicate(&self) -> String {
        self.keys
            .iter()
            .map(|name| format!("{} COLLATE BINARY = ?", quote(name)))
            .collect::<Vec<_>>()
            .join(" AND ")
    }
}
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
        let values = value.values()?;
        let row = RowType::of::<T>();
        T::key_values(&values)?;
        Ok(Self::Write { row, values })
    }
    pub(crate) fn delete<T: StorageRow>(key: &[StorageValue]) -> Result<Self, StorageError> {
        Filter::key::<T>(key)?;
        Ok(Self::Delete {
            row: RowType::of::<T>(),
            key: key.to_vec(),
        })
    }
    pub(crate) fn execute(&self, connection: &Connection) -> Result<u64, StorageError> {
        let (sql, params) = match self {
            #[cfg(all(test, feature = "async"))]
            Self::Panic => panic_operation_for_test(),
            #[cfg(test)]
            Self::Raw { sql, params } => return crate::batch::execute_sql(connection, sql, params),
            Self::UserRaw { sql, params } => {
                let _guard = crate::sql::raw_guard::Guard::enter();
                return crate::batch::execute_sql(
                    connection,
                    sql,
                    &native_values(params).map_err(writer_error)?,
                );
            }
            Self::Write { row, values } => {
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
    readonly: bool,
    pub(crate) validate: fn(ReadOutput) -> Result<ReadOutput, StorageError>,
}
impl ReadOp {
    pub(crate) fn raw(sql: String, params: Vec<StorageValue>) -> Self {
        Self {
            sql,
            params,
            readonly: false,
            validate: Ok,
        }
    }
    /// Validates `params` and builds the raw op, shared by every raw-SQL reader.
    pub(crate) fn checked(
        sql: &str,
        params: &[StorageValue],
        readonly: bool,
    ) -> Result<Self, StorageError> {
        params.iter().try_for_each(StorageValue::validate)?;
        Ok(Self::raw(sql.into(), params.to_vec()).read_only(readonly))
    }
    pub(crate) fn read_only(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
        self
    }
    pub(crate) fn execute(&self, conn: &Connection) -> Result<ReadOutput, StorageError> {
        let _guard = crate::sql::raw_guard::Guard::enter();
        let values = native_values(&self.params).map_err(writer_error)?;
        let mut statement = conn.prepare_cached(&self.sql).map_err(|error| {
            // The reader and raw-SQL authorizer (sql/raw_guard.rs) denies at prepare time.
            if error.sqlite_error_code()
                == Some(rusqlite::ErrorCode::AuthorizationForStatementDenied)
            {
                sc_storage::codes::invalid(
                    "raw SQL refuses transaction, savepoint, attach and detach statements, \
                     pragmas with an argument (writes, table_info(x)) and pragma_*() table functions",
                )
            } else {
                prepare_error(error)
            }
        })?;
        if self.readonly && !statement.readonly() {
            return Err(sc_storage::codes::invalid(
                "SqlReader requires a read-only statement",
            ));
        }
        let count = statement.column_count();
        let rows = statement
            .query_map(params_from_iter(&values), |row| {
                (0..count)
                    .map(|i| row.get::<_, SqlValue>(i).map(storage_value))
                    .collect()
            })
            .map_err(writer_error)?;
        let rows = rows.collect::<Result<Vec<_>, _>>().map_err(writer_error)?;
        (self.validate)(rows)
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

pub(crate) type WriteOpResult = u64;
pub(crate) fn execute(
    op: &WriteOp,
    connection: &Connection,
) -> Result<WriteOpResult, StorageError> {
    let changed = op.execute(connection)?;
    if matches!(op, WriteOp::Write { .. }) && changed != 1 {
        return Err(sc_storage::compat::new(
            StorageErrorKind::Constraint,
            crate::constants::CODE_SQLITE,
            "row was not stored; its unique key conflicts under a different comparison",
            false,
            "Use a binary primary or unique key for the row's declared key columns.",
        ));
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
            return Err(sc_storage::compat::new(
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

#[cfg(test)]
mod read_only_test {
    use sc_storage::compat::AdapterError as _;
    #[test]
    fn raw_reader_refuses_delete_returning_without_changing_rows() {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        connection
            .execute_batch("CREATE TABLE items(id INTEGER); INSERT INTO items VALUES(1)")
            .unwrap();
        let op =
            super::ReadOp::raw("DELETE FROM items RETURNING id".into(), vec![]).read_only(true);
        let error = op.execute(&connection).unwrap_err();
        assert_eq!(error.kind(), sc_storage::compat::StorageErrorKind::Other);
        assert_eq!(error.adapter_code(), "STO.INVALID");
        assert!(!error.retryable());
        assert_eq!(
            connection
                .query_row("SELECT COUNT(*) FROM items", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
}
