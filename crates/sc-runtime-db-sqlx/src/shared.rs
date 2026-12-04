use sc_storage::{
    Condition, Filter, FilterOperator, RowDescription, StorageError, StorageErrorKind, StorageRow,
    StorageValue, TransactionFuture, validate_row_type,
};
pub(crate) type CountFuture<'a> = TransactionFuture<'a, u64>;
pub(crate) type DeleteFuture<'a> = TransactionFuture<'a, bool>;
pub(crate) type DeleteKey<'a> = &'a [StorageValue];
pub(crate) fn desc<T: StorageRow>() -> RowDescription {
    RowDescription {
        table: T::TABLE,
        columns: T::COLUMNS,
        key_columns: T::KEY_COLUMNS,
    }
}
pub(crate) fn invalid(msg: &str) -> StorageError {
    StorageError::new(
        StorageErrorKind::Other,
        "STO.INVALID_VALUE",
        msg,
        false,
        "Correct the row or value.",
    )
}
pub(crate) fn encode<T: StorageRow>(row: &T) -> Result<Vec<StorageValue>, StorageError> {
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

pub(crate) fn filter<DB: sqlx::Database>(
    b: &mut sqlx::QueryBuilder<DB>,
    f: &Filter,
    mut column: impl FnMut(&mut sqlx::QueryBuilder<DB>, &Condition),
    mut bind: impl FnMut(&mut sqlx::QueryBuilder<DB>, &StorageValue) -> Result<(), StorageError>,
) -> Result<(), StorageError> {
    if f.conditions().is_empty() {
        return Ok(());
    }
    b.push(" WHERE ");
    for (i, c) in f.conditions().iter().enumerate() {
        if i != 0 {
            b.push(" AND ");
        }
        column(b, c);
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

macro_rules! driver_method {
    (count, $database:ty, $quote:path, $filter:path, $invalid:path) => {
        fn count<'a>(&'a mut self, row: RowDescription, f: &'a Filter) -> CountFuture<'a> {
            Box::pin(async move {
                let table = $quote(row.table);
                let mut b = QueryBuilder::<$database>::new(format!("SELECT COUNT(*) FROM {table}"));
                $filter(&mut b, f)?;
                let executor = &mut *self.connection;
                let row = b.build().fetch_one(executor).await.map_err(map_error)?;
                let n: i64 = row.try_get(0).map_err(map_error)?;
                u64::try_from(n).map_err(|_| $invalid("negative count"))
            })
        }
    };
    (delete, $database:ty, $quote:path, $keys:path) => {
        fn delete<'a>(&'a mut self, row: RowDescription, key: DeleteKey<'a>) -> DeleteFuture<'a> {
            Box::pin(async move {
                let table = $quote(row.table);
                let mut b = QueryBuilder::<$database>::new(format!("DELETE FROM {table} WHERE "));
                $keys(&mut b, row, key)?;
                let executor = &mut *self.connection;
                let result = b.build().execute(executor).await.map_err(map_error)?;
                Ok(result.rows_affected() > 0)
            })
        }
    };
}
pub(crate) use driver_method;

macro_rules! storage_impl {
    ($database:ty) => {
        impl<T: StorageRow> Storage<T> for $database {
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
                Driver {
                    connection: &mut connection,
                }
                .read_all_rows(desc::<T>())
                .await?
                .into_iter()
                .map(T::decode)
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
    };
}
pub(crate) use storage_impl;

#[cfg(test)]
pub(crate) mod filter_cases;
