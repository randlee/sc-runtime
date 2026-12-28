//! Async ports are at the crate root; sync ports always use `sync` when enabled.
#![forbid(unsafe_code)]
#![cfg_attr(feature = "async", doc = include_str!("../README.md"))]
use sc_lint_attributes::sc_lint as sc_record;
pub mod codes;
#[doc(hidden)]
pub mod compat;
mod query;
mod value;
pub use codes::StorageError;

/// Maximum completed attempts for a transaction that retries write conflicts.
pub const MAX_CONFLICT_ATTEMPTS: usize = 5;

/// Count this completed attempt. Only a write conflict can rerun a transaction,
/// while fewer than [`MAX_CONFLICT_ATTEMPTS`] attempts have completed.
#[sc_record(record("REQ-STO-0112"))]
pub fn retry_conflict(error: &sc_error::Error, attempts: &mut usize) -> bool {
    *attempts = attempts.saturating_add(1);
    error.code() == codes::WRITE_CONFLICT && *attempts < MAX_CONFLICT_ATTEMPTS
}
pub use query::{Dir, Filter, Op, Query};
pub use value::StorageValue;
#[sc_record(record("REQ-STO-0002"))]
pub trait StorageRow: Sized + Send + Sync + 'static {
    const TABLE: &'static str;
    const COLUMNS: &'static [&'static str];
    const KEY_COLUMNS: &'static [&'static str];
    const GENERATED_KEY: bool = false;
    fn encode(&self) -> Result<Vec<StorageValue>, sc_error::Error>;
    fn decode(values: Vec<StorageValue>) -> Result<Self, sc_error::Error>;
    /// Checks the engine-neutral table and key description.
    fn check() -> Result<(), sc_error::Error> {
        let unique = |xs: &[&str]| xs.iter().enumerate().all(|(i, x)| !xs[..i].contains(x));
        if Self::TABLE.is_empty()
            || Self::KEY_COLUMNS.is_empty()
            || !unique(Self::COLUMNS)
            || !unique(Self::KEY_COLUMNS)
            || Self::KEY_COLUMNS.iter().any(|k| !Self::COLUMNS.contains(k))
            || (Self::GENERATED_KEY && Self::KEY_COLUMNS.len() != 1)
        {
            return Err(codes::invalid("invalid row description"));
        }
        Ok(())
    }
    /// Encodes and validates one complete row.
    fn values(&self) -> Result<Vec<StorageValue>, sc_error::Error> {
        Self::check()?;
        let values = self.encode()?;
        if values.len() != Self::COLUMNS.len() {
            return Err(codes::invalid("encoded row width"));
        }
        values.iter().try_for_each(StorageValue::validate)?;
        if !Self::GENERATED_KEY {
            Self::key_values(&values)?;
        }
        Ok(values)
    }
    /// Extracts keys from an encoded row in the declared key order.
    fn key_values(values: &[StorageValue]) -> Result<Vec<StorageValue>, sc_error::Error> {
        Self::KEY_COLUMNS
            .iter()
            .map(|key| {
                Self::COLUMNS
                    .iter()
                    .position(|col| col == key)
                    .and_then(|i| values.get(i))
                    .filter(|value| !matches!(value, StorageValue::Null))
                    .cloned()
                    .ok_or_else(|| codes::invalid("missing or NULL key value"))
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
