use crate::{Filter, Query, StorageError, StorageRow, StorageValue};
use sc_lint_attributes::sc_lint as sc_record;
#[async_trait::async_trait]
#[sc_record(record("REQ-STO-0101"))]
pub trait Reader<T: StorageRow>: Send + Sync {
    async fn get(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    async fn select(&self, query: &Query) -> Result<Vec<T>, StorageError>;
    async fn count(&self, filter: &Filter) -> Result<u64, StorageError>;
}
#[async_trait::async_trait]
#[sc_record(record("REQ-STO-0102"))]
pub trait Writer<T: StorageRow>: Reader<T> {
    async fn insert(&self, row: &T) -> Result<Vec<StorageValue>, StorageError>;
    async fn upsert(&self, row: &T) -> Result<(), StorageError>;
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError>;
    async fn delete_where(&self, filter: &Filter) -> Result<u64, StorageError>;
}
#[async_trait::async_trait]
/// Exclusive handle for reads and writes within one open native transaction.
#[sc_record(record("REQ-STO-0104"))]
pub trait Tx: Send {
    async fn get<T: StorageRow>(&mut self, key: &[StorageValue])
    -> Result<Option<T>, StorageError>;
    async fn select<T: StorageRow>(&mut self, query: &Query) -> Result<Vec<T>, StorageError>;
    async fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError>;
    async fn insert<T: StorageRow>(&mut self, row: &T) -> Result<Vec<StorageValue>, StorageError>;
    async fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError>;
    async fn delete<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<bool, StorageError>;
    async fn delete_where<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError>;
}
/// Commits on `Ok`; rolls back on `Err`. Conflicts replay the producer within the adapter's
/// documented attempt bound, returning a retryable conflict at exhaustion. Keep all effects
/// inside `tx`: the producer may run more than once, so external side effects are unsafe.
#[async_trait::async_trait]
#[sc_record(record("REQ-STO-0104"))]
pub trait Transactional: Send + Sync {
    type Tx: Tx;
    async fn transaction<R: Send, F>(&self, f: F) -> Result<R, StorageError>
    where
        F: for<'t> FnMut(
                &'t mut Self::Tx,
            ) -> futures::future::BoxFuture<'t, Result<R, StorageError>>
            + Send;
}

/// Raw SQL reads on the adapter's open transaction, with positional bound parameters.
#[async_trait::async_trait]
#[sc_record(record("REQ-STO-0107"))]
pub trait SqlReader {
    async fn query(
        &mut self,
        sql: &str,
        params: &[StorageValue],
    ) -> Result<Vec<Vec<StorageValue>>, StorageError>;
}
/// Raw SQL writes sharing the transaction outcome of typed operations.
#[async_trait::async_trait]
#[sc_record(record("REQ-STO-0107"))]
pub trait SqlWriter: SqlReader {
    async fn execute(&mut self, sql: &str, params: &[StorageValue]) -> Result<u64, StorageError>;
}

#[cfg(any(test, feature = "conformance"))]
pub(crate) mod conformance;
