//! Native writer ownership shared by both feature facades.
#[cfg(test)]
use crate::batch::TestQueue;
use crate::batch::{self, Job, WriterParts};
use crate::{SHUTDOWN_JOIN, SqliteOpenOptions, SqliteWriterError};
#[cfg(test)]
use std::sync::atomic::AtomicBool;
use std::{
    fmt,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::Duration,
};
use tokio::sync::mpsc::{Sender, channel};
pub(crate) mod ops;
mod sql;

#[cfg(all(test, feature = "blocking"))]
pub(crate) trait TestWait: Send + Sync {
    fn now(&self) -> std::time::Instant;
    fn wait(&self, duration: Duration);
    /// Whether the reply wait is driven by this clock; admission-only clocks say no.
    fn controls_reply(&self) -> bool;
    /// Blocks the reply wait until the controlled clock may have moved.
    fn reply_wait(&self, remaining: Duration);
}

pub(crate) struct Writer {
    pub(crate) sender: Option<Sender<Job>>,
    pub(crate) options: SqliteOpenOptions,
    #[cfg(all(test, feature = "blocking"))]
    pub(crate) test_wait: Mutex<Option<Arc<dyn TestWait>>>,
    join: Mutex<Option<JoinHandle<()>>>,
    done: Mutex<mpsc::Receiver<()>>,
    #[cfg(test)]
    pub(crate) queued: Arc<TestQueue>,
    #[cfg(test)]
    pub(crate) finished: Arc<AtomicBool>,
}
impl Writer {
    pub(crate) fn open(
        path: &Path,
        options: SqliteOpenOptions,
    ) -> Result<Arc<Self>, SqliteWriterError> {
        if options.busy_timeout.as_millis() > i32::MAX as u128
            || options.channel_capacity == 0
            || options.channel_capacity > tokio::sync::Semaphore::MAX_PERMITS
            || options.reader_count == 0
        {
            return Err(SqliteWriterError::open(std::io::Error::other(
                "channel capacity must fit Tokio, reader count must be positive, and busy timeout must fit SQLite milliseconds",
            )));
        }
        let (sender, jobs) = channel(options.channel_capacity);
        let (done_tx, done) = mpsc::sync_channel(1);
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        #[cfg(test)]
        let queued = Arc::new(TestQueue::default());
        #[cfg(test)]
        let finished = Arc::new(AtomicBool::new(false));
        let parts = WriterParts {
            jobs,
            done: done_tx,
            drain_budget: options.drain_budget,
            #[cfg(test)]
            queued: Arc::clone(&queued),
            #[cfg(test)]
            finished: Arc::clone(&finished),
        };
        let path = path.to_owned();
        let busy = options.busy_timeout;
        let handle = thread::Builder::new()
            .name(writer_thread_name(&path))
            .spawn(move || {
                let connection = rusqlite::Connection::open(path)
                    .and_then(|connection| {
                        batch::configure_with_timeout(&connection, busy, true)?;
                        Ok(connection)
                    })
                    .map_err(SqliteWriterError::open);
                match connection {
                    Ok(connection) => {
                        if ready_tx.send(Ok(())).is_ok() {
                            batch::writer_thread(connection, parts);
                        }
                    }
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                    }
                }
            })
            .map_err(SqliteWriterError::open)?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Arc::new(Self {
                sender: Some(sender),
                options,
                #[cfg(all(test, feature = "blocking"))]
                test_wait: Mutex::new(None),
                join: Mutex::new(Some(handle)),
                done: Mutex::new(done),
                #[cfg(test)]
                queued,
                #[cfg(test)]
                finished,
            })),
            result => {
                let _ = handle.join();
                match result {
                    Ok(Err(error)) => Err(error),
                    _ => Err(SqliteWriterError::ChannelClosed),
                }
            }
        }
    }
    pub(crate) fn sender(&self) -> Result<&Sender<Job>, SqliteWriterError> {
        self.sender.as_ref().ok_or(SqliteWriterError::ChannelClosed)
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(handle) = self
            .join
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            let done = self
                .done
                .get_mut()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            join_after_completion(handle, |bound| done.recv_timeout(bound));
        }
    }
}
pub(crate) fn join_after_completion(
    handle: JoinHandle<()>,
    wait: impl FnOnce(Duration) -> Result<(), mpsc::RecvTimeoutError>,
) {
    match wait(SHUTDOWN_JOIN) {
        Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = handle.join();
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {}
    }
}
fn writer_thread_name(path: &Path) -> String {
    let base = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "db".into());
    format!("sqlite-writer:{base}")
}
impl fmt::Debug for Writer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Writer")
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_timeout_detaches_after_the_configured_bound() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (finished_tx, finished_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            started_tx.send(()).expect("started");
            release_rx.recv().expect("release");
            finished_tx.send(()).expect("finished");
        });
        started_rx.recv().expect("worker started");
        join_after_completion(handle, |bound| {
            assert_eq!(bound, SHUTDOWN_JOIN);
            Err(mpsc::RecvTimeoutError::Timeout)
        });
        release_tx.send(()).expect("worker detached");
        finished_rx.recv().expect("worker finished");
    }
}
