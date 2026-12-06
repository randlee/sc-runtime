use crate::{Filter, Query, StorageError, StorageRow, StorageValue};
pub trait Reader<T: StorageRow>: Send + Sync {
    fn get(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    fn select(&self, query: &Query) -> Result<Vec<T>, StorageError>;
    fn count(&self, filter: &Filter) -> Result<u64, StorageError>;
}
pub trait Writer<T: StorageRow>: Reader<T> {
    fn insert(&self, row: &T) -> Result<Vec<StorageValue>, StorageError>;
    fn upsert(&self, row: &T) -> Result<(), StorageError>;
    fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError>;
    fn delete_where(&self, filter: &Filter) -> Result<u64, StorageError>;
}
pub trait Tx: Send {
    fn get<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    fn select<T: StorageRow>(&mut self, query: &Query) -> Result<Vec<T>, StorageError>;
    fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError>;
    fn insert<T: StorageRow>(&mut self, row: &T) -> Result<Vec<StorageValue>, StorageError>;
    fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError>;
    fn delete<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<bool, StorageError>;
    fn delete_where<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError>;
}
pub trait Transactional: Send + Sync {
    type Tx: Tx;
    fn transaction<R: Send, F>(&self, f: F) -> Result<R, StorageError>
    where
        F: FnMut(&mut Self::Tx) -> Result<R, StorageError> + Send;
}
