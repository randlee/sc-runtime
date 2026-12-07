//! Shared conformance executes against real native SQLite, not the storage test model.
use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
use std::sync::Arc;
struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), sc_storage::StorageError> {
        Ok(())
    }
}
#[tokio::test]
async fn full_async_suite() {
    let _guard = hexide_testing::HangGuard::new();
    sc_storage::conformance::run_async_suite(|| {
        let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
        for sql in sc_storage::conformance::SQLITE_CREATE_STATEMENTS {
            db.apply_schema(sql).unwrap();
        }
        db
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn producer_conflict_retries_and_exhausts_the_same_five_attempt_cap() {
    use sc_storage::{StorageError, StorageErrorKind};
    for failures in [1, 5] {
        let db =
            SharedDb::open_in_memory_with_observability(std::sync::Arc::new(Observer)).unwrap();
        let mut attempts = 0;
        let result = sc_storage::Transactional::transaction(&db, |_| {
            attempts += 1;
            let attempt = attempts;
            Box::pin(async move {
                if attempt <= failures {
                    Err(StorageError::new(
                        StorageErrorKind::Conflict,
                        "PRODUCER.CONFLICT",
                        "producer refused this run",
                        true,
                        "Retry the producer.",
                    ))
                } else {
                    Ok(attempt)
                }
            })
        })
        .await;
        if failures == 1 {
            assert_eq!(result.unwrap(), 2);
            assert_eq!(attempts, 2);
        } else {
            assert_eq!(result.unwrap_err().kind(), StorageErrorKind::Conflict);
            assert_eq!(attempts, 5);
        }
    }
}
