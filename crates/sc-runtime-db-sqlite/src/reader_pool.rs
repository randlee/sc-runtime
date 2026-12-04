//! Read-only native workers. No runtime is constructed on these threads.
use crate::{
    SqliteOpenOptions, SqliteWriterError,
    reply::ReplySlot,
    writer::join_after_completion,
    writer::ops::{ReadOp, ReadOutput},
};
use std::{
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use tokio::sync::mpsc::{Sender, channel};

pub(crate) enum ReadWork {
    Read(ReadOp, ReplySlot<ReadOutput>),
    #[cfg(feature = "async")]
    Begin(crate::transaction::Begin),
    #[cfg(test)]
    Hold(Box<dyn FnOnce(&rusqlite::Connection) + Send>),
}
pub(crate) struct ReaderPool {
    sender: Option<Sender<ReadWork>>,
    workers: Vec<(thread::JoinHandle<()>, Mutex<mpsc::Receiver<()>>)>,
}
impl ReaderPool {
    pub(crate) fn open(
        path: &Path,
        options: &SqliteOpenOptions,
    ) -> Result<Self, SqliteWriterError> {
        let (sender, receiver) = channel::<ReadWork>(options.channel_capacity);
        let receiver = Arc::new(Mutex::new(receiver));
        let mut pool = Self {
            sender: Some(sender),
            workers: Vec::new(),
        };
        for index in 0..options.reader_count {
            let receiver = Arc::clone(&receiver);
            let path = path.to_owned();
            let busy = options.busy_timeout;
            let (ready, opened) = mpsc::sync_channel(1);
            let (done, finished) = mpsc::sync_channel(1);
            let handle = thread::Builder::new()
                .name(format!("sqlite-reader:{index}"))
                .spawn(move || {
                    let result = rusqlite::Connection::open_with_flags(
                        path,
                        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
                    )
                    .and_then(|connection| {
                        crate::batch::configure_with_timeout(&connection, busy, false)?;
                        Ok(connection)
                    })
                    .map_err(SqliteWriterError::open);
                    match result {
                        Ok(connection) => {
                            if ready.send(Ok(())).is_ok() {
                                reader_loop(&connection, &receiver);
                            }
                        }
                        Err(error) => {
                            let _ = ready.send(Err(error));
                        }
                    }
                    let _ = done.send(());
                })
                .map_err(SqliteWriterError::open)?;
            pool.workers.push((handle, Mutex::new(finished)));
            opened
                .recv()
                .map_err(|_| SqliteWriterError::ChannelClosed)??;
        }
        Ok(pool)
    }
    pub(crate) fn sender(&self) -> Result<&Sender<ReadWork>, SqliteWriterError> {
        self.sender.as_ref().ok_or(SqliteWriterError::ChannelClosed)
    }
}
fn reader_loop(
    connection: &rusqlite::Connection,
    receiver: &Mutex<tokio::sync::mpsc::Receiver<ReadWork>>,
) {
    loop {
        let work = receiver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .blocking_recv();
        match work {
            Some(ReadWork::Read(op, reply)) => {
                if !reply.is_closed() {
                    reply.send(op.execute(connection));
                }
            }
            #[cfg(test)]
            Some(ReadWork::Hold(body)) => body(connection),
            #[cfg(feature = "async")]
            Some(ReadWork::Begin(begin)) => crate::transaction::read_only(connection, begin),
            None => break,
        }
    }
}
impl Drop for ReaderPool {
    fn drop(&mut self) {
        self.sender.take();
        let deadline = Instant::now() + crate::SHUTDOWN_JOIN;
        join_workers_until(
            self.workers.drain(..),
            || deadline.saturating_duration_since(Instant::now()),
            |finished, bound| finished.recv_timeout(bound),
        );
    }
}

fn join_workers_until(
    workers: impl IntoIterator<Item = (thread::JoinHandle<()>, Mutex<mpsc::Receiver<()>>)>,
    mut remaining: impl FnMut() -> Duration,
    mut wait: impl FnMut(&mut mpsc::Receiver<()>, Duration) -> Result<(), mpsc::RecvTimeoutError>,
) {
    for (worker, mut finished) in workers {
        let finished = finished
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        join_after_completion(worker, |bound| wait(finished, bound.min(remaining())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn timeout_detaches_reader_that_does_not_signal_completion() {
        let (release, blocked) = mpsc::channel();
        let (exited, worker_exited) = mpsc::channel();
        let worker = thread::spawn(move || {
            blocked
                .recv_timeout(crate::constants::HANDOFF_GUARD)
                .expect("reader release hang guard");
            let _ = exited.send(());
        });
        let workers = vec![(worker, Mutex::new(mpsc::sync_channel(1).1))];
        let mut remaining = [crate::SHUTDOWN_JOIN].into_iter();
        let mut waited = Vec::new();

        join_workers_until(
            workers,
            || remaining.next().expect("one worker budget"),
            |_, bound| {
                waited.push(bound);
                Err(mpsc::RecvTimeoutError::Timeout)
            },
        );

        assert_eq!(waited, [crate::SHUTDOWN_JOIN]);
        release.send(()).expect("detached worker is still alive");
        worker_exited
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("detached worker exit hang guard");
    }

    #[test]
    fn signalled_reader_is_joined() {
        let (done_tx, done_rx) = mpsc::sync_channel(1);
        let (release, blocked) = mpsc::channel();
        let exited = Arc::new(AtomicBool::new(false));
        let worker_exited = Arc::clone(&exited);
        let worker = thread::spawn(move || {
            done_tx.send(()).expect("signal completion");
            blocked
                .recv_timeout(crate::constants::HANDOFF_GUARD)
                .expect("reader join release hang guard");
            worker_exited.store(true, Ordering::SeqCst);
        });
        let workers = vec![(worker, Mutex::new(done_rx))];

        join_workers_until(
            workers,
            || crate::SHUTDOWN_JOIN,
            |finished, bound| {
                let result = finished.recv_timeout(bound);
                release.send(()).expect("allow worker to finish");
                result
            },
        );

        assert!(exited.load(Ordering::SeqCst), "worker was joined");
    }

    #[test]
    fn all_readers_share_one_shutdown_budget() {
        let mut workers = Vec::new();
        for _ in 0..3 {
            let (done_tx, done_rx) = mpsc::sync_channel(1);
            let worker = thread::spawn(move || done_tx.send(()).expect("signal completion"));
            workers.push((worker, Mutex::new(done_rx)));
        }
        let mut budgets = [
            Duration::from_secs(5),
            Duration::from_secs(3),
            Duration::ZERO,
        ]
        .into_iter();
        let mut waits = Vec::new();

        join_workers_until(
            workers,
            || budgets.next().expect("one budget per worker"),
            |finished, bound| {
                waits.push(bound);
                finished.recv_timeout(bound)
            },
        );

        assert_eq!(
            waits,
            [
                Duration::from_secs(5),
                Duration::from_secs(3),
                Duration::ZERO
            ]
        );
    }
}
