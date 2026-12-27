include!("support/conformance_schema.rs");
use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
use sc_storage::compat::AdapterError as _;
use sc_storage::compat::StorageError;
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
    sc_storage::conformance::run_sync_suite(|| {
        let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
        for sql in CREATE_STATEMENTS {
            db.apply_schema(sql).unwrap();
        }
        db
    })
    .unwrap();
}

#[test]
fn confirmed_producer_rollback_retains_the_failure_and_the_writer() {
    use sc_storage::compat::StorageErrorKind;
    use sc_storage::conformance::Item;
    use sc_storage::sync::{Transactional, Tx, Writer};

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
        .transaction(|tx| {
            tx.upsert(&item(1, "discarded", None))?;
            Err::<(), _>(sc_storage::compat::new(
                StorageErrorKind::Other,
                "TEST.VETO",
                "refused",
                false,
                "inspect",
            ))
        })
        .unwrap_err();
    assert_eq!(error.kind(), StorageErrorKind::Other);
    assert_eq!(error.adapter_code(), "TEST.VETO");
    assert!(
        <SharedDb as sc_storage::sync::Reader<Item>>::select(
            &db,
            &sc_storage::Query::new(sc_storage::Filter::all())
        )
        .unwrap()
        .is_empty()
    );
    db.upsert(&item(2, "next", None)).unwrap();
    assert_eq!(
        <SharedDb as sc_storage::sync::Reader<Item>>::select(
            &db,
            &sc_storage::Query::new(sc_storage::Filter::all())
        )
        .unwrap(),
        [item(2, "next", None)]
    );
}

#[test]
fn producer_conflict_retries_and_exhausts_the_same_five_attempt_cap() {
    let _guard = hexide_testing::HangGuard::new();
    use sc_storage::compat::StorageErrorKind;
    for failures in [1, 5] {
        let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
        let mut attempts = 0;
        let result = sc_storage::sync::Transactional::transaction(&db, |_| {
            attempts += 1;
            if attempts <= failures {
                Err(sc_storage::compat::new(
                    StorageErrorKind::Conflict,
                    "PRODUCER.CONFLICT",
                    "producer refused this run",
                    true,
                    "Retry the producer.",
                ))
            } else {
                Ok(attempts)
            }
        });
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
    use sc_storage::sync::{Transactional, Tx};
    use sc_storage::{compat::StorageErrorKind, conformance::Item};
    let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
    db.apply_schema("CREATE TABLE conformance_items(id INTEGER PRIMARY KEY CHECK(id>=0),label TEXT NOT NULL,score INTEGER,ratio REAL NOT NULL)").unwrap();
    let item = |id| Item {
        id,
        label: "value".into(),
        score: None,
        ratio: 1.5,
    };
    db.transaction(|tx| {
        assert_eq!(
            tx.upsert(&item(-1)).unwrap_err().kind(),
            StorageErrorKind::Constraint
        );
        tx.upsert(&item(2))
    })
    .unwrap();
    assert_eq!(
        <SharedDb as sc_storage::sync::Reader<Item>>::select(
            &db,
            &sc_storage::Query::new(sc_storage::Filter::all())
        )
        .unwrap(),
        vec![item(2)]
    );
}

struct ReadOnly(SharedDb);
impl sc_storage::sync::Reader<sc_storage::conformance::Item> for ReadOnly {
    fn get(
        &self,
        key: &[sc_storage::StorageValue],
    ) -> Result<Option<sc_storage::conformance::Item>, sc_storage::compat::StorageError> {
        sc_storage::sync::Reader::get(&self.0, key)
    }
    fn select(
        &self,
        query: &sc_storage::Query,
    ) -> Result<Vec<sc_storage::conformance::Item>, sc_storage::compat::StorageError> {
        sc_storage::sync::Reader::select(&self.0, query)
    }
    fn count(&self, filter: &sc_storage::Filter) -> Result<u64, sc_storage::compat::StorageError> {
        sc_storage::sync::Reader::<sc_storage::conformance::Item>::count(&self.0, filter)
    }
}
#[test]
fn reader_only_adapter_passes_shared_suite() {
    let _guard = hexide_testing::HangGuard::new();
    let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
    for sql in CREATE_STATEMENTS {
        db.apply_schema(sql).unwrap();
    }
    for row in sc_storage::conformance::reader_rows() {
        sc_storage::sync::Writer::insert(&db, &row).unwrap();
    }
    sc_storage::conformance::run_sync_reader_suite(&ReadOnly(db)).unwrap();
}
