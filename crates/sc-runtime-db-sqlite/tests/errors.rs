#![cfg(any(feature = "async", feature = "sync"))]
//! Consumer-only error contract: no private adapter module is referenced.
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::compat::AdapterError as _;
use sc_storage::{compat::StorageError, compat::StorageErrorKind};
use std::error::Error;
use std::sync::Arc;

struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}

#[test]
fn opening_an_existing_directory_has_a_typed_open_error() {
    let dir = tempfile::tempdir().unwrap();
    let error = SharedDb::new(
        dir.path(),
        Arc::new(Observer),
        SharedReadPoolConfig::default(),
    )
    .unwrap_err();
    assert_eq!(error.kind(), StorageErrorKind::Other);
    assert_eq!(error.adapter_code(), "DBSQ.OPEN");
    assert!(!error.retryable());
    assert!(error.source().unwrap().is::<rusqlite::Error>());
}

#[cfg(feature = "async")]
mod operations {
    use super::*;
    use sc_storage::{Dir, Filter, Query, Reader, StorageRow, StorageValue, Writer};
    use std::future::Future;
    use std::task::{Context, Poll, Wake, Waker};

    struct Probe(i64);
    impl StorageRow for Probe {
        const TABLE: &'static str = "absent_table";
        const COLUMNS: &'static [&'static str] = &["id"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![StorageValue::Integer(self.0)])
        }
        fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
            match values.as_slice() {
                [StorageValue::Integer(id)] => Ok(Self(*id)),
                _ => Err(sc_storage::compat::new(
                    StorageErrorKind::SchemaMismatch,
                    "TEST.ROW",
                    "one integer required",
                    false,
                    "Use an integer row.",
                )),
            }
        }
    }
    #[derive(Debug)]
    struct MissingColumn;
    impl StorageRow for MissingColumn {
        const TABLE: &'static str = "present_table";
        const COLUMNS: &'static [&'static str] = &["id", "missing"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![
                StorageValue::Integer(1),
                StorageValue::Text("refused".into()),
            ])
        }
        fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
            panic!("missing column must fail before decoding: {values:?}")
        }
    }
    fn assert_native(error: StorageError, kind: StorageErrorKind) {
        assert_eq!(error.kind(), kind);
        assert_eq!(error.adapter_code(), "DBSQ.SQLITE");
        assert!(!error.retryable());
        assert!(error.source().unwrap().is::<rusqlite::Error>());
    }
    #[tokio::test]
    async fn missing_column_is_refused_by_read_and_write_ports() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("columns.sqlite");
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection.execute_batch("CREATE TABLE present_table(id INTEGER PRIMARY KEY); INSERT INTO present_table VALUES(1)").unwrap();
        drop(connection);
        let db = SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
        let error = native_result(db.upsert(&MissingColumn)).await.unwrap_err();
        assert!(
            error
                .source()
                .unwrap()
                .to_string()
                .contains(" has no column named ")
        );
        assert_native(error, StorageErrorKind::SchemaMismatch);
        let filter = Filter::all().is_not_null("missing");
        let key = [StorageValue::Integer(1)];
        assert_native(
            native_result(<SharedDb as Reader<MissingColumn>>::get(&db, &key))
                .await
                .unwrap_err(),
            StorageErrorKind::SchemaMismatch,
        );
        assert_native(
            native_result(<SharedDb as Reader<MissingColumn>>::select(
                &db,
                &sc_storage::Query::new(sc_storage::Filter::all()),
            ))
            .await
            .unwrap_err(),
            StorageErrorKind::SchemaMismatch,
        );
        assert_native(
            native_result(<SharedDb as Reader<MissingColumn>>::select(
                &db,
                &Query::new(filter.clone()).order("id", Dir::Asc).limit(1),
            ))
            .await
            .unwrap_err(),
            StorageErrorKind::SchemaMismatch,
        );
        assert_native(
            native_result(<SharedDb as Reader<MissingColumn>>::count(&db, &filter))
                .await
                .unwrap_err(),
            StorageErrorKind::SchemaMismatch,
        );
        let large = (0..1001).fold(Filter::all(), |f, _| f.is_not_null("id"));
        let error = native_result(<SharedDb as Reader<MissingColumn>>::count(&db, &large))
            .await
            .unwrap_err();
        assert!(
            error
                .source()
                .unwrap()
                .to_string()
                .contains("Expression tree is too large")
        );
        assert_native(error, StorageErrorKind::Other);
    }
    struct NativeWake(std::sync::mpsc::Sender<()>);
    impl Wake for NativeWake {
        fn wake(self: Arc<Self>) {
            let _ = self.0.send(());
        }
    }
    async fn native_result<F: Future>(future: F) -> F::Output {
        tokio::time::pause();
        let (wakes, wake) = std::sync::mpsc::channel();
        let waker = Waker::from(Arc::new(NativeWake(wakes)));
        let mut context = Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        let result = loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(result) => break result,
                // Only a real native wake permits another poll; expiry fails loudly and never selects the operation result.
                Poll::Pending => hexide_testing::recv_guarded(&wake, &"native SQLite operation"),
            }
        };
        tokio::time::resume();
        result
    }

    #[tokio::test]
    async fn statement_on_a_missing_table_keeps_the_sqlite_source() {
        let dir = tempfile::tempdir().unwrap();
        let db = SharedDb::new(
            dir.path().join("missing.sqlite"),
            Arc::new(Observer),
            SharedReadPoolConfig::default(),
        )
        .unwrap();
        let error = native_result(db.upsert(&Probe(1))).await.unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
        assert_eq!(error.adapter_code(), "DBSQ.SQLITE");
        assert!(!error.retryable());
        for error in [
            native_result(<SharedDb as Reader<Probe>>::select(
                &db,
                &sc_storage::Query::new(sc_storage::Filter::all()),
            ))
            .await
            .err()
            .unwrap(),
            native_result(<SharedDb as Reader<Probe>>::count(&db, &Filter::all()))
                .await
                .unwrap_err(),
        ] {
            assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
            assert_eq!(error.adapter_code(), "DBSQ.SQLITE");
            assert!(!error.retryable());
            assert!(error.source().unwrap().is::<rusqlite::Error>());
        }
        let native = error
            .source()
            .unwrap()
            .downcast_ref::<rusqlite::Error>()
            .expect("original SQLite error");
        assert!(native.to_string().contains("no such table: absent_table"));
    }
}
