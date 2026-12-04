#![cfg(test)]
use super::*;

#[tokio::test]
async fn engine_rollback_refuses_later_writes_and_keeps_the_writer_usable() {
    bounded(async {
        let (_directory, db) = database(false).await;
        db.writer.submit_async(WriteOp::Raw {
            sql: "CREATE TRIGGER abort_write BEFORE INSERT ON \"scalar\"\" rows\" WHEN NEW.id = -1 BEGIN SELECT RAISE(ROLLBACK, 'engine abort'); END".into(), params: vec![],
        }).await.unwrap();
        let error = db.transaction(&TransactionSpec::new("engine rollback", Mode::ReadWrite), |tx| Box::pin(async move {
            tx.write(&scalar(1, None)).await?;
            let first = tx.write(&scalar(-1, None)).await.unwrap_err();
            assert_eq!(first.kind(), StorageErrorKind::Constraint);
            let later = tx.write(&scalar(2, None)).await.unwrap_err();
            assert_eq!(later.to_string(), first.to_string());
            Ok(())
        })).await.unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Constraint);
        assert!(Storage::<Scalar>::read_all(&db).await.unwrap().is_empty());
        db.write(&scalar(3, None)).await.unwrap();
        assert_eq!(Storage::<Scalar>::read_all(&db).await.unwrap(), [scalar(3, None)]);
    }).await;
}

#[tokio::test]
async fn native_actor_refuses_a_write_after_rollback_without_a_handle_check() {
    bounded(async {
        let (_directory, db) = database(false).await;
        db.writer.submit_async(WriteOp::Raw {
            sql: "CREATE TRIGGER abort_write BEFORE INSERT ON \"scalar\"\" rows\" WHEN NEW.id = -1 BEGIN SELECT RAISE(ROLLBACK, 'engine abort'); END".into(), params: vec![],
        }).await.unwrap();
        let (begin, ready, _waiting, mut driver) = begin(2);
        submit_begin(&db, begin, std::future::pending()).await.unwrap();
        ready.await.unwrap().unwrap().unwrap();
        let first = driver.call(|reply| Command::Write(WriteOp::write(&scalar(-1, None)).unwrap(), reply)).await.unwrap_err();
        let later = driver.call(|reply| Command::Write(WriteOp::write(&scalar(2, None)).unwrap(), reply)).await.unwrap_err();
        assert_eq!(later.to_string(), first.to_string());
        assert!(driver.finish(true).await.is_err());
        assert!(Storage::<Scalar>::read_all(&db).await.unwrap().is_empty());
    }).await;
}

// The native function reports SQLITE_IOERR on demand. This exercises SQLite's
// rollback rule; it does not simulate or claim a physical disk failure.
#[derive(Debug)]
struct RollbackRead(i64);
impl sc_storage::StorageRow for RollbackRead {
    const TABLE: &'static str = "read_rollback";
    const COLUMNS: &'static [&'static str] = &["id"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![StorageValue::Integer(self.0)])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match values.as_slice() {
            [StorageValue::Integer(id)] => Ok(Self(*id)),
            _ => Err(crate::writer::ops::invalid_value("rollback read row")),
        }
    }
}
fn install_read_rollback(db: &SharedDb) {
    db.with_connection(|connection| {
        connection
            .create_scalar_function(
                "read_ioerr",
                0,
                rusqlite::functions::FunctionFlags::SQLITE_UTF8
                    | rusqlite::functions::FunctionFlags::SQLITE_INNOCUOUS,
                |_| {
                    Err::<i64, _>(rusqlite::Error::SqliteFailure(
                        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_IOERR),
                        None,
                    ))
                },
            )
            .unwrap();
        connection
            .execute_batch("CREATE VIEW read_rollback AS SELECT read_ioerr() AS id")
            .unwrap();
        Ok(())
    })
    .unwrap();
}
fn same_fault(actual: &StorageError, first: &StorageError) {
    assert_eq!(actual.code(), first.code());
    assert_eq!(actual.kind(), first.kind());
    assert_eq!(actual.to_string(), first.to_string());
    assert_eq!(actual.recovery(), first.recovery());
    assert_eq!(
        std::error::Error::source(actual).unwrap().to_string(),
        std::error::Error::source(first).unwrap().to_string()
    );
}

#[tokio::test]
async fn read_rollback_refuses_later_rows_and_preserves_the_public_cause() {
    bounded(async {
        let (_directory, db) = database(false).await;
        install_read_rollback(&db);
        let first_fault = Arc::new(std::sync::Mutex::new(None));
        let error = db
            .transaction(
                &TransactionSpec::new("read engine rollback", Mode::ReadWrite),
                |tx| {
                    let fault = Arc::clone(&first_fault);
                    Box::pin(async move {
                        tx.write(&scalar(1, None)).await?;
                        let first = tx
                            .read::<RollbackRead>(&[StorageValue::Integer(1)])
                            .await
                            .unwrap_err();
                        assert_eq!(first.code(), "DBSQ.SQLITE");
                        assert!(first.to_string().contains("disk I/O error"));
                        let later = tx.write(&scalar(2, None)).await;
                        assert!(
                            later.is_err(),
                            "a write after read-induced rollback must be refused"
                        );
                        same_fault(&later.unwrap_err(), &first);
                        let later = tx
                            .read::<Scalar>(&[StorageValue::Integer(1)])
                            .await
                            .unwrap_err();
                        same_fault(&later, &first);
                        *fault.lock().unwrap() = Some(first);
                        Ok(())
                    })
                },
            )
            .await
            .unwrap_err();
        same_fault(&error, first_fault.lock().unwrap().as_ref().unwrap());
        assert!(Storage::<Scalar>::read_all(&db).await.unwrap().is_empty());
        db.write(&scalar(3, None)).await.unwrap();
        assert_eq!(
            Storage::<Scalar>::read_all(&db).await.unwrap(),
            [scalar(3, None)]
        );
    })
    .await;
}

