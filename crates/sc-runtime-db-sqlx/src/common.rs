use sc_storage::{StorageError as E, StorageErrorKind as K};
pub(crate) fn driver(e: sqlx::Error, conflicts: &[&str]) -> E {
    let code = e
        .as_database_error()
        .and_then(|e| e.code())
        .map(|c| c.into_owned());
    let conflict = code.as_deref().is_some_and(|c| conflicts.contains(&c));
    let kind = if conflict {
        K::Conflict
    } else if e.as_database_error().is_some_and(|e| {
        e.is_unique_violation() || e.is_foreign_key_violation() || e.is_check_violation()
    }) {
        K::Constraint
    } else if matches!(
        e,
        sqlx::Error::PoolClosed | sqlx::Error::PoolTimedOut | sqlx::Error::Io(_)
    ) {
        K::Unavailable
    } else {
        K::Other
    };
    E::new(
        kind,
        "STO.SQLX",
        e.to_string(),
        conflict || matches!(e, sqlx::Error::PoolTimedOut),
        "Inspect the database failure.",
    )
    .with_source(e)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pool_timeout_is_retryable() {
        let error = super::driver(sqlx::Error::PoolTimedOut, &[]);
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::Unavailable);
        assert!(error.retryable());
    }
}
