use std::future::Future;
use std::num::NonZeroU32;

use crate::{Filter, Order, StorageError, StorageRow, StorageValue};

mod transaction;
pub use transaction::{AtomicStorage, Transaction, TransactionDriver, TransactionFuture};

#[cfg(feature = "conformance")]
pub(crate) mod conformance;

/// Generic asynchronous storage port. Adapters validate metadata and inputs,
/// bind values, replace only the full key, and return success after commit.
/// Query operations live on StorageQuery; no method accepts SQL text.
pub trait Storage<T: StorageRow>: Send + Sync {
    /// Reads a full key, or returns None. Invalid keys/engine failures are errors.
    fn read(
        &self,
        key: &[StorageValue],
    ) -> impl Future<Output = Result<Option<T>, StorageError>> + Send;
    /// Reads all rows. Engine/decoding failures are errors.
    fn read_all(&self) -> impl Future<Output = Result<Vec<T>, StorageError>> + Send;
    /// Stores or replaces the full key. Invalid values/engine failures are errors.
    fn write(&self, row: &T) -> impl Future<Output = Result<(), StorageError>> + Send;
}

/// Optional bounded query extension over the base row operations.
pub trait StorageQuery<T: StorageRow>: Storage<T> {
    /// Reads an ordered bounded filter, with ascending full-key ties.
    /// Invalid query inputs/engine failures are errors.
    fn read_where(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> impl Future<Output = Result<Vec<T>, StorageError>> + Send;
    /// Counts rows meeting the filter. Invalid filters/engine failures are errors.
    fn count(&self, filter: &Filter) -> impl Future<Output = Result<u64, StorageError>> + Send;
    /// Deletes a full key, returning whether it existed. Invalid keys/engine failures are errors.
    fn delete(
        &self,
        key: &[StorageValue],
    ) -> impl Future<Output = Result<bool, StorageError>> + Send;
}
