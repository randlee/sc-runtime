#![cfg(test)]
use super::*;
use sc_storage::{Filter, Query, Reader, Transactional, Writer};
use std::sync::atomic::AtomicBool;
#[derive(Clone, Default)]
struct FaultStore {
    inner: MemoryStorage,
    fail_transaction: Arc<AtomicBool>,
}
#[async_trait::async_trait]
impl Reader<Schedule> for FaultStore {
    async fn get(&self, key: &[StorageValue]) -> Result<Option<Schedule>, StorageError> {
        self.inner.get(key).await
    }
    async fn select(&self, query: &Query) -> Result<Vec<Schedule>, StorageError> {
        self.inner.select(query).await
    }
    async fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
        self.inner.count(filter).await
    }
}
#[async_trait::async_trait]
impl Writer<Schedule> for FaultStore {
    async fn insert(&self, row: &Schedule) -> Result<Vec<StorageValue>, StorageError> {
        self.inner.insert(row).await
    }
    async fn upsert(&self, row: &Schedule) -> Result<(), StorageError> {
        self.inner.upsert(row).await
    }
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError> {
        self.inner.delete(key).await
    }
    async fn delete_where(&self, filter: &Filter) -> Result<u64, StorageError> {
        self.inner.delete_where(filter).await
    }
}
#[async_trait::async_trait]
impl Transactional for FaultStore {
    type Tx = <MemoryStorage as Transactional>::Tx;
    async fn transaction<R: Send, F>(&self, producer: F) -> Result<R, StorageError>
    where
        F: for<'t> FnMut(
                &'t mut Self::Tx,
            )
                -> futures_util::future::BoxFuture<'t, Result<R, StorageError>>
            + Send,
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
        self.inner.transaction(producer).await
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
