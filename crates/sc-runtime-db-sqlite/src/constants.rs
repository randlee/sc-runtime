//! SQLite statement-error vocabulary retained for the generic operations.
pub(crate) const CODE_SQLITE: &str = "DBSQ.SQLITE";
pub(crate) const RECOVERY_SQLITE: &str =
    "Read the SQLite code and the source error. This crate does not retry the statement.";

pub(crate) const CODE_OPEN: &str = "DBSQ.OPEN";
pub(crate) const CODE_CHANNEL_CLOSED: &str = "DBSQ.CHANNEL_CLOSED";
pub(crate) const CODE_QUEUE_FULL: &str = "DBSQ.QUEUE_FULL";
pub(crate) const CODE_DEADLINE_EXCEEDED: &str = "DBSQ.DEADLINE_EXCEEDED";
