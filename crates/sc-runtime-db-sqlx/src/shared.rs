use sc_storage::{
    RowDescription, StorageError, StorageErrorKind, StorageRow, StorageValue, validate_row_type,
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
