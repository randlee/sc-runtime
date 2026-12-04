use sc_storage::{
    Condition, Filter, FilterOperator, RowDescription, StorageError, StorageErrorKind, StorageRow,
    StorageValue, validate_row_type,
};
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

pub(crate) fn constraint(message: &str) -> StorageError {
    StorageError::new(
        StorageErrorKind::Constraint,
        "DBSX.CONSTRAINT",
        message,
        false,
        "Choose a different key.",
    )
}

pub(crate) fn row_key(
    row: RowDescription,
    values: &[StorageValue],
) -> impl Iterator<Item = &StorageValue> + Clone {
    row.key_columns.iter().filter_map(move |key| {
        row.columns
            .iter()
            .position(|column| column == key)
            .and_then(|index| values.get(index))
    })
}

pub(crate) struct Encoded<T> {
    pub(crate) values: Vec<StorageValue>,
    pub(crate) marker: std::marker::PhantomData<T>,
}
impl<T: StorageRow> StorageRow for Encoded<T> {
    const TABLE: &'static str = T::TABLE;
    const COLUMNS: &'static [&'static str] = T::COLUMNS;
    const KEY_COLUMNS: &'static [&'static str] = T::KEY_COLUMNS;
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(self.values.clone())
    }
    fn decode(_: Vec<StorageValue>) -> Result<Self, StorageError> {
        Err(invalid("encoded write row cannot be decoded"))
    }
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

macro_rules! nullable_write {
    ($database:ty, $quote:path, $keys:path, $save_replace:literal) => {
        async fn write_or_insert(
            &mut self,
            row: RowDescription,
            values: &[StorageValue],
            replace: bool,
        ) -> Result<(), StorageError> {
            let key = crate::shared::row_key(row, values);
            let has_null = key.clone().any(|value| matches!(value, StorageValue::Null));
            if !has_null && !($save_replace && replace) {
                return self.insert_values(row, values, replace).await;
            }
            sqlx::raw_sql("SAVEPOINT sc_storage_null_key")
                .execute(&mut *self.connection)
                .await
                .map_err(map_error)?;
            let result = async {
                if !has_null {
                    return self.insert_values(row, values, replace).await;
                }
                let key: Vec<_> = key.cloned().collect();
                if replace {
                    self.delete(row, &key).await?;
                } else {
                    if self.read(row, &key).await?.is_some() {
                        return Err(crate::shared::constraint("key already exists"));
                    }
                }
                self.insert_values(row, values, false).await
            }
            .await;
            if let Err(error) = &result {
                if !self.transaction_aborted(error) {
                    sqlx::raw_sql("ROLLBACK TO SAVEPOINT sc_storage_null_key")
                        .execute(&mut *self.connection)
                        .await
                        .map_err(map_error)?;
                }
            } else {
                sqlx::raw_sql("RELEASE SAVEPOINT sc_storage_null_key")
                    .execute(&mut *self.connection)
                    .await
                    .map_err(map_error)?;
            }
            result
        }
    };
}
pub(crate) use nullable_write;

macro_rules! driver_method {
    (write_insert) => {
        fn write<'a>(
            &'a mut self,
            row: RowDescription,
            values: Vec<StorageValue>,
        ) -> TransactionFuture<'a, ()> {
            Box::pin(async move { self.write_or_insert(row, &values, true).await })
        }
        fn insert<'a>(
            &'a mut self,
            row: RowDescription,
            values: Vec<StorageValue>,
        ) -> TransactionFuture<'a, ()> {
            Box::pin(async move { self.write_or_insert(row, &values, false).await })
        }
    };
    (count, $database:ty, $quote:path, $filter:path, $invalid:path) => {
        fn count<'a>(
            &'a mut self,
            row: RowDescription,
            f: &'a Filter,
        ) -> TransactionFuture<'a, u64> {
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
        fn delete<'a>(
            &'a mut self,
            row: RowDescription,
            key: &'a [StorageValue],
        ) -> TransactionFuture<'a, bool> {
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

macro_rules! standalone_write {
    (mysql, $this:ident, $values:ident, $row_type:ty) => {{
        let mut connection = $this.pool.acquire().await.map_err(map_error)?;
        let mut transaction = sqlx::Connection::begin(&mut *connection)
            .await
            .map_err(map_error)?;
        Driver {
            connection: &mut transaction,
        }
        .insert_values(desc::<$row_type>(), &$values, true)
        .await?;
        transaction.commit().await.map_err(map_error)
    }};
    (postgres, $this:ident, $values:ident, $row_type:ty) => {{
        let mut connection = $this.pool.acquire().await.map_err(map_error)?;
        Driver {
            connection: &mut connection,
        }
        .write(desc::<$row_type>(), $values)
        .await
    }};
}

pub(crate) use standalone_write;

macro_rules! storage_impl {
    ($database:ty, $engine:ident) => {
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
                if crate::shared::row_key(desc::<T>(), &values)
                    .any(|value| matches!(value, StorageValue::Null))
                {
                    return self
                        .transaction(
                            &sc_storage::TransactionSpec::new(
                                "null_key_write",
                                sc_storage::TransactionMode::ReadWrite,
                            ),
                            |tx| {
                                let values = values.clone();
                                Box::pin(async move {
                                    tx.write(&crate::shared::Encoded::<T> {
                                        values,
                                        marker: std::marker::PhantomData,
                                    })
                                    .await
                                })
                            },
                        )
                        .await;
                }
                crate::shared::standalone_write!($engine, self, values, T)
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
