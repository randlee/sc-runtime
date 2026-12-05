use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
use sc_storage::StorageError;
use std::sync::Arc;
struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}
#[test]
fn blocking_suite_without_runtime() {
    let _guard = hexide_testing::HangGuard::new();
    std::thread::spawn(|| sc_storage::blocking::conformance::run_blocking_suite(|| {
        let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
        db.apply_schema(r#"CREATE TABLE conformance_items(id INTEGER PRIMARY KEY CHECK(id>=0), label TEXT NOT NULL, score INTEGER, ratio REAL NOT NULL); CREATE TABLE conformance_pairs(tenant TEXT NOT NULL, sequence INTEGER NOT NULL, payload BLOB NOT NULL, PRIMARY KEY(tenant,sequence))"#).unwrap();
        db
    })
    .unwrap()).join().unwrap();
}

#[test]
fn confirmed_producer_rollback_retains_the_failure_and_the_writer() {
    use sc_storage::blocking::{BlockingAtomicStorage, BlockingStorage};
    use sc_storage::conformance::Item;
    use sc_storage::{StorageErrorKind, TransactionMode, TransactionSpec};

    let _guard = hexide_testing::HangGuard::new();
    let item = |id, label: &str, score| Item {
        id,
        label: label.into(),
        score,
        ratio: 0.5,
    };
    let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
    db.apply_schema("CREATE TABLE conformance_items(id INTEGER PRIMARY KEY, label TEXT NOT NULL, score INTEGER, ratio REAL NOT NULL)").unwrap();
    let error = db
        .transaction(
            TransactionSpec::new("veto", TransactionMode::ReadWrite),
            |tx| {
                tx.write(&item(1, "discarded", None))?;
                Err::<(), _>(StorageError::new(
                    StorageErrorKind::Other,
                    "TEST.VETO",
                    "refused",
                    false,
                    "inspect",
                ))
            },
        )
        .unwrap_err();
    assert_eq!(error.kind(), StorageErrorKind::RolledBack);
    let cause = std::error::Error::source(&error)
        .unwrap()
        .downcast_ref::<StorageError>()
        .unwrap();
    assert_eq!(cause.code(), "TEST.VETO");
    assert!(
        <SharedDb as BlockingStorage<Item>>::read_all(&db)
            .unwrap()
            .is_empty()
    );
    db.write(&item(2, "next", None)).unwrap();
    assert_eq!(
        <SharedDb as BlockingStorage<Item>>::read_all(&db).unwrap(),
        [item(2, "next", None)]
    );
}

#[test]
fn producer_conflict_retries_and_exhausts_the_same_five_attempt_cap() {
    let _guard = hexide_testing::HangGuard::new();
    use sc_storage::{StorageErrorKind, TransactionMode, TransactionSpec};
    for failures in [1, 5] {
        let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
        let mut attempts = 0;
        let result = sc_storage::blocking::BlockingAtomicStorage::transaction(
            &db,
            TransactionSpec::new("producer conflict", TransactionMode::ReadWrite),
            |_| {
                attempts += 1;
                if attempts <= failures {
                    Err(StorageError::new(
                        StorageErrorKind::Conflict,
                        "PRODUCER.CONFLICT",
                        "producer refused this run",
                        true,
                        "Retry the producer.",
                    ))
                } else {
                    Ok(attempts)
                }
            },
        );
        if failures == 1 {
            assert_eq!(result.unwrap(), 2);
            assert_eq!(attempts, 2);
        } else {
            assert_eq!(result.unwrap_err().kind(), StorageErrorKind::Conflict);
            assert_eq!(attempts, 5);
        }
    }
}

#[test]
fn schema_with_if_not_exists_applies_twice() {
    let _guard = hexide_testing::HangGuard::new();
    let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
    let sql = "CREATE TABLE IF NOT EXISTS idempotent(id INTEGER PRIMARY KEY)";
    db.apply_schema(sql).unwrap();
    db.apply_schema(sql).unwrap();
}

#[test]
fn failed_statement_is_rolled_back_alone_and_producer_commits_the_rest() {
    let _guard = hexide_testing::HangGuard::new();
    use sc_storage::blocking::{BlockingAtomicStorage, BlockingStorage};
    use sc_storage::{StorageErrorKind, TransactionMode, TransactionSpec, conformance::Item};
    let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
    db.apply_schema("CREATE TABLE conformance_items(id INTEGER PRIMARY KEY CHECK(id>=0),label TEXT NOT NULL,score INTEGER,ratio REAL NOT NULL)").unwrap();
    let item = |id| Item {
        id,
        label: "value".into(),
        score: None,
        ratio: 1.5,
    };
    db.transaction(
        TransactionSpec::new("statement isolation", TransactionMode::ReadWrite),
        |tx| {
            assert_eq!(
                tx.write(&item(-1)).unwrap_err().kind(),
                StorageErrorKind::Constraint
            );
            tx.write(&item(2))
        },
    )
    .unwrap();
    assert_eq!(
        <SharedDb as BlockingStorage<Item>>::read_all(&db).unwrap(),
        vec![item(2)]
    );
}
