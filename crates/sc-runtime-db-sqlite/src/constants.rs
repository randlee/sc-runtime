//! SQLite error vocabulary retained for the c4d15d0 generic operations.

pub(crate) const CODE_OPEN: &str = "DBSQ.OPEN";

pub(crate) const CODE_CHANNEL_CLOSED: &str = "DBSQ.CHANNEL_CLOSED";

pub(crate) const CODE_QUEUE_FULL: &str = "DBSQ.QUEUE_FULL";

pub(crate) const CODE_DEADLINE_EXCEEDED: &str = "DBSQ.DEADLINE_EXCEEDED";

pub(crate) const CODE_SQLITE: &str = "DBSQ.SQLITE";

pub(crate) const CODE_COMMIT: &str = "DBSQ.COMMIT";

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
