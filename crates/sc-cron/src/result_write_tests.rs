#![cfg(test)]
use super::*;
use sc_storage::{
    AtomicStorage, Storage, StorageQuery, Transaction, TransactionFuture, TransactionSpec,
};
use std::{num::NonZeroU32, sync::atomic::AtomicBool};

#[derive(Clone, Default)]
struct FaultStore {
    inner: MemoryStorage,
    fail_transaction: Arc<AtomicBool>,
}
impl Storage<Schedule> for FaultStore {
    async fn read(&self, key: &[StorageValue]) -> Result<Option<Schedule>, StorageError> {
        self.inner.read(key).await
    }
    async fn read_all(&self) -> Result<Vec<Schedule>, StorageError> {
        self.inner.read_all().await
    }
    async fn write(&self, row: &Schedule) -> Result<(), StorageError> {
        self.inner.write(row).await
    }
}
impl StorageQuery<Schedule> for FaultStore {
    async fn read_where(
        &self,
        filter: &sc_storage::Filter,
        order: &sc_storage::Order,
        limit: NonZeroU32,
    ) -> Result<Vec<Schedule>, StorageError> {
        self.inner.read_where(filter, order, limit).await
    }
    async fn count(&self, filter: &sc_storage::Filter) -> Result<u64, StorageError> {
        <MemoryStorage as StorageQuery<Schedule>>::count(&self.inner, filter).await
    }
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError> {
        <MemoryStorage as StorageQuery<Schedule>>::delete(&self.inner, key).await
    }
}
impl AtomicStorage for FaultStore {
    async fn transaction<R, F>(
        &self,
        spec: &TransactionSpec,
        producer: F,
    ) -> Result<R, StorageError>
    where
        R: Send,
        F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
    {
        if self.fail_transaction.swap(false, Ordering::SeqCst) {
            return Err(StorageError::new(
                StorageErrorKind::Other,
                "TEST.RESULT_WRITE",
                "controlled result transaction failure",
                false,
                "test-only controlled failure",
            ));
        }
        self.inner.transaction(spec, producer).await
    }
}

#[tokio::test]
async fn result_write_failure_still_delivers_original_success_and_failure() {
    guard(async {
        let mut r = rig(); let store = FaultStore::default();
        let cron = Cron::new(store.clone(), r.registry.clone(), r.app.clone()).with_clock(r.clock.clone());
        for spec in ["ok", "fail"] {
            let id = cron.add(new(spec, spec)).await.unwrap();
            store.fail_transaction.store(true, Ordering::SeqCst);
            assert!(matches!(cron.trigger(&id).await, Err(CronError::Storage(e)) if e.code() == "TEST.RESULT_WRITE"));
            r.started.recv().await.unwrap(); let (seen, result) = r.results.recv().await.unwrap();
            assert_eq!(seen, id.0);
            if spec == "ok" { assert_eq!(result.unwrap(), vec![serde_json::json!({"ok": true})]); }
            else { assert!(matches!(result, Err(InvokeError { kind: ErrorKind::Exited { code: Some(3) }, .. }))); }
            let row = cron.list().await.unwrap().into_iter().find(|r| r.id == id).unwrap();
            assert!(row.last_run_at.is_none()); assert!(row.last_error.is_none());
        }
    }).await;
}
