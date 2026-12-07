use crate::StorageError;
use sc_lint_attributes::sc_lint;

/// One engine-neutral column value. Text and blobs retain their owned buffers.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
#[sc_lint(record("REQ-STO-0002"))]
pub enum StorageValue {
    /// SQL null.
    Null,
    /// Signed integer, without JSON numeric conversion.
    Integer(i64),
    /// Floating-point value; NaN is refused by validation.
    Real(f64),
    /// UTF-8 text, compared and ordered by its bytes.
    Text(String),
    /// Uninterpreted bytes.
    Blob(Vec<u8>),
}

impl StorageValue {
    /// Checks that a value has the same representation on every engine.
    ///
    /// # Errors
    /// Returns `STO.INVALID_VALUE` for NaN, which SQLite would store as null.
    pub fn validate(&self) -> Result<(), StorageError> {
        if matches!(self, Self::Real(value) if value.is_nan()) {
            return Err(StorageError::invalid(
                "STO.INVALID_VALUE",
                "NaN is not a storage value",
            ));
        }
        Ok(())
    }
}
