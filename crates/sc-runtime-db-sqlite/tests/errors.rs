#![cfg(any(feature = "async", feature = "blocking"))]
//! Consumer-only error contract: no private adapter module is referenced.
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{StorageError, StorageErrorKind};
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
    assert_eq!(error.code(), "DBSQ.OPEN");
    assert!(!error.retryable());
    assert!(error.source().unwrap().is::<rusqlite::Error>());
}

#[cfg(feature = "async")]
mod operations {
    use super::*;
    use sc_storage::{Condition, Filter, Order, Storage, StorageQuery, StorageRow, StorageValue};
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
                _ => Err(StorageError::new(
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
        assert_eq!(error.code(), "DBSQ.SQLITE");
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
        let error = native_result(db.write(&MissingColumn)).await.unwrap_err();
        assert!(
            error
                .source()
                .unwrap()
                .to_string()
                .contains(" has no column named ")
        );
        assert_native(error, StorageErrorKind::SchemaMismatch);
        let filter = Filter::new(vec![
            Condition::is_not_null::<MissingColumn>("missing").unwrap(),
        ])
        .unwrap();
        let order = Order::new::<MissingColumn>("id", false).unwrap();
        let key = [StorageValue::Integer(1)];
        assert_native(
            native_result(<SharedDb as Storage<MissingColumn>>::read(&db, &key))
                .await
                .unwrap_err(),
            StorageErrorKind::SchemaMismatch,
        );
        assert_native(
            native_result(<SharedDb as Storage<MissingColumn>>::read_all(&db))
                .await
                .unwrap_err(),
            StorageErrorKind::SchemaMismatch,
        );
        assert_native(
            native_result(<SharedDb as StorageQuery<MissingColumn>>::read_where(
                &db,
                &filter,
                &order,
                std::num::NonZeroU32::MIN,
            ))
            .await
            .unwrap_err(),
            StorageErrorKind::SchemaMismatch,
        );
        assert_native(
            native_result(<SharedDb as StorageQuery<MissingColumn>>::count(
                &db, &filter,
            ))
            .await
            .unwrap_err(),
            StorageErrorKind::SchemaMismatch,
        );
        let condition = Condition::is_not_null::<MissingColumn>("id").unwrap();
        let large = Filter::new(vec![condition; 1001]).unwrap();
        let error = native_result(<SharedDb as StorageQuery<MissingColumn>>::count(
            &db, &large,
        ))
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
                Poll::Pending => wake
                    .recv_timeout(std::time::Duration::from_secs(1800))
                    .expect("native SQLite operation hung"),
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
        let error = native_result(db.write(&Probe(1))).await.unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
        assert_eq!(error.code(), "DBSQ.SQLITE");
        assert!(!error.retryable());
        for error in [
            native_result(<SharedDb as Storage<Probe>>::read_all(&db))
                .await
                .err()
                .unwrap(),
            native_result(<SharedDb as StorageQuery<Probe>>::count(
                &db,
                &Filter::new(vec![]).unwrap(),
            ))
            .await
            .unwrap_err(),
        ] {
            assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
            assert_eq!(error.code(), "DBSQ.SQLITE");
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
