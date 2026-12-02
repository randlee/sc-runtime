//! SQLite writer constants.

use std::time::Duration;

/// Matches the measured atm-core queue. Callers block in the reply wait, not in a second queue.
pub const CHANNEL_CAPACITY: usize = 256;

/// Drain budget. The writer calls `yield_now` inside this window. It does not sleep.
pub const BATCH_TIME_BUDGET: std::time::Duration = std::time::Duration::from_millis(1);

/// How long `execute` and `transaction` wait for a reply after the call starts.
pub const WRITE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

/// How long dropping the last handle waits for the writer thread.
pub const SHUTDOWN_JOIN: std::time::Duration = std::time::Duration::from_secs(5);

pub(crate) const CODE_OPEN: &str = "DBSQ.OPEN";

pub(crate) const CODE_CHANNEL_CLOSED: &str = "DBSQ.CHANNEL_CLOSED";

pub(crate) const CODE_QUEUE_FULL: &str = "DBSQ.QUEUE_FULL";

pub(crate) const CODE_DEADLINE_EXCEEDED: &str = "DBSQ.DEADLINE_EXCEEDED";

pub(crate) const CODE_SQLITE: &str = "DBSQ.SQLITE";

pub(crate) const CODE_COMMIT: &str = "DBSQ.COMMIT";

pub(crate) const CODE_REPLY_TYPE_MISMATCH: &str = "DBSQ.REPLY_TYPE_MISMATCH";

pub(crate) const RECOVERY_OPEN: &str =
    "Create the parent directory if it is missing, then open the database again.";

pub(crate) const RECOVERY_CHANNEL_CLOSED: &str =
    "Reopen the database with SqliteWriter::open. The writer thread has exited.";

pub(crate) const RECOVERY_QUEUE_FULL: &str = "Retry the call. The job was not accepted.";

pub(crate) const RECOVERY_DEADLINE_EXCEEDED: &str = "Do not retry a non-idempotent write until you check the database. The job was accepted and may already be committed.";

pub(crate) const RECOVERY_SQLITE: &str =
    "Read the SQLite code and the source error. This crate does not retry the statement.";

pub(crate) const RECOVERY_COMMIT: &str =
    "Read the SQLite code and the source error. The commit did not succeed.";

pub(crate) const RECOVERY_REPLY_TYPE_MISMATCH: &str = "Do not retry a non-idempotent write until you check the database. The transaction reply was not the type the body returned.";

/// Fixed `busy_timeout`. `open` takes no options, so this stays a crate constant.
pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

#[cfg(test)]
pub(crate) const FAILURE_GUARD: Duration = Duration::from_secs(1800);
