#![cfg(test)]

use super::*;

#[tokio::test(start_paused = true)]
async fn unadmitted_write_is_retryable_queue_full() {
    use std::future::Future;
    let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
    sender.try_send(queued_write()).unwrap();
    let writer = SqliteWriter {
        sender: Some(sender),
        worker: None,
        observability: crate::test_rows::observability(),
        write_op_deadline: Duration::from_secs(1),
        shutdown_join_deadline: Duration::from_secs(1),
    };
    let mut call = Box::pin(writer.submit_async(WriteOp::Raw {
        sql: "SELECT 2".into(),
        params: vec![],
    }));
    std::future::poll_fn(|cx| {
        assert!(call.as_mut().poll(cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    tokio::time::advance(Duration::from_secs(1)).await;
    let error = crate::error::storage_error(call.await.unwrap_err(), None, true);
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Timeout);
    assert_eq!(error.code(), "DBSQ.QUEUE_FULL");
    assert!(error.retryable());
    assert!(error.recovery().contains("not accepted"));
    assert!(matches!(
        receiver.try_recv(),
        Ok(WriterMessage::Submit { .. })
    ));
    assert!(matches!(
        receiver.try_recv(),
        Err(tokio::sync::mpsc::error::TryRecvError::Empty)
    ));
}

#[cfg(feature = "async")]
#[tokio::test]
async fn failed_savepoint_release_returns_public_commit() {
    use rusqlite::hooks::{AuthAction, AuthContext, Authorization, TransactionOperation};
    use sc_storage::Storage;
    use std::sync::atomic::Ordering;
    let (_directory, path) = crate::test_rows::file();
    let mut config = crate::SharedReadPoolConfig::default();
    config.pool.request_deadline = FAILURE_GUARD;
    let mut db = crate::SharedDb::new(path, crate::test_rows::observability(), config).unwrap();
    Arc::get_mut(&mut db.writer).unwrap().write_op_deadline = FAILURE_GUARD;
    let denied = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let observed = Arc::clone(&denied);
    db.with_connection(|connection| {
        connection
            .authorizer(Some(move |context: AuthContext<'_>| {
                if matches!(
                    context.action,
                    AuthAction::Savepoint {
                        operation: TransactionOperation::Release,
                        ..
                    }
                ) && !observed.swap(true, Ordering::AcqRel)
                {
                    Authorization::Deny
                } else {
                    Authorization::Allow
                }
            }))
            .unwrap();
        Ok(())
    })
    .unwrap();
    let error = Storage::<crate::test_rows::Scalar>::write(&db, &crate::test_rows::scalar(1, None))
        .await
        .unwrap_err();
    assert!(
        denied.load(Ordering::Acquire),
        "native savepoint release was denied"
    );
    assert_eq!(error.code(), "DBSQ.COMMIT");
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Other);
    assert!(!error.retryable());
    assert!(error.to_string().contains("not authorized"));
    assert!(std::error::Error::source(&error).is_some());
    assert!(
        Storage::<crate::test_rows::Scalar>::read_all(&db)
            .await
            .unwrap()
            .is_empty()
    );
    db.with_connection(|connection| {
        connection
            .authorizer(None::<fn(AuthContext<'_>) -> Authorization>)
            .unwrap();
        Ok(())
    })
    .unwrap();
    Storage::<crate::test_rows::Scalar>::write(&db, &crate::test_rows::scalar(2, None))
        .await
        .unwrap();
}
