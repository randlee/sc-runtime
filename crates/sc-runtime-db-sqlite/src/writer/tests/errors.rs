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
