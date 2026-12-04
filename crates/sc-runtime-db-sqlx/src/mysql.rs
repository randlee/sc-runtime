use crate::{
    error::map_error,
    pool::MySqlDatabase,
    shared::{driver_method, storage_impl},
};
use sc_storage::{
    AtomicStorage, Filter, FilterOperator, Order, RowDescription, Storage, StorageError,
    StorageErrorKind, StorageRow, StorageValue, Transaction, TransactionDriver, TransactionFuture,
    TransactionMode, TransactionSpec, validate_key, validate_row_type,
};
use sqlx::{Column, MySql, MySqlConnection, QueryBuilder, Row, TypeInfo, ValueRef};
use std::{collections::HashMap, num::NonZeroU32};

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
        _ => return Err(StorageError::invalid_value("unsupported storage value")),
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
            b.push(quote(name)).push(" <=> ");
            bind(b, value)?;
            b.push(" AND ");
            b.push("BINARY ");
        }
        b.push(quote(name)).push(" <=> ");
        bind(b, value)?;
    }
    Ok(())
}
fn filter(b: &mut QueryBuilder<MySql>, f: &Filter) -> Result<(), StorageError> {
    crate::shared::filter(
        b,
        f,
        |b, c| {
            let name = quote(c.column());
            let text = c
                .values()
                .iter()
                .any(|v| matches!(v, StorageValue::Text(_)));
            if c.operator() == FilterOperator::Eq
                && let [StorageValue::Text(value)] = c.values()
            {
                b.push(&name)
                    .push(" = ")
                    .push_bind(value.clone())
                    .push(" AND ");
            }
            if text {
                b.push("BINARY ");
            }
            b.push(name);
        },
        bind,
    )
}
fn is_textual(ty: &str) -> bool {
    ty.ends_with("text") || matches!(ty, "varchar" | "char")
}
fn column_type<'a>(types: &'a HashMap<String, String>, name: &str) -> Option<&'a str> {
    types.get(&name.to_ascii_lowercase()).map(String::as_str)
}
fn decode(
    row: sqlx::mysql::MySqlRow,
    types: &HashMap<String, String>,
) -> Result<Vec<StorageValue>, StorageError> {
    let mut values = Vec::new();
    for (i, col) in row.columns().iter().enumerate() {
        let raw = row.try_get_raw(i).map_err(map_error)?;
        if raw.is_null() {
            values.push(StorageValue::Null);
            continue;
        }
        let db_type = column_type(types, col.name()).unwrap_or("");
        let v = if is_textual(db_type) {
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
                _ => return Err(crate::error::unsupported_type()),
            }
        };
        values.push(v);
    }
    Ok(values)
}
async fn schema_types(
    connection: &mut MySqlConnection,
    row: RowDescription,
) -> Result<HashMap<String, String>, StorageError> {
    let types = sqlx::query_as::<_, (String, String)>("SELECT COLUMN_NAME, CAST(DATA_TYPE AS CHAR CHARACTER SET utf8mb4) FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = ?")
        .bind(row.table)
        .fetch_all(&mut *connection).await.map_err(map_error)?
        .into_iter()
        .map(|(name, ty)| (name.to_ascii_lowercase(), ty))
        .collect();
    Ok(types)
}
pub(crate) struct Driver<'a> {
    pub(crate) connection: &'a mut MySqlConnection,
}
fn aborts_transaction(number: Option<u16>) -> bool {
    matches!(number, Some(1205 | 1206 | 1213))
}
impl TransactionDriver for Driver<'_> {
    fn transaction_aborted(&self, error: &StorageError) -> bool {
        matches!(std::error::Error::source(error).and_then(|source| source.downcast_ref::<sqlx::Error>()), Some(sqlx::Error::Database(database)) if aborts_transaction(crate::error::mysql_error_number(database.as_ref())))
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
    driver_method!(write_insert);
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
            let types = schema_types(self.connection, row).await?;
            let name = quote(order.column());
            let textual = column_type(&types, order.column()).is_some_and(is_textual);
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
                let textual = column_type(&types, k).is_some_and(is_textual);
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
            b.build()
                .fetch_all(&mut *self.connection)
                .await
                .map_err(map_error)?
                .into_iter()
                .map(|value| decode(value, &types))
                .collect()
        })
    }
    driver_method!(count, MySql, quote, filter, StorageError::invalid_value);
}
impl Driver<'_> {
    crate::shared::nullable_write!(MySql, quote, keys, true);
    driver_method!(delete, MySql, quote, keys);

    async fn read_with_types(
        &mut self,
        row: RowDescription,
        key: &[StorageValue],
    ) -> Result<Option<(Vec<StorageValue>, HashMap<String, String>)>, StorageError> {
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
            let key: Vec<_> = crate::shared::row_key(row, values).cloned().collect();
            let matches = self
                .read_with_types(row, &key)
                .await?
                .is_some_and(|(stored, types)| {
                    stored.len() == values.len()
                        && stored.iter().zip(values).zip(row.columns).all(
                            |((actual, expected), column)| match (
                                actual,
                                expected,
                                column_type(&types, column),
                            ) {
                                (
                                    StorageValue::Real(actual),
                                    StorageValue::Real(expected),
                                    Some("float"),
                                ) => *actual == f64::from(*expected as f32),
                                _ => actual == expected,
                            },
                        )
                });
            if !matches {
                return Err(crate::shared::constraint(
                    "a different key violates a unique constraint",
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

storage_impl!(MySqlDatabase, mysql);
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
    fn mysql_transaction_abort_numbers_are_classified() {
        for number in [1205, 1206, 1213] {
            assert!(aborts_transaction(Some(number)), "{number}");
        }
        for number in [1048, 1062, 1364] {
            assert!(!aborts_transaction(Some(number)), "{number}");
        }
        assert!(!aborts_transaction(None));
    }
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
    fn standalone_write_keeps_verification_on_the_transaction_connection() {
        let shared = include_str!("shared.rs");
        let arm = shared
            .split("(mysql, $this:ident, $values:ident, $row_type:ty) => {{")
            .nth(1)
            .unwrap()
            .split("(postgres, $this:ident")
            .next()
            .unwrap();
        assert!(arm.contains("sqlx::Connection::begin(&mut *connection)"));
        assert!(arm.contains("connection: &mut transaction"));
        let call = arm
            .find(".insert_values(sc_storage::row_description::<$row_type>(), &$values, true)")
            .unwrap();
        let commit = arm.find("transaction.commit()").unwrap();
        assert!(call < commit);
        let mysql = include_str!("mysql.rs");
        let write = mysql
            .split("async fn insert_values(")
            .nth(1)
            .unwrap()
            .split("fn write_query(")
            .next()
            .unwrap();
        let upsert = write.find(".execute(&mut *self.connection)").unwrap();
        let verify = write.find(".read_with_types(row, &key)").unwrap();
        assert!(upsert < verify);
        let read = mysql
            .split("async fn read_with_types(")
            .nth(1)
            .unwrap()
            .split("async fn read_all_rows(")
            .next()
            .unwrap();
        assert!(read.contains("schema_types(self.connection, row)"));
        assert!(read.contains(".fetch_optional(&mut *self.connection)"));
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
        let insert = write_query(
            row,
            &[StorageValue::Integer(1), StorageValue::Text("v".into())],
            false,
        )
        .unwrap();
        assert_eq!(
            insert.sql().as_str(),
            "INSERT INTO `a``b` (`id`, `value`) VALUES (?, ?)"
        );
        assert_eq!(
            query.sql().as_str(),
            "INSERT INTO `a``b` (`id`, `value`) VALUES (?, ?) ON DUPLICATE KEY UPDATE `id` = IF(BINARY `id` <=> BINARY VALUES(`id`), VALUES(`id`), `id`), `value` = IF(BINARY `id` <=> BINARY VALUES(`id`), VALUES(`value`), `value`)"
        );
        assert!(
            query
                .sql()
                .as_str()
                .contains("INSERT INTO `a``b` (`id`, `value`) VALUES (?, ?)")
        );
    }
}

#[cfg(test)]
mod filter_tests;
