#![cfg(test)]
use super::*;
use sc_storage::StorageRow;

#[tokio::test]
async fn accepted_finish_waits_for_reply_after_the_native_receiver_closes() {
    bounded(async {
        let (sender, mut receiver) = mpsc::channel(1);
        let mut driver = Driver {
            sender,
            aborted: Arc::new(AtomicBool::new(false)),
        };
        let slot = Arc::new(std::sync::Mutex::new(None));
        let stored = Arc::clone(&slot);
        let mut call = Box::pin(driver.call_after_send(Command::Commit, move || {
            let command = receiver.try_recv().unwrap();
            command.accept();
            drop(receiver);
            let Command::Commit(reply) = command else {
                panic!("commit command");
            };
            *stored.lock().unwrap() = Some(reply);
        }));
        pending(call.as_mut()).await;
        slot.lock().unwrap().take().unwrap().send(Ok(()));
        call.await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn unaccepted_finish_fails_closed_when_the_native_receiver_discards_it() {
    bounded(async {
        let (sender, receiver) = mpsc::channel(1);
        let mut driver = Driver {
            sender,
            aborted: Arc::new(AtomicBool::new(false)),
        };
        let result = driver
            .call_after_send(Command::Commit, move || drop(receiver))
            .await;
        assert_eq!(result.unwrap_err().code(), "DBSQ.CHANNEL_CLOSED");
    })
    .await;
}

#[tokio::test]
async fn configured_zero_write_deadline_expires_a_queued_second_transaction() {
    bounded(async {
        let mut config = options();
        config.write_deadline = std::time::Duration::ZERO;
        let (_dir, db) = database(false, config).await;
        let Held {
            producer,
            entered: entry,
            release,
            ..
        } = held(true);
        let spec = TransactionSpec::new("configured write deadline", Mode::ReadWrite);
        let mut first = Box::pin(writer_transaction(
            &db.core,
            &spec,
            producer,
            std::future::pending::<()>(),
            std::future::pending::<()>,
        ));
        entered(first.as_mut(), entry).await;
        let invoked = Arc::new(AtomicBool::new(false));
        let probe = Arc::clone(&invoked);
        let error = db
            .transaction(&spec, move |tx| {
                probe.store(true, Ordering::SeqCst);
                Box::pin(async move { tx.write(&scalar(2, Some("second"))).await })
            })
            .await
            .unwrap_err();
        assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
        assert!(!error.retryable());
        assert!(!invoked.load(Ordering::SeqCst));
        let error = db
            .write(&scalar(3, Some("queued single write")))
            .await
            .unwrap_err();
        assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
        assert!(error.retryable());
        release.send(()).unwrap();
        first.await.unwrap();
        writer_transaction(
            &db.core,
            &spec,
            |tx| {
                Box::pin(async move {
                    assert!(
                        tx.read::<Scalar>(&[StorageValue::Integer(2)])
                            .await?
                            .is_none()
                    );
                    assert!(
                        tx.read::<Scalar>(&[StorageValue::Integer(3)])
                            .await?
                            .is_none()
                    );
                    Ok(())
                })
            },
            std::future::pending::<()>(),
            std::future::pending::<()>,
        )
        .await
        .unwrap();
        assert_eq!(
            Storage::<Scalar>::read_all(&db).await.unwrap(),
            [scalar(1, Some("inside"))]
        );
    })
    .await;
}

#[tokio::test]
async fn configured_zero_read_deadline_bounds_reader_and_memory_writer_waits() {
    bounded(async {
        for memory in [false, true] {
            let mut config = options();
            config.read_deadline = std::time::Duration::ZERO;
            let (_dir, db) = database(memory, config).await;
            let Held {
                producer,
                entered: entry,
                release,
                ..
            } = held(false);
            let spec = TransactionSpec::new("configured read deadline", Mode::ReadOnly);
            let mut first = Box::pin(read_with_expiry(
                &db.core,
                &spec,
                producer,
                std::future::pending::<()>(),
            ));
            entered(first.as_mut(), entry).await;
            let invoked = Arc::new(AtomicBool::new(false));
            let probe = Arc::clone(&invoked);
            let error = db
                .transaction(&spec, move |_| {
                    probe.store(true, Ordering::SeqCst);
                    Box::pin(async { Ok(()) })
                })
                .await
                .unwrap_err();
            assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
            assert_eq!(error.kind(), StorageErrorKind::Timeout);
            assert!(!invoked.load(Ordering::SeqCst));
            release.send(()).unwrap();
            first.await.unwrap();
            db.write(&scalar(2, Some("after"))).await.unwrap();
        }
    })
    .await;
}

#[tokio::test]
async fn producer_panic_rolls_back_without_killing_the_native_writer() {
    bounded(async {
        let (_dir, db) = database(false, options()).await;
        let caller = db.clone();
        let task = tokio::spawn(async move {
            let result: Result<(), StorageError> = caller
                .transaction(&TransactionSpec::new("panic", Mode::ReadWrite), |tx| {
                    Box::pin(async move {
                        tx.write(&scalar(1, Some("discarded"))).await?;
                        panic!("producer panic");
                    })
                })
                .await;
            result
        });
        assert!(task.await.unwrap_err().is_panic());
        db.write(&scalar(2, Some("survived"))).await.unwrap();
        assert_eq!(
            Storage::<Scalar>::read_all(&db).await.unwrap(),
            [scalar(2, Some("survived"))]
        );
    })
    .await;
}

#[derive(Debug, PartialEq)]
struct EdgeRow<const NULLABLE: bool> {
    id: i64,
    label: String,
}
impl<const NULLABLE: bool> StorageRow for EdgeRow<NULLABLE> {
    const TABLE: &'static str = if NULLABLE {
        "null_keys"
    } else {
        "deferred_child"
    };
    const COLUMNS: &'static [&'static str] = &["id", "tenant", "label"];
    const KEY_COLUMNS: &'static [&'static str] = &["tenant", "id"];
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![
            StorageValue::Integer(self.id),
            StorageValue::Null,
            StorageValue::Text(self.label.clone()),
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match <[StorageValue; 3]>::try_from(values) {
            Ok(
                [
                    StorageValue::Integer(id),
                    StorageValue::Null,
                    StorageValue::Text(label),
                ],
            ) => Ok(Self { id, label }),
            _ => Err(crate::writer::ops::invalid_value("edge row codec")),
        }
    }
}
async fn raw(db: &SqliteDatabase, sql: &str) {
    crate::async_impl::submit::write(
        &db.core.writer,
        WriteOp::Raw {
            sql: sql.into(),
            params: vec![],
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn duplicate_nullable_key_is_constraint_and_keeps_the_transaction_usable() {
    bounded(async {
        let (_dir, db) = database(false, options()).await;
        raw(
            &db,
            "CREATE TABLE null_keys(id INTEGER, tenant TEXT, label TEXT, PRIMARY KEY(tenant,id))",
        )
        .await;
        db.transaction(
            &TransactionSpec::new("nullable insert", Mode::ReadWrite),
            |tx| {
                Box::pin(async move {
                    let first = EdgeRow::<true> {
                        id: 1,
                        label: "first".into(),
                    };
                    tx.insert(&first).await?;
                    let error = tx
                        .insert(&EdgeRow::<true> {
                            id: 1,
                            label: "second".into(),
                        })
                        .await
                        .unwrap_err();
                    assert_eq!(error.kind(), StorageErrorKind::Constraint);
                    assert_eq!(
                        tx.read::<EdgeRow<true>>(&[StorageValue::Null, StorageValue::Integer(1)])
                            .await?,
                        Some(first)
                    );
                    Ok(())
                })
            },
        )
        .await
        .unwrap();
        assert_eq!(
            Storage::<EdgeRow<true>>::read_all(&db).await.unwrap(),
            [EdgeRow {
                id: 1,
                label: "first".into()
            }]
        );
    })
    .await;
}

#[tokio::test]
async fn deferred_outer_commit_failure_reaches_the_transaction_caller() {
    bounded(async {
        let (_dir, db) = database(false, options()).await;
        raw(&db, "CREATE TABLE parent(id INTEGER PRIMARY KEY)").await;
        raw(&db, "CREATE TABLE deferred_child(id INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED, tenant TEXT, label TEXT, PRIMARY KEY(tenant,id))").await;
        let error = db.transaction(&TransactionSpec::new("commit failure", Mode::ReadWrite), |tx| Box::pin(async move {
            tx.write(&EdgeRow::<false> { id: 1, label: "uncommitted".into() }).await
        })).await.unwrap_err();
        assert_eq!(error.code(), "DBSQ.COMMIT");
        assert_eq!(error.kind(), StorageErrorKind::Constraint);
        assert!(Storage::<EdgeRow<false>>::read_all(&db).await.unwrap().is_empty());
        raw(&db, "INSERT INTO parent VALUES(1)").await;
        db.write(&EdgeRow::<false> { id: 1, label: "committed".into() }).await.unwrap();
        assert_eq!(Storage::<EdgeRow<false>>::read_all(&db).await.unwrap(), [EdgeRow { id: 1, label: "committed".into() }]);
    }).await;
}
