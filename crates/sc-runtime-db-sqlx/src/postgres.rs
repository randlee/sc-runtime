use crate::{error::map_error, pool::PostgresDatabase};
use sc_storage::{
    AtomicStorage, Filter, FilterOperator, Order, RowDescription, Storage, StorageError,
    StorageErrorKind, StorageRow, StorageValue, Transaction, TransactionDriver, TransactionFuture,
    TransactionMode, TransactionSpec, validate_key, validate_row_type,
};
use sqlx::{Column, PgConnection, Postgres, QueryBuilder, Row, TypeInfo, ValueRef};
use std::num::NonZeroU32;

fn desc<T: StorageRow>() -> RowDescription {
    RowDescription {
        table: T::TABLE,
        columns: T::COLUMNS,
        key_columns: T::KEY_COLUMNS,
    }
}
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}
fn cols(s: &[&str]) -> String {
    s.iter().map(|s| quote(s)).collect::<Vec<_>>().join(", ")
}
fn invalid(msg: &str) -> StorageError {
    StorageError::new(
        StorageErrorKind::Other,
        "STO.INVALID_VALUE",
        msg,
        false,
        "Correct the row or value.",
    )
}
fn encode<T: StorageRow>(row: &T) -> Result<Vec<StorageValue>, StorageError> {
    validate_row_type::<T>()?;
    let values = row.encode()?;
    if values.len() != T::COLUMNS.len() {
        return Err(invalid("encoded value count differs from columns"));
    }
    for v in &values {
        v.validate()?;
    }
    Ok(values)
}
fn bind(b: &mut QueryBuilder<'_, Postgres>, v: &StorageValue) -> Result<(), StorageError> {
    match v {
        StorageValue::Null => {
            b.push("NULL");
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
    b: &mut QueryBuilder<'_, Postgres>,
    row: RowDescription,
    key: &[StorageValue],
) -> Result<(), StorageError> {
    for (i, (name, value)) in row.key_columns.iter().zip(key).enumerate() {
        if i != 0 {
            b.push(" AND ");
        }
        b.push(quote(name)).push(" IS NOT DISTINCT FROM ");
        bind(b, value)?;
    }
    Ok(())
}
fn filter(b: &mut QueryBuilder<'_, Postgres>, f: &Filter) -> Result<(), StorageError> {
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
        b.push(name);
        if text {
            b.push(" COLLATE \"C\"");
        }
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
                    b.push("NULL");
                }
            }
        }
    }
    Ok(())
}
fn decode(row: sqlx::postgres::PgRow) -> Result<Vec<StorageValue>, StorageError> {
    let mut values = Vec::new();
    for (i, col) in row.columns().iter().enumerate() {
        let raw = row.try_get_raw(i).map_err(map_error)?;
        if raw.is_null() {
            values.push(StorageValue::Null);
            continue;
        }
        let v = match col.type_info().name() {
            "INT2" => {
                StorageValue::Integer(i64::from(row.try_get::<i16, _>(i).map_err(map_error)?))
            }
            "INT4" => {
                StorageValue::Integer(i64::from(row.try_get::<i32, _>(i).map_err(map_error)?))
            }
            "INT8" => StorageValue::Integer(row.try_get(i).map_err(map_error)?),
            "FLOAT4" => StorageValue::Real(f64::from(row.try_get::<f32, _>(i).map_err(map_error)?)),
            "FLOAT8" => StorageValue::Real(row.try_get(i).map_err(map_error)?),
            "TEXT" | "VARCHAR" | "BPCHAR" | "NAME" => {
                StorageValue::Text(row.try_get(i).map_err(map_error)?)
            }
            "BYTEA" => StorageValue::Blob(row.try_get(i).map_err(map_error)?),
            _ => return Err(invalid("unsupported PostgreSQL column type")),
        };
        values.push(v);
    }
    Ok(values)
}
struct Driver<'a> {
    connection: &'a mut PgConnection,
}
impl TransactionDriver for Driver<'_> {
    fn read<'a>(
        &'a mut self,
        row: RowDescription,
        key: &'a [StorageValue],
    ) -> TransactionFuture<'a, Option<Vec<StorageValue>>> {
        Box::pin(async move {
            let mut b = QueryBuilder::new(format!(
                "SELECT {} FROM {} WHERE ",
                cols(row.columns),
                quote(row.table)
            ));
            keys(&mut b, row, key)?;
            b.build()
                .fetch_optional(&mut *self.connection)
                .await
                .map_err(map_error)?
                .map(decode)
                .transpose()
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
            // The CASE preserves numeric ordering while forcing byte order for textual columns.
            let o = quote(order.column());
            b.push(format!(" ORDER BY CASE WHEN pg_typeof({o})::text IN ('text','character varying','character','name') THEN {o}::text END COLLATE \"C\" {} NULLS {}, {o} {} NULLS {}", if order.is_descending(){"DESC"}else{"ASC"}, if order.is_descending(){"LAST"}else{"FIRST"}, if order.is_descending(){"DESC"}else{"ASC"}, if order.is_descending(){"LAST"}else{"FIRST"}));
            for k in row.key_columns {
                let k = quote(k);
                b.push(format!(", CASE WHEN pg_typeof({k})::text IN ('text','character varying','character','name') THEN {k}::text END COLLATE \"C\" ASC NULLS FIRST, {k} ASC NULLS FIRST"));
            }
            b.push(" LIMIT ").push_bind(i64::from(limit.get()));
            b.build()
                .fetch_all(&mut *self.connection)
                .await
                .map_err(map_error)?
                .into_iter()
                .map(decode)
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
    async fn insert_values(
        &mut self,
        row: RowDescription,
        values: &[StorageValue],
        replace: bool,
    ) -> Result<(), StorageError> {
        let mut b = write_query(row, values, replace)?;
        let result = b
            .build()
            .execute(&mut *self.connection)
            .await
            .map_err(map_error)?;
        if !replace && result.rows_affected() == 0 {
            return Err(StorageError::new(
                StorageErrorKind::Constraint,
                "DBSX.CONSTRAINT",
                "key already exists",
                false,
                "Choose a different key.",
            ));
        }
        Ok(())
    }
}
fn write_query<'a>(
    row: RowDescription,
    values: &[StorageValue],
    replace: bool,
) -> Result<QueryBuilder<'a, Postgres>, StorageError> {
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
    if !replace {
        b.push(" ON CONFLICT DO NOTHING");
    }
    if replace {
        let updates = row
            .columns
            .iter()
            .map(|c| format!("{} = EXCLUDED.{}", quote(c), quote(c)))
            .collect::<Vec<_>>()
            .join(", ");
        b.push(format!(
            " ON CONFLICT ({}) DO UPDATE SET {updates}",
            cols(row.key_columns)
        ));
    }
    Ok(b)
}

