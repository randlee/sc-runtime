//! Typed operations: statement text is constructed only on a native worker.
use crate::{
    SqlValue,
    error::{prepare_error, writer_error},
};
use rusqlite::{Connection, params_from_iter};
use sc_storage::{
    Filter, FilterOperator, Order, RowDescription, StorageError, StorageErrorKind, StorageRow,
    StorageValue, validate_key, validate_row_type,
};

fn row_type<T: StorageRow>() -> Result<RowDescription, StorageError> {
    validate_row_type::<T>()?;
    Ok(RowDescription::of::<T>())
}
fn predicate(keys: &[&str]) -> String {
    keys.iter()
        .map(|name| format!("{} COLLATE BINARY IS ?", quote(name)))
        .collect::<Vec<_>>()
        .join(" AND ")
}
pub(crate) enum WriteOp {
    #[cfg(all(test, feature = "async"))]
    Panic,
    Insert {
        row: RowDescription,
        values: Vec<StorageValue>,
    },
    #[cfg(test)]
    Raw { sql: String, params: Vec<SqlValue> },
    Write {
        row: RowDescription,
        values: Vec<StorageValue>,
    },
    Delete {
        row: RowDescription,
        key: Vec<StorageValue>,
    },
}
impl WriteOp {
    pub(crate) fn from_description(
        row: sc_storage::RowDescription,
        values: Vec<StorageValue>,
        insert: bool,
    ) -> Self {
        if insert {
            Self::Insert { row, values }
        } else {
            Self::Write { row, values }
        }
    }

