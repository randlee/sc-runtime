#![cfg(test)]
#![cfg(feature = "async")]
use super::*;
use crate::reader_pool::WorkerMessage;
use sc_storage::{Storage, StorageErrorKind};

fn database() -> (tempfile::TempDir, crate::SharedDb) {
    let (directory, path) = crate::test_rows::file();
    let mut config = crate::SharedReadPoolConfig::default();
    config.pool.pool_size = NonZeroUsize::MIN;
    config.pool.max_quarantined = NonZeroUsize::MIN;
    config.pool.request_deadline = FAILURE_GUARD;
    let db = crate::SharedDb::new(path, crate::test_rows::observability(), config).unwrap();
    (directory, db)
}
fn assert_closed(error: &sc_storage::StorageError) {
    assert_eq!(error.code(), "DBSQ.CHANNEL_CLOSED");
    assert_eq!(error.kind(), StorageErrorKind::Closed);
    assert!(!error.retryable());
    assert!(std::error::Error::source(error).is_some());
}
#[tokio::test]
async fn stopped_reader_workers_return_public_channel_closed() {
    let (_directory, db) = database();
    let senders: Vec<_> = db
        .read_pool
        .inner
        .workers
        .lock()
        .unwrap()
        .active
        .iter()
        .map(|worker| worker.sender.clone())
        .collect();
    for sender in &senders {
        sender.send(WorkerMessage::Shutdown).await.unwrap();
    }
    for sender in &senders {
        tokio::time::timeout(FAILURE_GUARD, sender.closed())
            .await
            .expect("hang guard: native worker drops receiver");
    }
    let error = Storage::<crate::test_rows::Scalar>::read_all(&db)
        .await
        .unwrap_err();
    assert_closed(&error);
}
#[tokio::test]
async fn closed_reader_reply_returns_public_channel_closed() {
    let (_directory, db) = database();
    let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
    // Control the channel boundary explicitly; this is not a simulated native
    // crash. The original idle worker exits when its sender is replaced.
    db.read_pool.inner.workers.lock().unwrap().active[0].sender = sender;
    let mut read = Box::pin(Storage::<crate::test_rows::Scalar>::read_all(&db));
    assert_pending(read.as_mut());
    let WorkerMessage::Request(request) = receiver.try_recv().unwrap() else {
        panic!("expected the admitted read request");
    };
    drop(request); // Drop the actual reply sender before it can answer.
    assert_closed(&read.await.unwrap_err());
    drop(receiver);
}
#[tokio::test]
async fn poisoned_reader_registry_recovers_for_public_reads_and_shutdown() {
    let (_directory, db) = database();
    let inner = Arc::clone(&db.read_pool.inner);
    assert!(
        std::thread::spawn(move || {
            let _guard = inner.workers.lock().unwrap();
            panic!("controlled registry poison");
        })
        .join()
        .is_err()
    );
    assert!(db.read_pool.inner.workers.is_poisoned());
    assert!(
        Storage::<crate::test_rows::Scalar>::read_all(&db)
            .await
            .unwrap()
            .is_empty()
    );
    drop(db); // Shutdown also uses the recovered guard.
}
#[tokio::test]
async fn unknown_reader_status_is_quarantined_with_typed_saturation() {
    let (_directory, db) = database();
    db.read_pool.inner.workers.lock().unwrap().active[0]
        .state
        .status
        .store(usize::MAX, Ordering::Release);
    let error = Storage::<crate::test_rows::Scalar>::read_all(&db)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "DBSQ.QUEUE_FULL");
    assert_eq!(error.kind(), StorageErrorKind::Timeout);
    assert!(error.retryable());
}
