#![cfg(test)]
use super::*;
use crate::test_rows::{self, Scalar, scalar};
use sc_storage::{Storage, StorageErrorKind};
use std::{future::Future, pin::Pin, task::Poll};

const FAILURE_GUARD: Duration = Duration::from_secs(1800);
const CALLER_BUDGET: Duration = Duration::from_secs(1);

struct Gate {
    entered: mpsc::Receiver<()>,
    release: Option<mpsc::Sender<()>>,
}
impl Gate {
    fn new() -> (Self, impl FnOnce() -> bool + Send + 'static) {
        let (entered, entry) = mpsc::channel();
        let (release, released) = mpsc::channel();
        (
            Self {
                entered: entry,
                release: Some(release),
            },
            move || entered.send(()).is_ok() && released.recv().is_ok(),
        )
    }
    fn wait(&self) {
        // Block only the test thread, keeping paused Tokio time stationary
        // until the native engine has reached the observed stage.
        self.entered.recv_timeout(FAILURE_GUARD).unwrap();
    }
    fn release(&mut self) {
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
    }
}
impl Drop for Gate {
    fn drop(&mut self) {
        self.release();
    }
}
struct InterruptOnDrop(Option<rusqlite::InterruptHandle>);
impl InterruptOnDrop {
    fn interrupt(&mut self) {
        if let Some(interrupt) = self.0.take() {
            interrupt.interrupt();
        }
    }
}
impl Drop for InterruptOnDrop {
    fn drop(&mut self) {
        self.interrupt();
    }
}
fn database() -> (tempfile::TempDir, crate::SharedDb) {
    let (directory, path) = test_rows::file();
    let mut database = test_rows::open(path).unwrap();
    Arc::get_mut(&mut database.writer)
        .unwrap()
        .write_op_deadline = CALLER_BUDGET;
    (directory, database)
}
async fn poll_pending<F: Future>(mut future: Pin<&mut F>) {
    std::future::poll_fn(|cx| {
        assert!(future.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
}
async fn verify_reuse(database: &mut crate::SharedDb, expected: Vec<Scalar>) {
    Arc::get_mut(&mut database.writer)
        .unwrap()
        .write_op_deadline = FAILURE_GUARD;
    database.write(&scalar(2, Some("after"))).await.unwrap();
    assert_eq!(
        Storage::<Scalar>::read_all(database).await.unwrap(),
        expected
    );
}

#[tokio::test(start_paused = true)]
async fn caller_deadline_while_sqlite_is_busy_does_not_cancel_the_write() {
    tokio::time::timeout(FAILURE_GUARD, async {
        let (_directory, mut database) = database();
        let peer = rusqlite::Connection::open(database.target_path().unwrap()).unwrap();
        peer.execute_batch("BEGIN IMMEDIATE").unwrap();
        let (mut gate, wait) = Gate::new();
        let mut wait = Some(wait);
        database.writer_queue.with_connection(|connection| {
            connection
                .busy_handler(Some(move |_| wait.take().is_some_and(|wait| wait())))
                .unwrap();
        });
        let row = scalar(1, Some("late commit"));
        let mut write = Box::pin(database.write(&row));
        poll_pending(write.as_mut()).await;
        gate.wait();
        tokio::time::advance(CALLER_BUDGET).await;
        let error = write.await.unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Timeout);
        assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
        assert!(!error.retryable());
        tokio::time::resume();
        // The peer and native busy callback are still held when expiry returns.
        peer.execute_batch("ROLLBACK").unwrap();
        gate.release();
        verify_reuse(&mut database, vec![row, scalar(2, Some("after"))]).await;
    })
    .await
    .expect("failure-only hang guard");
}

#[tokio::test(start_paused = true)]
async fn caller_deadline_does_not_interrupt_a_recursive_writer_statement() {
    tokio::time::timeout(FAILURE_GUARD, async {
        let (_directory, mut database) = database();
        let mut interrupt = InterruptOnDrop(Some(database.writer_queue.with_connection(
            |connection| {
                connection.execute_batch(
                    "CREATE TRIGGER recursive_insert BEFORE INSERT ON \"scalar\"\" rows\" WHEN NEW.id = 1
                     BEGIN SELECT (WITH RECURSIVE numbers(n) AS
                     (VALUES(0) UNION ALL SELECT n FROM numbers) SELECT sum(n) FROM numbers); END;",
                ).unwrap();
                connection.get_interrupt_handle()
            },
        )));
        let (mut first, first_wait) = Gate::new();
        let (mut continued, continued_wait) = Gate::new();
        let mut waits = [first_wait, continued_wait].into_iter();
        database.writer_queue.with_connection(|connection| {
            // The empty-table BEGIN/UPDATE/INSERT setup is finite. Repeated
            // callbacks at this cadence occur inside the recursive trigger.
            connection.progress_handler(1000, Some(move || {
                waits.next().is_some_and(|wait| !wait())
            })).expect("install progress handler");
        });
        let row = scalar(1, Some("recursive"));
        let mut write = Box::pin(database.write(&row));
        poll_pending(write.as_mut()).await;
        first.wait();
        tokio::time::advance(CALLER_BUDGET).await;
        let error = write.await.unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Timeout);
        assert!(!error.retryable());
        tokio::time::resume();
        first.release();
        continued.wait();
        // Native progress AFTER caller expiry proves production did not cut
        // it off. This explicit test-owned interrupt is cleanup, not that proof.
        interrupt.interrupt();
        continued.release();
        verify_reuse(&mut database, vec![scalar(2, Some("after"))]).await;
    })
    .await
    .expect("failure-only hang guard");
}
