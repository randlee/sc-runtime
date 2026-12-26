use crate::{Filter, Query, StorageError, StorageRow, StorageValue};
use sc_lint_attributes::sc_lint as sc_record;
#[sc_record(record("REQ-STO-0101"))]
pub trait Reader<T: StorageRow>: Send + Sync {
    fn get(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    fn select(&self, query: &Query) -> Result<Vec<T>, StorageError>;
    fn count(&self, filter: &Filter) -> Result<u64, StorageError>;
}
#[sc_record(record("REQ-STO-0102"))]
pub trait Writer<T: StorageRow>: Reader<T> {
    fn insert(&self, row: &T) -> Result<Vec<StorageValue>, StorageError>;
    fn upsert(&self, row: &T) -> Result<(), StorageError>;
    fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError>;
    fn delete_where(&self, filter: &Filter) -> Result<u64, StorageError>;
}
/// Exclusive handle for reads and writes within one open native transaction.
#[sc_record(record("REQ-STO-0104"))]
pub trait Tx: Send {
    fn get<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    fn select<T: StorageRow>(&mut self, query: &Query) -> Result<Vec<T>, StorageError>;
    fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError>;
    fn insert<T: StorageRow>(&mut self, row: &T) -> Result<Vec<StorageValue>, StorageError>;
    fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError>;
    fn delete<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<bool, StorageError>;
    fn delete_where<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError>;
}
/// Commits on `Ok`; rolls back on `Err`. Conflicts replay the producer within the adapter's
/// documented attempt bound, returning a retryable conflict at exhaustion. Keep all effects
/// inside `tx`: the producer may run more than once, so external side effects are unsafe.
#[sc_record(record("REQ-STO-0104"))]
pub trait Transactional: Send + Sync {
    type Tx: Tx;
    fn transaction<R: Send, F>(&self, f: F) -> Result<R, StorageError>
    where
        F: FnMut(&mut Self::Tx) -> Result<R, StorageError> + Send;
}

/// Raw SQL reads on the adapter's open transaction, with positional bound parameters.
#[sc_record(record("REQ-STO-0107"))]
pub trait SqlReader {
    fn query(
        &mut self,
        sql: &str,
        params: &[StorageValue],
    ) -> Result<Vec<Vec<StorageValue>>, StorageError>;
}
/// Raw SQL writes sharing the transaction outcome of typed operations.
#[sc_record(record("REQ-STO-0107"))]
pub trait SqlWriter: SqlReader {
    fn execute(&mut self, sql: &str, params: &[StorageValue]) -> Result<u64, StorageError>;
}

#[cfg(any(test, feature = "conformance"))]
pub(crate) mod conformance;