impl<T: StorageRow> Storage<T> for PostgresDatabase {
    async fn read(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError> {
        validate_key::<T>(key)?;
        let mut connection = self.pool.acquire().await.map_err(map_error)?;
        Driver {
            connection: &mut connection,
        }
        .read(desc::<T>(), key)
        .await?
        .map(T::decode)
        .transpose()
    }
    async fn read_all(&self) -> Result<Vec<T>, StorageError> {
        validate_row_type::<T>()?;
        let mut connection = self.pool.acquire().await.map_err(map_error)?;
        let sql = format!("SELECT {} FROM {}", cols(T::COLUMNS), quote(T::TABLE));
        sqlx::query(&sql)
            .fetch_all(&mut *connection)
            .await
            .map_err(map_error)?
            .into_iter()
            .map(|r| decode(r).and_then(T::decode))
            .collect()
    }
    async fn write(&self, row: &T) -> Result<(), StorageError> {
        let values = encode(row)?;
        let mut connection = self.pool.acquire().await.map_err(map_error)?;
        Driver {
            connection: &mut connection,
        }
        .write(desc::<T>(), values)
        .await
    }
    async fn read_where(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError> {
        filter.validate::<T>()?;
        order.validate::<T>()?;
        let mut connection = self.pool.acquire().await.map_err(map_error)?;
        Driver {
            connection: &mut connection,
        }
        .read_where(desc::<T>(), filter, order, limit)
        .await?
        .into_iter()
        .map(T::decode)
        .collect()
    }
    async fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
        filter.validate::<T>()?;
        let mut connection = self.pool.acquire().await.map_err(map_error)?;
        Driver {
            connection: &mut connection,
        }
        .count(desc::<T>(), filter)
        .await
    }
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError> {
        validate_key::<T>(key)?;
        let mut connection = self.pool.acquire().await.map_err(map_error)?;
        Driver {
            connection: &mut connection,
        }
        .delete(desc::<T>(), key)
        .await
    }
}
impl AtomicStorage for PostgresDatabase {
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
            let mut transaction = self.pool.begin().await.map_err(map_error)?;
            let isolation = match spec.mode() {
                TransactionMode::ReadOnly => {
                    "SET TRANSACTION ISOLATION LEVEL SERIALIZABLE READ ONLY"
                }
                TransactionMode::ReadWrite => {
                    "SET TRANSACTION ISOLATION LEVEL SERIALIZABLE READ WRITE"
                }
            };
            sqlx::query(isolation)
                .execute(&mut *transaction)
                .await
                .map_err(map_error)?;
            let result = {
                let mut driver = Driver {
                    connection: &mut transaction,
                };
                let mut handle = Transaction::new(&mut driver, spec.mode());
                producer(&mut handle).await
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
    fn postgres_identifiers_are_quoted() {
        assert_eq!(quote("a\"b"), "\"a\"\"b\"");
    }
    #[test]
    fn write_uses_postgres_placeholders_and_quoted_identifiers() {
        let row = RowDescription {
            table: "a\"b",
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
                .contains("INSERT INTO \"a\"\"b\" (\"id\", \"value\") VALUES ($1, $2)")
        );
    }
}
