//! Synchronous storage contract, independent of the async feature.

mod schema;
pub use schema::{SchemaDriver, register_schema, schema_version};

use crate::{Filter, Order, StorageError, StorageRow, StorageValue};
use std::num::NonZeroU32;

#[cfg(feature = "conformance")]
pub mod conformance;

/// Blocking port for callers without an async runtime. Implementations use
/// native blocking operations, never a future-driving wrapper.
pub trait BlockingStorage<T: StorageRow>: Send + Sync {
    /// Reads a full key, or None. Invalid keys/engine failures are errors.
    fn read(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    /// Reads all rows. Engine/decoding failures are errors.
    fn read_all(&self) -> Result<Vec<T>, StorageError>;
    /// Stores or replaces the full key. Invalid values/engine failures are errors.
    fn write(&self, row: &T) -> Result<(), StorageError>;
    /// Reads an ordered bounded filter, with ascending full-key ties.
    /// Invalid query inputs/engine failures are errors.
    fn read_where(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError>;
    /// Counts rows meeting the filter. Invalid filters/engine failures are errors.
    fn count(&self, filter: &Filter) -> Result<u64, StorageError>;
    /// Deletes a full key, returning whether it existed. Invalid keys/engine failures are errors.
    fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError>;
}
