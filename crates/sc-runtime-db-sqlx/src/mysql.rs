use crate::{
    error::map_error,
    pool::MySqlDatabase,
    shared::{desc, encode, invalid, storage_impl},
};
use sc_storage::{
    AtomicStorage, Filter, FilterOperator, Order, RowDescription, Storage, StorageError,
    StorageErrorKind, StorageRow, StorageValue, Transaction, TransactionDriver, TransactionFuture,
    TransactionMode, TransactionSpec, validate_key, validate_row_type,
};
use sqlx::{Column, MySql, MySqlConnection, QueryBuilder, Row, TypeInfo, ValueRef};
use std::num::NonZeroU32;

fn quote(s: &str) -> String {
    format!("`{}`", s.replace('`', "``"))
}
fn cols(s: &[&str]) -> String {
    s.iter().map(|s| quote(s)).collect::<Vec<_>>().join(", ")
}
fn bind(b: &mut QueryBuilder<MySql>, v: &StorageValue) -> Result<(), StorageError> {
    match v {
        StorageValue::Null => {
            b.push_bind(Option::<String>::None);
        }
        StorageValue::Integer(x) => {
            b.push_bind(*x);
        }
        StorageValue::Real(x) => {
            b.push_bind(*x);
        }
        StorageValue::Text(x) => {
            b.push_bind(x.clone());
        }
        StorageValue::Blob(x) => {
            b.push_bind(x.clone());
        }
        _ => return Err(invalid("unsupported storage value")),
    }
    Ok(())
}
fn keys(
    b: &mut QueryBuilder<MySql>,
    row: RowDescription,
    key: &[StorageValue],
) -> Result<(), StorageError> {
    for (i, (name, value)) in row.key_columns.iter().zip(key).enumerate() {
        if i != 0 {
            b.push(" AND ");
        }
        if matches!(value, StorageValue::Text(_)) {
            b.push("BINARY ");
        }
        b.push(quote(name)).push(" <=> ");
        bind(b, value)?;
    }
    Ok(())
}
fn filter(b: &mut QueryBuilder<MySql>, f: &Filter) -> Result<(), StorageError> {
    if f.conditions().is_empty() {
        return Ok(());
    }
    b.push(" WHERE ");
    for (i, c) in f.conditions().iter().enumerate() {
        if i != 0 {
            b.push(" AND ");
        }
        let name = quote(c.column());
        let text = c
            .values()
            .iter()
            .any(|v| matches!(v, StorageValue::Text(_)));
        if text {
            b.push("BINARY ");
        }
        b.push(name);
        match c.operator() {
            FilterOperator::IsNull => {
                b.push(" IS NULL");
            }
            FilterOperator::IsNotNull => {
                b.push(" IS NOT NULL");
            }
            FilterOperator::In => {
                if c.values().is_empty() {
                    b.push(" IN (NULL)");
                } else {
                    b.push(" IN (");
                    for (n, v) in c.values().iter().enumerate() {
                        if n > 0 {
                            b.push(", ");
                        }
                        bind(b, v)?;
                    }
                    b.push(")");
                }
            }
            op => {
                b.push(match op {
                    FilterOperator::Eq => " = ",
                    FilterOperator::Lt => " < ",
                    FilterOperator::Le => " <= ",
                    FilterOperator::Gt => " > ",
                    FilterOperator::Ge => " >= ",
                    _ => return Err(invalid("unsupported filter operator")),
                });
                if let Some(v) = c.values().first() {
                    bind(b, v)?;
                } else {
                    return Err(invalid("missing filter operand"));
                }
            }
        }
    }
    Ok(())
}
fn decode(row: sqlx::mysql::MySqlRow, types: &[String]) -> Result<Vec<StorageValue>, StorageError> {
    let mut values = Vec::new();
    for (i, col) in row.columns().iter().enumerate() {
        let raw = row.try_get_raw(i).map_err(map_error)?;
        if raw.is_null() {
            values.push(StorageValue::Null);
            continue;
        }
        let db_type = types.get(i).map(String::as_str).unwrap_or("");
        let v = if matches!(
            db_type,
            "varchar" | "char" | "text" | "tinytext" | "mediumtext" | "longtext"
        ) {
            StorageValue::Text(row.try_get_unchecked(i).map_err(map_error)?)
        } else {
            match col.type_info().name() {
                "SMALLINT" => {
                    StorageValue::Integer(i64::from(row.try_get::<i16, _>(i).map_err(map_error)?))
                }
                "INT" | "INTEGER" | "MEDIUMINT" => {
                    StorageValue::Integer(i64::from(row.try_get::<i32, _>(i).map_err(map_error)?))
                }
                "BIGINT" => StorageValue::Integer(row.try_get(i).map_err(map_error)?),
                "FLOAT" => {
                    StorageValue::Real(f64::from(row.try_get::<f32, _>(i).map_err(map_error)?))
                }
                "DOUBLE" => StorageValue::Real(row.try_get(i).map_err(map_error)?),
                "TEXT" | "VARCHAR" | "CHAR" | "TINYTEXT" | "MEDIUMTEXT" | "LONGTEXT" => {
                    StorageValue::Text(row.try_get(i).map_err(map_error)?)
                }
                "BLOB" | "TINYBLOB" | "MEDIUMBLOB" | "LONGBLOB" | "BINARY" | "VARBINARY" => {
                    StorageValue::Blob(row.try_get(i).map_err(map_error)?)
                }
                _ => return Err(invalid("unsupported MySQL column type")),
            }
        };
        values.push(v);
    }
    Ok(values)
}
async fn schema_types(
    connection: &mut MySqlConnection,
    row: RowDescription,
) -> Result<Vec<String>, StorageError> {
    let mut types = Vec::with_capacity(row.columns.len());
    for name in row.columns {
        let ty: Option<String> = sqlx::query_scalar("SELECT CAST(DATA_TYPE AS CHAR CHARACTER SET utf8mb4) FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = ? AND column_name = ?")
            .bind(row.table).bind(*name).fetch_optional(&mut *connection).await.map_err(map_error)?;
        types.push(ty.unwrap_or_default());
    }
    Ok(types)
}
pub(crate) struct Driver<'a> {
    pub(crate) connection: &'a mut MySqlConnection,
}
impl TransactionDriver for Driver<'_> {
    fn transaction_aborted(&self, error: &StorageError) -> bool {
        matches!(std::error::Error::source(error).and_then(|source| source.downcast_ref::<sqlx::Error>()), Some(sqlx::Error::Database(database)) if crate::error::mysql_error_number(database.as_ref()) == Some(1213))
    }
    fn read<'a>(
        &'a mut self,
        row: RowDescription,
        key: &'a [StorageValue],
    ) -> TransactionFuture<'a, Option<Vec<StorageValue>>> {
        Box::pin(async move {
            Ok(self
                .read_with_types(row, key)
                .await?
                .map(|(values, _)| values))
        })
    }
    fn write<'a>(
        &'a mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> TransactionFuture<'a, ()> {
        Box::pin(async move { self.insert_values(row, &values, true).await })
    }
    fn insert<'a>(
        &'a mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> TransactionFuture<'a, ()> {
        Box::pin(async move { self.insert_values(row, &values, false).await })
    }
    fn read_where<'a>(
        &'a mut self,
        row: RowDescription,
        f: &'a Filter,
        order: &'a Order,
        limit: NonZeroU32,
    ) -> TransactionFuture<'a, Vec<Vec<StorageValue>>> {
        Box::pin(async move {
            let mut b = QueryBuilder::new(format!(
                "SELECT {} FROM {}",
                cols(row.columns),
                quote(row.table)
            ));
            filter(&mut b, f)?;
            let name = quote(order.column());
            let ty: Option<String> = sqlx::query_scalar("SELECT CAST(DATA_TYPE AS CHAR CHARACTER SET utf8mb4) FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = ? AND column_name = ?")
                .bind(row.table).bind(order.column()).fetch_optional(&mut *self.connection).await.map_err(map_error)?;
            let textual = ty.as_deref().is_some_and(|t| {
                matches!(
                    t,
                    "text" | "tinytext" | "mediumtext" | "longtext" | "varchar" | "char"
                )
            });
            let ordered = if textual {
                format!("BINARY {name}")
            } else {
                name
            };
            b.push(format!(
                " ORDER BY {ordered} {}",
                if order.is_descending() { "DESC" } else { "ASC" }
            ));
            for k in row.key_columns {
                let ty: Option<String> = sqlx::query_scalar("SELECT CAST(DATA_TYPE AS CHAR CHARACTER SET utf8mb4) FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = ? AND column_name = ?")
                    .bind(row.table).bind(*k).fetch_optional(&mut *self.connection).await.map_err(map_error)?;
                let textual = ty.as_deref().is_some_and(|t| {
                    matches!(
                        t,
                        "text" | "tinytext" | "mediumtext" | "longtext" | "varchar" | "char"
                    )
                });
                let name = quote(k);
                b.push(format!(
                    ", {} ASC",
                    if textual {
                        format!("BINARY {name}")
                    } else {
                        name
                    }
                ));
            }
            b.push(" LIMIT ").push_bind(i64::from(limit.get()));
            let types = schema_types(self.connection, row).await?;
            b.build()
                .fetch_all(&mut *self.connection)
                .await
                .map_err(map_error)?
                .into_iter()
                .map(|value| decode(value, &types))
                .collect()
        })
    }
    fn count<'a>(&'a mut self, row: RowDescription, f: &'a Filter) -> TransactionFuture<'a, u64> {
        Box::pin(async move {
            let mut b = QueryBuilder::new(format!("SELECT COUNT(*) FROM {}", quote(row.table)));
            filter(&mut b, f)?;
            let row = b
                .build()
                .fetch_one(&mut *self.connection)
                .await
                .map_err(map_error)?;
            let n: i64 = row.try_get(0).map_err(map_error)?;
            u64::try_from(n).map_err(|_| invalid("negative count"))
        })
    }
}
impl Driver<'_> {
    fn delete<'a>(
        &'a mut self,
        row: RowDescription,
        key: &'a [StorageValue],
    ) -> TransactionFuture<'a, bool> {
        Box::pin(async move {
            let mut b = QueryBuilder::new(format!("DELETE FROM {} WHERE ", quote(row.table)));
            keys(&mut b, row, key)?;
            Ok(b.build()
                .execute(&mut *self.connection)
                .await
                .map_err(map_error)?
                .rows_affected()
                > 0)
        })
    }

    async fn read_with_types(
        &mut self,
        row: RowDescription,
        key: &[StorageValue],
    ) -> Result<Option<(Vec<StorageValue>, Vec<String>)>, StorageError> {
        let mut b = QueryBuilder::new(format!(
            "SELECT {} FROM {} WHERE ",
            cols(row.columns),
            quote(row.table)
        ));
        keys(&mut b, row, key)?;
        let types = schema_types(self.connection, row).await?;
        b.build()
            .fetch_optional(&mut *self.connection)
            .await
            .map_err(map_error)?
            .map(|value| decode(value, &types).map(|values| (values, types)))
            .transpose()
    }
    async fn read_all_rows(
        &mut self,
        row: RowDescription,
    ) -> Result<Vec<Vec<StorageValue>>, StorageError> {
        let types = schema_types(self.connection, row).await?;
        let sql = format!("SELECT {} FROM {}", cols(row.columns), quote(row.table));
        QueryBuilder::<MySql>::new(sql)
            .build()
            .fetch_all(&mut *self.connection)
            .await
            .map_err(map_error)?
            .into_iter()
            .map(|value| decode(value, &types))
            .collect()
    }
    async fn insert_values(
        &mut self,
        row: RowDescription,
        values: &[StorageValue],
        replace: bool,
    ) -> Result<(), StorageError> {
        let mut b = write_query(row, values, replace)?;
        b.build()
            .execute(&mut *self.connection)
            .await
            .map_err(map_error)?;
        if replace {
            let key = row
                .key_columns
                .iter()
                .map(|name| {
                    row.columns
                        .iter()
                        .position(|c| c == name)
                        .and_then(|index| values.get(index))
                        .cloned()
                        .ok_or_else(|| invalid("missing key value"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let matches =
                self.read_with_types(row, &key)
                    .await?
                    .is_some_and(|(stored, types)| {
                        stored.len() == values.len()
                            && stored.iter().zip(values).zip(&types).all(
                                |((actual, expected), ty)| match (actual, expected, ty.as_str()) {
                                    (
                                        StorageValue::Real(actual),
                                        StorageValue::Real(expected),
                                        "float",
                                    ) => *actual == f64::from(*expected as f32),
                                    _ => actual == expected,
                                },
                            )
                    });
            if !matches {
                return Err(StorageError::new(
                    StorageErrorKind::Constraint,
                    "DBSX.CONSTRAINT",
                    "a different key violates a unique constraint",
                    false,
                    "Choose a different key.",
                ));
            }
        }
        Ok(())
    }
}
fn write_query(
    row: RowDescription,
    values: &[StorageValue],
    replace: bool,
) -> Result<QueryBuilder<MySql>, StorageError> {
    let mut b = QueryBuilder::new(format!(
        "INSERT INTO {} ({}) VALUES (",
        quote(row.table),
        cols(row.columns)
    ));
    for (i, v) in values.iter().enumerate() {
        if i > 0 {
            b.push(", ");
        }
        bind(&mut b, v)?;
    }
    b.push(")");
    if replace {
        let keys = row
            .key_columns
            .iter()
            .map(|k| format!("BINARY {} <=> BINARY VALUES({})", quote(k), quote(k)))
            .collect::<Vec<_>>()
            .join(" AND ");
        let updates = row
            .columns
            .iter()
            .map(|c| {
                format!(
                    "{} = IF({keys}, VALUES({}), {})",
                    quote(c),
                    quote(c),
                    quote(c)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        b.push(format!(" ON DUPLICATE KEY UPDATE {updates}"));
    }
    Ok(b)
}

storage_impl!(MySqlDatabase);
impl AtomicStorage for MySqlDatabase {
    async fn transaction<R, F>(
        &self,
        spec: &TransactionSpec,
        mut producer: F,
    ) -> Result<R, StorageError>
    where
        R: Send,
        F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
    {
        for attempt in 0..=self.retries {
            let mut connection = self.pool.acquire().await.map_err(map_error)?;
            let isolation = match spec.mode() {
                TransactionMode::ReadOnly => {
                    "SET TRANSACTION ISOLATION LEVEL SERIALIZABLE, READ ONLY"
                }
                TransactionMode::ReadWrite => {
                    "SET TRANSACTION ISOLATION LEVEL SERIALIZABLE, READ WRITE"
                }
            };
            sqlx::query(isolation)
                .execute(&mut *connection)
                .await
                .map_err(map_error)?;
            let mut transaction = sqlx::Connection::begin(&mut *connection)
                .await
                .map_err(map_error)?;
            let result = {
                let mut driver = Driver {
                    connection: &mut transaction,
                };
                let mut handle = Transaction::new(&mut driver, spec.mode());
                let result = producer(&mut handle).await;
                handle.finish(result)
            };
            match result {
                Ok(value) => match transaction.commit().await {
                    Ok(()) => return Ok(value),
                    Err(error) => {
                        let error = map_error(error);
                        if error.kind() == StorageErrorKind::Conflict && attempt < self.retries {
                            continue;
                        }
                        return Err(error);
                    }
                },
                Err(error) => {
                    transaction.rollback().await.map_err(map_error)?;
                    if error.kind() == StorageErrorKind::Conflict && attempt < self.retries {
                        continue;
                    }
                    return Err(error);
                }
            }
        }
        Err(StorageError::new(
            StorageErrorKind::Conflict,
            "DBSX.CONFLICT",
            "serialization retries exhausted",
            true,
            "Retry the transaction.",
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn null_values_use_bound_placeholders_in_writes_keys_and_filters() {
        use sc_storage::{Condition, FilterOperator};
        let row = RowDescription {
            table: "items",
            columns: &["id", "score"],
            key_columns: &["id"],
        };
        let write =
            write_query(row, &[StorageValue::Integer(1), StorageValue::Null], true).unwrap();
        assert!(write.sql().as_str().contains("VALUES (?, ?)"));
        let mut key = QueryBuilder::new("SELECT 1 WHERE ");
        keys(&mut key, row, &[StorageValue::Null]).unwrap();
        assert!(key.sql().as_str().contains("?"));
        let f = Filter::new(vec![
            Condition::new::<sc_storage::conformance::Item>(
                "score",
                FilterOperator::Eq,
                vec![StorageValue::Null],
            )
            .unwrap(),
        ])
        .unwrap();
        let mut predicate = QueryBuilder::new("SELECT 1");
        filter(&mut predicate, &f).unwrap();
        assert!(predicate.sql().as_str().contains("?"));
    }
    #[test]
    fn write_uses_mysql_placeholders_and_quoted_identifiers() {
        let row = RowDescription {
            table: "a`b",
            columns: &["id", "value"],
            key_columns: &["id"],
        };
        let query = write_query(
            row,
            &[StorageValue::Integer(1), StorageValue::Text("v".into())],
            true,
        )
        .unwrap();
        assert!(
            query
                .sql()
                .as_str()
                .contains("INSERT INTO `a``b` (`id`, `value`) VALUES (?, ?)")
        );
    }
}
