use crate::{RowDescription, StorageError, StorageValue};

/// A consumer's table, ordered columns, composite identity and owned codec.
pub trait StorageRow: Sized + Send + Sync + 'static {
    /// Table identifier; an adapter quotes it rather than accepting SQL text.
    const TABLE: &'static str;
    /// Columns in the order used by encode and decode.
    const COLUMNS: &'static [&'static str];
    /// Nonempty key columns, in key-argument order.
    const KEY_COLUMNS: &'static [&'static str];

    /// Encodes values in COLUMNS order.
    ///
    /// # Errors
    /// Returns a storage error when the consumer cannot encode its row.
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError>;
    /// Decodes owned values in COLUMNS order, moving text/blob buffers.
    ///
    /// # Errors
    /// Returns a storage error when the values cannot form this row.
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError>;
}

/// Builds the engine-neutral description of a row type.
pub fn row_description<T: StorageRow>() -> RowDescription {
    RowDescription {
        table: T::TABLE,
        columns: T::COLUMNS,
        key_columns: T::KEY_COLUMNS,
    }
}

/// Encodes and validates a row's values in COLUMNS order.
///
/// # Errors
/// Returns a storage error when the row description or encoded values are invalid.
pub fn encode_row<T: StorageRow>(row: &T) -> Result<Vec<StorageValue>, StorageError> {
    validate_row_type::<T>()?;
    let values = row.encode()?;
    if values.len() != T::COLUMNS.len() {
        return Err(StorageError::invalid(
            "STO.INVALID_VALUE",
            "encoded value count differs from column count",
        ));
    }
    values.iter().try_for_each(StorageValue::validate)?;
    Ok(values)
}

/// Validates the row's column and key description.
///
/// # Errors
/// Returns `STO.INVALID_ROW_TYPE` for an empty key, duplicates or missing key columns.
pub fn validate_row_type<T: StorageRow>() -> Result<(), StorageError> {
    let unique = |names: &[&str]| {
        names
            .iter()
            .enumerate()
            .all(|(i, name)| !names[..i].contains(name))
    };
    if T::KEY_COLUMNS.is_empty()
        || !unique(T::COLUMNS)
        || !unique(T::KEY_COLUMNS)
        || T::KEY_COLUMNS.iter().any(|key| !T::COLUMNS.contains(key))
    {
        return Err(StorageError::invalid(
            "STO.INVALID_ROW_TYPE",
            "invalid row column or key description",
        ));
    }
    Ok(())
}

/// Validates key arity and column values before an adapter uses them.
///
/// # Errors
/// Returns `STO.INVALID_ROW_TYPE`, `STO.KEY_MISMATCH` or `STO.INVALID_VALUE`.
pub fn validate_key<T: StorageRow>(key: &[StorageValue]) -> Result<(), StorageError> {
    validate_row_type::<T>()?;
    if key.len() != T::KEY_COLUMNS.len() {
        return Err(StorageError::invalid(
            "STO.KEY_MISMATCH",
            "key value count differs from key column count",
        ));
    }
    key.iter().try_for_each(StorageValue::validate)
}

/// Extracts owned key values in KEY_COLUMNS order, independently of COLUMNS order.
///
/// # Errors
/// Returns a description/encoding error or `STO.INVALID_VALUE` for invalid values.
pub fn key_values<T: StorageRow>(row: &T) -> Result<Vec<StorageValue>, StorageError> {
    let values = encode_row(row)?;
    T::KEY_COLUMNS
        .iter()
        .map(|key| {
            T::COLUMNS
                .iter()
                .position(|column| column == key)
                .and_then(|index| values.get(index))
                .cloned()
                .ok_or_else(|| StorageError::invalid("STO.INVALID_ROW_TYPE", "missing key column"))
        })
        .collect()
}
