use crate::{Filter, Query, StorageRow, StorageValue};
use sc_lint_attributes::sc_lint as sc_record;
#[async_trait::async_trait]
#[sc_record(record("REQ-STO-0101"))]
pub trait Reader<T: StorageRow>: Send + Sync {
    async fn get(&self, key: &[StorageValue]) -> Result<Option<T>, sc_error::Error>;
    async fn select(&self, query: &Query) -> Result<Vec<T>, sc_error::Error>;
    async fn count(&self, filter: &Filter) -> Result<u64, sc_error::Error>;
}
#[async_trait::async_trait]
#[sc_record(record("REQ-STO-0102"))]
pub trait Writer<T: StorageRow>: Reader<T> {
    async fn insert(&self, row: &T) -> Result<Vec<StorageValue>, sc_error::Error>;
    async fn upsert(&self, row: &T) -> Result<(), sc_error::Error>;
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, sc_error::Error>;
    async fn delete_where(&self, filter: &Filter) -> Result<u64, sc_error::Error>;
}
#[async_trait::async_trait]
/// Exclusive handle for reads and writes within one open native transaction.
#[sc_record(record("REQ-STO-0104"))]
pub trait Tx: Send {
    async fn get<T: StorageRow>(
        &mut self,
        key: &[StorageValue],
    ) -> Result<Option<T>, sc_error::Error>;
    async fn select<T: StorageRow>(&mut self, query: &Query) -> Result<Vec<T>, sc_error::Error>;
    async fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, sc_error::Error>;
    async fn insert<T: StorageRow>(
        &mut self,
        row: &T,
    ) -> Result<Vec<StorageValue>, sc_error::Error>;
    async fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), sc_error::Error>;
    async fn delete<T: StorageRow>(
        &mut self,
        key: &[StorageValue],
    ) -> Result<bool, sc_error::Error>;
    async fn delete_where<T: StorageRow>(
        &mut self,
        filter: &Filter,
    ) -> Result<u64, sc_error::Error>;
}
/// Commits on `Ok`; rolls back on `Err`. Conflicts replay the producer for at most
/// [`crate::MAX_CONFLICT_ATTEMPTS`] attempts, returning a retryable conflict at exhaustion. Keep all effects
/// inside `tx`: the producer may run more than once, so external side effects are unsafe.
#[async_trait::async_trait]
#[sc_record(record("REQ-STO-0104"))]
pub trait Transactional: Send + Sync {
    type Tx: Tx;
    async fn transaction<R: Send, F>(&self, f: F) -> Result<R, sc_error::Error>
    where
        F: for<'t> FnMut(
                &'t mut Self::Tx,
            ) -> futures::future::BoxFuture<'t, Result<R, sc_error::Error>>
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
    ) -> Result<Vec<Vec<StorageValue>>, sc_error::Error>;
}
/// Raw SQL writes sharing the transaction outcome of typed operations.
#[async_trait::async_trait]
#[sc_record(record("REQ-STO-0107"))]
pub trait SqlWriter: SqlReader {
    async fn execute(&mut self, sql: &str, params: &[StorageValue])
    -> Result<u64, sc_error::Error>;
}

#[cfg(any(test, feature = "conformance"))]
pub(crate) mod conformance;
