//! Async ports are at the crate root; sync ports always use `sync` when enabled.
#![forbid(unsafe_code)]
use sc_lint_attributes::sc_lint as sc_record;
pub mod codes;
mod error;
mod query;
mod value;
pub use error::{StorageError, StorageErrorKind};
pub use query::{Dir, Filter, Op, Query};
pub use value::StorageValue;
#[sc_record(record("REQ-STO-0002"))]
pub trait StorageRow: Sized + Send + Sync + 'static {
    const TABLE: &'static str;
    const COLUMNS: &'static [&'static str];
    const KEY_COLUMNS: &'static [&'static str];
    const GENERATED_KEY: bool = false;
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError>;
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError>;
    /// Checks the engine-neutral table and key description.
    fn check() -> Result<(), StorageError> {
        let unique = |xs: &[&str]| xs.iter().enumerate().all(|(i, x)| !xs[..i].contains(x));
        if Self::TABLE.is_empty()
            || Self::KEY_COLUMNS.is_empty()
            || !unique(Self::COLUMNS)
            || !unique(Self::KEY_COLUMNS)
            || Self::KEY_COLUMNS.iter().any(|k| !Self::COLUMNS.contains(k))
            || (Self::GENERATED_KEY && Self::KEY_COLUMNS.len() != 1)
        {
            return Err(StorageError::invalid("invalid row description"));
        }
        Ok(())
    }
    /// Encodes and validates one complete row.
    fn values(&self) -> Result<Vec<StorageValue>, StorageError> {
        Self::check()?;
        let values = self.encode()?;
        if values.len() != Self::COLUMNS.len() {
            return Err(StorageError::invalid("encoded row width"));
        }
        values.iter().try_for_each(StorageValue::validate)?;
        if !Self::GENERATED_KEY {
            Self::key_values(&values)?;
        }
        Ok(values)
    }
    /// Extracts keys from an encoded row in the declared key order.
    fn key_values(values: &[StorageValue]) -> Result<Vec<StorageValue>, StorageError> {
        Self::KEY_COLUMNS
            .iter()
            .map(|key| {
                Self::COLUMNS
                    .iter()
                    .position(|col| col == key)
                    .and_then(|i| values.get(i))
                    .filter(|value| !matches!(value, StorageValue::Null))
                    .cloned()
                    .ok_or_else(|| StorageError::invalid("missing or NULL key value"))
            })
            .collect()
    }
}
#[cfg(feature = "async")]
#[path = "async/mod.rs"]
mod asynchronous;
#[cfg(feature = "async")]
pub use asynchronous::{Reader, SqlReader, SqlWriter, Transactional, Tx, Writer};
#[cfg(feature = "sync")]
pub mod sync;

#[cfg(any(test, feature = "conformance"))]
pub mod conformance;
