use crate::SharedDb;
use sc_storage::compat::AdapterError as _;
use sc_storage::{compat::StorageError as E, compat::StorageErrorKind as K};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
fn locked_database(busy: fn(i32) -> bool) -> (tempfile::TempDir, SharedDb, rusqlite::Connection) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("locked.sqlite");
    let db = SharedDb::new(
        &path,
        crate::test_util::observability(),
        crate::SharedReadPoolConfig::default(),
    )
    .unwrap();
    db.writer_queue
        .with_connection(|c| c.busy_handler(Some(busy)).unwrap());
    let peer = rusqlite::Connection::open(&path).unwrap();
    peer.execute_batch("BEGIN IMMEDIATE").unwrap();
    (directory, db, peer)
}
fn refused(result: Result<(), E>, busy_calls: usize, producer_calls: usize) {
    let error = result.unwrap_err();
    assert_eq!(error.kind(), K::Timeout);
    assert!(!error.retryable());
    assert_eq!(busy_calls, 1, "native transaction begin was retried");
    assert_eq!(
        producer_calls, 0,
        "producer ran without an admitted native transaction"
    );
    let source = std::error::Error::source(&error)
        .unwrap()
        .downcast_ref::<rusqlite::Error>()
        .unwrap();
    assert_eq!(
        source.sqlite_error_code(),
        Some(rusqlite::ffi::ErrorCode::DatabaseBusy)
    );
}
#[cfg(feature = "async")]
#[tokio::test]
async fn async_external_writer_lock_is_timeout_without_retry() {
    let _guard = hexide_testing::HangGuard::new();
    static BUSY: AtomicUsize = AtomicUsize::new(0);
    fn busy(_: i32) -> bool {
        BUSY.fetch_add(1, SeqCst);
        false
    }
    let (_directory, db, peer) = locked_database(busy);
    let mut calls = 0;
    let result = sc_storage::Transactional::transaction(&db, |_| {
        calls += 1;
        Box::pin(async { Ok(()) })
    })
    .await;
    refused(result, BUSY.load(SeqCst), calls);
    peer.execute_batch("ROLLBACK").unwrap();
}
#[cfg(feature = "sync")]
#[test]
fn sync_external_writer_lock_is_timeout_without_retry() {
    let _guard = hexide_testing::HangGuard::new();
    static BUSY: AtomicUsize = AtomicUsize::new(0);
    fn busy(_: i32) -> bool {
        BUSY.fetch_add(1, SeqCst);
        false
    }
    let (_directory, db, peer) = locked_database(busy);
    let mut calls = 0;
    let result = sc_storage::sync::Transactional::transaction(&db, |_| {
        calls += 1;
        Ok(())
    });
    refused(result, BUSY.load(SeqCst), calls);
    peer.execute_batch("ROLLBACK").unwrap();
}
