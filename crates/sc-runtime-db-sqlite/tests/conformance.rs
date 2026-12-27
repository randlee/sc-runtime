//! Shared conformance executes against real native SQLite.
include!("support/conformance_schema.rs");
use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
use sc_storage::compat::AdapterError as _;
use std::sync::Arc;
struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), sc_storage::compat::StorageError> {
        Ok(())
    }
}
#[tokio::test]
async fn full_async_suite() {
    let _guard = hexide_testing::HangGuard::new();
    sc_storage::conformance::run_async_suite(|| {
        let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
        for sql in CREATE_STATEMENTS {
            db.apply_schema(sql).unwrap();
        }
        db
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn producer_conflict_retries_and_exhausts_the_same_five_attempt_cap() {
    use sc_storage::compat::StorageErrorKind;
    for failures in [1, 5] {
        let db =
            SharedDb::open_in_memory_with_observability(std::sync::Arc::new(Observer)).unwrap();
        let mut attempts = 0;
        let result = sc_storage::Transactional::transaction(&db, |_| {
            attempts += 1;
            let attempt = attempts;
            Box::pin(async move {
                if attempt <= failures {
                    Err(sc_storage::compat::new(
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

struct ReadOnly(SharedDb);
#[async_trait::async_trait]
impl sc_storage::Reader<sc_storage::conformance::Item> for ReadOnly {
    async fn get(
        &self,
        key: &[sc_storage::StorageValue],
    ) -> Result<Option<sc_storage::conformance::Item>, sc_storage::compat::StorageError> {
        sc_storage::Reader::get(&self.0, key).await
    }
    async fn select(
        &self,
        query: &sc_storage::Query,
    ) -> Result<Vec<sc_storage::conformance::Item>, sc_storage::compat::StorageError> {
        sc_storage::Reader::select(&self.0, query).await
    }
    async fn count(
        &self,
        filter: &sc_storage::Filter,
    ) -> Result<u64, sc_storage::compat::StorageError> {
        sc_storage::Reader::<sc_storage::conformance::Item>::count(&self.0, filter).await
    }
}
#[tokio::test]
async fn reader_only_adapter_passes_shared_suite() {
    let _guard = hexide_testing::HangGuard::new();
    let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
    for sql in CREATE_STATEMENTS {
        db.apply_schema(sql).unwrap();
    }
    for row in sc_storage::conformance::reader_rows() {
        sc_storage::Writer::insert(&db, &row).await.unwrap();
    }
    sc_storage::conformance::run_async_reader_suite(&ReadOnly(db))
        .await
        .unwrap();
}
