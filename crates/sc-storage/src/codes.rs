//! Engine-neutral storage error codes and classes.

use sc_lint_attributes::sc_lint as sc_record;

#[sc_record(record("REQ-STO-0004"))]
sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
    }
    pub enum StorageError;

    CONSTRAINT(detail) wire "STO.CONSTRAINT"
        => CONFLICT, Error, "constraint violated: {detail}",
           "Change the row so it satisfies the table's constraints.";
    TIMEOUT(detail) wire "STO.TIMEOUT"
        => UNAVAILABLE, Error, "storage wait timed out: {detail}",
           "Retry the operation later.";
    CLOSED(detail) wire "STO.CLOSED"
        => UNAVAILABLE, Error, "storage is closed: {detail}",
           "Open the store again before retrying.";
    STORE_UNAVAILABLE(detail) wire "STO.UNAVAILABLE"
        => UNAVAILABLE, Error, "storage is unavailable: {detail}",
           "Retry the operation later.";
    WRITE_CONFLICT(detail) wire "STO.CONFLICT"
        => CONFLICT, Error, "write conflict: {detail}",
           "Retry the whole operation.";
    SCHEMA_MISMATCH(detail) wire "STO.SCHEMA_MISMATCH"
        => INTERNAL, Error, "schema mismatch: {detail}",
           "Report the failure with its cause.";
    INVALID(detail) wire "STO.INVALID"
        => INVALID_INPUT, Error, "{detail}",
           "Correct the row description or input before retrying.";
    OTHER(detail) wire "STO.OTHER"
        => INTERNAL, Error, "{detail}",
           "Report the failure with its cause.";
}

impl StorageError<'_> {
    /// True for a write conflict and a pool timeout (D9).
    #[must_use]
    pub fn retryable(&self) -> bool {
        matches!(self, Self::WriteConflict { .. } | Self::Timeout { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fails() -> Result<(), sc_error::Error> {
        Err(StorageError::WriteConflict { detail: "row 7" })?;
        Ok(())
    }

    // REQ-STO-0004, REQ-STO-0113
    #[test]
    fn write_conflict_and_store_unavailable_compile_and_classify() {
        let err = fails().unwrap_err();
        assert_eq!(err.code(), WRITE_CONFLICT);
        assert_eq!(err.code().wire(), "STO.CONFLICT");
        assert_eq!(err.class(), CONFLICT);
        assert_eq!(
            StorageError::of(&err),
            Some(StorageError::WriteConflict { detail: "row 7" })
        );
        assert!(StorageError::of(&err).unwrap().retryable());

        let err = store_unavailable("down");
        assert_eq!(err.class(), UNAVAILABLE);
        assert_eq!(err.code().wire(), "STO.UNAVAILABLE");
        let variant = StorageError::of(&err).unwrap();
        assert_eq!(variant, StorageError::StoreUnavailable { detail: "down" });
        assert!(!variant.retryable());
    }

    // REQ-STO-0004
    #[test]
    fn catalog_lists_every_row_and_class() {
        assert_eq!(CATALOG.errors.len(), 8);
        assert_eq!(CATALOG.classes.len(), 4);
        assert!(ALL.contains(&WRITE_CONFLICT));
    }

    #[test]
    fn schema_mismatch_hint_matches_the_published_catalog() {
        let expected = format!(
            "- `{}` — {}",
            SCHEMA_MISMATCH.wire(),
            SCHEMA_MISMATCH.hint()
        );
        assert!(
            include_str!("../../../docs/errors/sc-storage.md")
                .lines()
                .any(|line| line == expected),
            "published schema mismatch hint must match the wire hint"
        );
    }
}

#[cfg(test)]
#[path = "../../../docs/errors/catalog.rs"]
mod catalog_docs;