    pub(crate) fn write<T: StorageRow>(value: &T) -> Result<Self, StorageError> {
        let row = row_type::<T>()?;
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
            row: row_type::<T>()?,
            key: key.to_vec(),
        })
    }
    pub(crate) fn stored(&self, changed: u64) -> bool {
        !matches!(self, Self::Write { .. } | Self::Insert { .. }) || changed == 1
    }
    pub(crate) fn execute(&self, connection: &Connection) -> Result<u64, StorageError> {
        let (sql, params) = match self {
            #[cfg(all(test, feature = "async"))]
            Self::Panic => panic_operation_for_test(),
            Self::Insert { row, values } => return insert(connection, row, values),
            #[cfg(test)]
            Self::Raw { sql, params } => return crate::batch::execute_sql(connection, sql, params),
            Self::Write { row, values } => {
                let key = row
                    .key_columns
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
                    .key_columns
                    .iter()
                    .map(|key| {
                        format!(
                            "{}.{} COLLATE BINARY IS excluded.{} COLLATE BINARY",
                            quote(row.table),
                            quote(key),
                            quote(key)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" AND ");
                (
                    format!(
                        "INSERT INTO {} ({}) VALUES ({binds}) ON CONFLICT ({}) DO UPDATE SET {updates} WHERE {identity}",
                        quote(row.table),
                        names(row.columns),
                        names(row.key_columns)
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
pub(crate) enum ReadKind {
    Key(Vec<StorageValue>),
    All,
    Where(Filter, Order, u32),
    Count(Filter),
}
pub(crate) struct ReadOp {
    row: RowDescription,
    kind: ReadKind,
}
pub(crate) enum ReadOutput {
    Rows(Vec<Vec<StorageValue>>),
    Count(u64),
}
impl ReadOp {
    pub(crate) fn from_description(row: sc_storage::RowDescription, kind: ReadKind) -> Self {
        Self { row, kind }
    }

    pub(crate) fn new<T: StorageRow>(kind: ReadKind) -> Result<Self, StorageError> {
        let row = row_type::<T>()?;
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
    pub(crate) fn execute(&self, connection: &Connection) -> Result<ReadOutput, StorageError> {
        let (suffix, values) = match &self.kind {
            ReadKind::Key(key) => (
                format!(" WHERE {}", predicate(self.row.key_columns)),
                key.clone(),
            ),
            ReadKind::All => (String::new(), vec![]),
            ReadKind::Where(filter, order, limit) => {
                let (clause, values) = filter_sql(filter).map_err(writer_error)?;
                let direction = if order.is_descending() { "DESC" } else { "ASC" };
                let ties = self
                    .row
                    .key_columns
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
            ReadKind::Count(filter) => filter_sql(filter).map_err(writer_error)?,
        };
        let columns = if matches!(self.kind, ReadKind::Count(_)) {
            "COUNT(*)".to_owned()
        } else {
            names(self.row.columns)
        };
        let sql = format!("SELECT {columns} FROM {}{suffix}", quote(self.row.table));
        let values = native_values(&values).map_err(writer_error)?;
        let mut statement = connection.prepare(&sql).map_err(prepare_error)?;
        if matches!(self.kind, ReadKind::Count(_)) {
            return statement
                .query_row(params_from_iter(&values), |r| {
                    r.get::<_, i64>(0).and_then(|count| {
                        u64::try_from(count)
                            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, count))
                    })
                })
                .map(ReadOutput::Count)
                .map_err(writer_error);
        }
        let rows = statement
            .query_map(params_from_iter(&values), |row| {
                (0..self.row.columns.len())
                    .map(|i| row.get::<_, SqlValue>(i).map(storage_value))
                    .collect()
            })
            .map_err(writer_error)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map(ReadOutput::Rows)
            .map_err(writer_error)
    }
}
fn filter_sql(filter: &Filter) -> Result<(String, Vec<StorageValue>), rusqlite::Error> {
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
                        return Err(rusqlite::Error::InvalidParameterName(
                            "unsupported storage operator".into(),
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
) -> Result<WriteOpResult, StorageError> {
    let changed = op.execute(connection)?;
    if !op.stored(changed) {
        written(changed)?;
    }
    Ok(changed)
}

fn delete(
    connection: &Connection,
    row: &RowDescription,
    key: &[StorageValue],
) -> Result<u64, StorageError> {
    let params = native_values(key).map_err(writer_error)?;
    let changed = crate::batch::execute_sql(
        connection,
        &format!(
            "DELETE FROM {} WHERE {}",
            quote(row.table),
            predicate(row.key_columns)
        ),
        &params,
    )?;
    if changed == 0 {
        let remains = connection
            .prepare_cached(&format!(
                "SELECT 1 FROM {} WHERE {}",
                quote(row.table),
                predicate(row.key_columns)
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

fn insert(
    connection: &Connection,
    row: &RowDescription,
    values: &[StorageValue],
) -> Result<u64, StorageError> {
    let key = row
        .key_columns
        .iter()
        .map(|name| {
            row.columns
                .iter()
                .position(|column| column == name)
                .and_then(|index| values.get(index))
                .cloned()
                .ok_or_else(|| {
                    writer_error(rusqlite::Error::InvalidParameterName(
                        "missing key column".into(),
                    ))
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if key.iter().any(|v| matches!(v, StorageValue::Null)) {
        let key = native_values(&key).map_err(writer_error)?;
        let exists = connection
            .prepare_cached(&format!(
                "SELECT {} FROM {} WHERE {}",
                names(row.columns),
                quote(row.table),
                predicate(row.key_columns)
            ))
            .and_then(|mut statement| statement.exists(params_from_iter(key)))
            .map_err(writer_error)?;
        if exists {
            return Err(StorageError::new(
                StorageErrorKind::Constraint,
                crate::constants::CODE_SQLITE,
                "full storage key already exists",
                false,
                "Use write to replace the existing row, or choose another full key.",
            ));
        }
    }
    crate::batch::execute_sql(
        connection,
        &format!(
            "INSERT INTO {} ({}) VALUES ({})",
            quote(row.table),
            names(row.columns),
            vec!["?"; row.columns.len()].join(",")
        ),
        &native_values(values).map_err(writer_error)?,
    )
}

pub(crate) fn rows(output: ReadOutput) -> Result<Vec<Vec<StorageValue>>, StorageError> {
    match output {
        ReadOutput::Rows(rows) => Ok(rows),
        ReadOutput::Count(_) => Err(invalid_value("expected rows")),
    }
}

#[cfg(feature = "async")]
#[cfg(test)]
fn panic_operation_for_test() -> ! {
    panic!("controlled native operation panic")
}
