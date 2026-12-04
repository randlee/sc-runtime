//! SQLite writer constants.

use std::time::Duration;

/// Default capacity of the single Tokio writer channel.
pub const CHANNEL_CAPACITY: usize = 256;

/// Drain budget. The writer calls `yield_now` inside this window. It does not sleep.
pub const BATCH_TIME_BUDGET: std::time::Duration = std::time::Duration::from_millis(1);

/// Independent budget for admission and then the write reply.
pub const WRITE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

/// Total budget for plain-read admission and its reply.
pub(crate) const READ_DEADLINE: Duration = Duration::from_secs(10);

/// How long dropping the last handle waits for the writer thread.
pub const SHUTDOWN_JOIN: std::time::Duration = std::time::Duration::from_secs(5);

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const CODE_OPEN: &str = "DBSQ.OPEN";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const CODE_CHANNEL_CLOSED: &str = "DBSQ.CHANNEL_CLOSED";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const CODE_QUEUE_FULL: &str = "DBSQ.QUEUE_FULL";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const CODE_DEADLINE_EXCEEDED: &str = "DBSQ.DEADLINE_EXCEEDED";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const CODE_SQLITE: &str = "DBSQ.SQLITE";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const CODE_COMMIT: &str = "DBSQ.COMMIT";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const RECOVERY_OPEN: &str =
    "Create the parent directory if it is missing, then open the database again.";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const RECOVERY_CHANNEL_CLOSED: &str =
    "Reopen the database with SqliteWriter::open. The writer thread has exited.";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const RECOVERY_QUEUE_FULL: &str = "Retry the call. The job was not accepted.";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const RECOVERY_DEADLINE_EXCEEDED: &str = "Do not retry a non-idempotent write until you check the database. The job was accepted and may already be committed.";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const RECOVERY_SQLITE: &str =
    "Read the SQLite code and the source error. This crate does not retry the statement.";

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) const RECOVERY_COMMIT: &str =
    "Read the SQLite code and the source error. The commit did not succeed.";

/// Default native lock wait, configurable through SqliteOpenOptions.
pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Writer-only page-cache budget, matching atm-core's 32 MiB cache.
pub(crate) const WRITER_CACHE_KIB: i64 = 32 * 1024;

#[cfg(all(test, any(feature = "async", feature = "blocking")))]
pub(crate) const FAILURE_GUARD: Duration = Duration::from_secs(1800);

/// Failure-only bound for test handoffs; never used as an operation deadline.
#[cfg(all(test, any(feature = "async", feature = "blocking")))]
pub(crate) const HANDOFF_GUARD: Duration = Duration::from_secs(60);

/// A dropped sender releases a test hold; a timeout means the handoff failed.
#[cfg(all(test, any(feature = "async", feature = "blocking")))]
pub(crate) fn await_test_release<T>(receiver: &std::sync::mpsc::Receiver<T>, what: &str) {
    assert!(
        !matches!(
            receiver.recv_timeout(HANDOFF_GUARD),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ),
        "timed out waiting for {what}"
    );
}

/// Joins a test-owned thread with a failure-only bound.
#[cfg(all(test, feature = "blocking"))]
pub(crate) fn join_test_thread<T: Send + 'static>(
    thread: std::thread::JoinHandle<T>,
    what: &str,
) -> std::thread::Result<T> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = sender.send(thread.join());
    });
    receiver
        .recv_timeout(HANDOFF_GUARD)
        .unwrap_or_else(|error| panic!("timed out waiting for {what}: {error}"))
}