#[tokio::test]
async fn native_actor_remembers_read_rollback_without_a_handle_check() {
    bounded(async {
        let (_directory, db) = database(false).await;
        install_read_rollback(&db);
        let (begin, ready, _waiting, mut driver) = begin(2);
        submit_begin(&db, begin, std::future::pending())
            .await
            .unwrap();
        ready.await.unwrap().unwrap().unwrap();
        driver
            .call(|reply| Command::Write(WriteOp::write(&scalar(1, None)).unwrap(), reply))
            .await
            .unwrap();
        let op =
            ReadOp::new::<RollbackRead>(ReadKind::Key(vec![StorageValue::Integer(1)])).unwrap();
        let first = driver
            .call(|reply| Command::Read(op, reply))
            .await
            .err()
            .unwrap();
        assert_eq!(first.code(), "DBSQ.SQLITE");
        assert!(first.to_string().contains("disk I/O error"));
        let later = driver
            .call(|reply| Command::Write(WriteOp::write(&scalar(2, None)).unwrap(), reply))
            .await;
        assert!(
            later.is_err(),
            "native actor must refuse a write after read-induced rollback"
        );
        same_fault(&later.unwrap_err(), &first);
        let op = ReadOp::new::<Scalar>(ReadKind::All).unwrap();
        let later = driver
            .call(|reply| Command::Read(op, reply))
            .await
            .err()
            .unwrap();
        same_fault(&later, &first);
        assert!(driver.aborted.load(Ordering::Acquire));
        same_fault(&driver.finish(true).await.unwrap_err(), &first);
        assert!(Storage::<Scalar>::read_all(&db).await.unwrap().is_empty());
        db.write(&scalar(3, None)).await.unwrap();
        assert_eq!(
            Storage::<Scalar>::read_all(&db).await.unwrap(),
            [scalar(3, None)]
        );
    })
    .await;
}

#[tokio::test]
async fn dropped_mutation_is_sticky_and_native_bridge_rolls_back() {
    bounded(async {
        let (_directory, db) = database(false).await;
        db.write(&scalar(1, Some("old"))).await.unwrap();
        let (entered_tx, entered_rx) = oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let entered_tx = std::sync::Mutex::new(Some(entered_tx));
        db.with_connection(move |connection| {
            connection.create_scalar_function("gate_dropped_write", 0, rusqlite::functions::FunctionFlags::SQLITE_UTF8, move |_| {
                if let Some(entered_tx) = entered_tx.lock().unwrap().take() {
                    entered_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                }
                Ok(0_i64)
            }).unwrap();
            connection.execute_batch("CREATE TRIGGER gate_dropped_write BEFORE UPDATE ON \"scalar\"\" rows\" BEGIN SELECT gate_dropped_write(); END").unwrap();
            Ok(())
        }).unwrap();
        let (drop_tx, drop_rx) = oneshot::channel::<()>();
        let (dropped_tx, dropped_rx) = oneshot::channel::<()>();
        let (resume_tx, resume_rx) = oneshot::channel::<()>();
        let mut slot = Some((drop_rx, dropped_tx, resume_rx));
        let task_db = db.clone();
        let task = tokio::spawn(async move {
            task_db.transaction(&TransactionSpec::new("dropped_write", Mode::ReadWrite), move |tx| {
                let (drop_rx, dropped_tx, resume_rx) = slot.take().unwrap();
                Box::pin(async move {
                    let row = scalar(1, Some("new"));
                    tokio::select! { result = tx.write(&row) => panic!("write finished before release: {result:?}"), _ = drop_rx => {} }
                    dropped_tx.send(()).unwrap();
                    resume_rx.await.unwrap();
                    tx.write(&scalar(1, Some("later"))).await?;
                    Ok(())
                })
            }).await
        });
        entered_rx.await.unwrap();
        drop_tx.send(()).unwrap();
        dropped_rx.await.unwrap();
        release_tx.send(()).unwrap();
        resume_tx.send(()).unwrap();
        let error = task.await.unwrap().unwrap_err();
        assert_eq!((error.code(), error.kind(), error.retryable()), ("STO.INCOMPLETE_OPERATION", StorageErrorKind::Other, false));
        assert_eq!(Storage::<Scalar>::read_all(&db).await.unwrap(), [scalar(1, Some("old"))]);
        db.transaction(&TransactionSpec::new("reuse", Mode::ReadWrite), |tx| Box::pin(async move {
            assert!(tx.read::<Scalar>(&[StorageValue::Integer(1)]).await?.is_some());
            Ok(())
        })).await.unwrap();
    }).await;
}
