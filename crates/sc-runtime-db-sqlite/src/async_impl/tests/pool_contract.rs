#![cfg(test)]

use super::*;
use crate::{SharedReadPoolConfig, reader_pool::ReaderPoolConfig};
use std::{future::Future, num::NonZeroUsize, time::Duration};

const FAILURE_GUARD: Duration = Duration::from_secs(1800);

fn database(deadline: Duration) -> (tempfile::TempDir, SqliteDatabase) {
    let (directory, path) = test_rows::file();
    let defaults = SharedReadPoolConfig::default();
    let config = SharedReadPoolConfig {
        pool: ReaderPoolConfig {
            pool_size: NonZeroUsize::new(1).unwrap(),
            queue_depth: NonZeroUsize::new(1).unwrap(),
            max_quarantined: NonZeroUsize::new(1).unwrap(),
            request_deadline: deadline,
            ..defaults.pool
        },
        ..defaults
    };
    (
        directory,
        SqliteDatabase::new(path, test_rows::observability(), config).unwrap(),
    )
}

async fn assert_pending<F: Future>(future: &mut std::pin::Pin<Box<F>>) {
    std::future::poll_fn(|cx| {
        assert!(future.as_mut().poll(cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
}

#[tokio::test]
async fn saturated_reader_pool_returns_public_retryable_queue_full() {
    let (_directory, database) = database(FAILURE_GUARD);
    let (entered, entry) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    let mut active = Box::pin(database.read_with_deadline_async(FAILURE_GUARD, move |_| {
        entered.send(()).unwrap();
        let _ = released.recv();
        Ok(())
    }));
    assert_pending(&mut active).await;
    entry.recv_timeout(FAILURE_GUARD).unwrap();
    let mut queued = Box::pin(database.read_with_deadline_async(FAILURE_GUARD, |_| Ok(())));
    assert_pending(&mut queued).await;
    let error = Storage::<Scalar>::read(&database, &[V::Integer(1)])
        .await
        .unwrap_err();
    assert_eq!(error.code(), "DBSQ.QUEUE_FULL");
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Timeout);
    assert!(error.retryable());
    release.send(()).unwrap();
    active.await.unwrap();
    queued.await.unwrap();
}

#[tokio::test]
async fn expired_reader_request_returns_public_nonretryable_deadline() {
    let (_directory, database) = database(Duration::ZERO);
    let (entered, entry) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    let mut active = Box::pin(database.read_with_deadline_async(FAILURE_GUARD, move |_| {
        entered.send(()).unwrap();
        let _ = released.recv();
        Ok(())
    }));
    assert_pending(&mut active).await;
    entry.recv_timeout(FAILURE_GUARD).unwrap();
    // The zero caller budget is controlled input. The native worker cannot
    // reply while held, so no host elapsed time or scheduler race is an oracle.
    let error = Storage::<Scalar>::read(&database, &[V::Integer(1)])
        .await
        .unwrap_err();
    assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Timeout);
    assert!(!error.retryable());
    release.send(()).unwrap();
    active.await.unwrap();
}
