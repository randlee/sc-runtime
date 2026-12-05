//! SQLite statement-error vocabulary retained for the generic operations.
pub(crate) const CODE_SQLITE: &str = "DBSQ.SQLITE";
pub(crate) const RECOVERY_SQLITE: &str =
    "Read the SQLite code and the source error. This crate does not retry the statement.";
