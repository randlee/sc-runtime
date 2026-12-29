use crate::{Filter, Query, StorageRow, StorageValue};
use sc_lint_attributes::sc_lint as sc_record;
#[sc_record(record("REQ-STO-0101"))]
pub trait Reader<T: StorageRow>: Send + Sync {
    fn get(&self, key: &[StorageValue]) -> Result<Option<T>, sc_error::Error>;
    fn select(&self, query: &Query) -> Result<Vec<T>, sc_error::Error>;
    fn count(&self, filter: &Filter) -> Result<u64, sc_error::Error>;
}
#[sc_record(record("REQ-STO-0102"))]
pub trait Writer<T: StorageRow>: Reader<T> {
    fn insert(&self, row: &T) -> Result<Vec<StorageValue>, sc_error::Error>;
    fn upsert(&self, row: &T) -> Result<(), sc_error::Error>;
    fn delete(&self, key: &[StorageValue]) -> Result<bool, sc_error::Error>;
    fn delete_where(&self, filter: &Filter) -> Result<u64, sc_error::Error>;
}
/// Exclusive handle for reads and writes within one open native transaction.
#[sc_record(record("REQ-STO-0104"))]
pub trait Tx: Send {
    fn get<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<Option<T>, sc_error::Error>;
    fn select<T: StorageRow>(&mut self, query: &Query) -> Result<Vec<T>, sc_error::Error>;
    fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, sc_error::Error>;
    fn insert<T: StorageRow>(&mut self, row: &T) -> Result<Vec<StorageValue>, sc_error::Error>;
    fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), sc_error::Error>;
    fn delete<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<bool, sc_error::Error>;
    fn delete_where<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, sc_error::Error>;
}
/// Commits on `Ok`; rolls back on `Err`. Conflicts replay the producer for at most
/// [`crate::MAX_CONFLICT_ATTEMPTS`] attempts, returning a retryable conflict at exhaustion. Keep all effects
/// inside `tx`: the producer may run more than once, so external side effects are unsafe.
#[sc_record(record("REQ-STO-0104"))]
pub trait Transactional: Send + Sync {
    type Tx: Tx;
    fn transaction<R: Send, F>(&self, f: F) -> Result<R, sc_error::Error>
    where
        F: FnMut(&mut Self::Tx) -> Result<R, sc_error::Error> + Send;
}

/// Raw SQL reads on the adapter's open transaction, with positional bound parameters.
#[sc_record(record("REQ-STO-0107"))]
pub trait SqlReader {
    fn query(
        &mut self,
        sql: &str,
        params: &[StorageValue],
    ) -> Result<Vec<Vec<StorageValue>>, sc_error::Error>;
}
/// Raw SQL writes sharing the transaction outcome of typed operations.
#[sc_record(record("REQ-STO-0107"))]
pub trait SqlWriter: SqlReader {
    fn execute(&mut self, sql: &str, params: &[StorageValue]) -> Result<u64, sc_error::Error>;
}

#[cfg(any(test, feature = "conformance"))]
pub(crate) mod conformance;
