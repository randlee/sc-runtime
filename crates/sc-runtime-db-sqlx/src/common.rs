use sc_storage::{Filter, StorageError as E, StorageErrorKind as K, StorageRow, StorageValue as V};
pub(crate) fn invalid(message: impl Into<String>) -> E {
    E::new(
        K::Other,
        "STO.INVALID",
        message,
        false,
        "Correct the row or query.",
    )
}
pub(crate) fn row_type<T: StorageRow>() -> Result<(), E> {
    let unique = |xs: &[&str]| xs.iter().enumerate().all(|(i, x)| !xs[..i].contains(x));
    if T::TABLE.is_empty()
        || T::KEY_COLUMNS.is_empty()
        || !unique(T::COLUMNS)
        || !unique(T::KEY_COLUMNS)
        || T::KEY_COLUMNS.iter().any(|k| !T::COLUMNS.contains(k))
        || (T::GENERATED_KEY && T::KEY_COLUMNS.len() != 1)
    {
        return Err(invalid("invalid row description"));
    }
    Ok(())
}
pub(crate) fn values<T: StorageRow>(row: &T) -> Result<Vec<V>, E> {
    row_type::<T>()?;
    let v = row.encode()?;
    if v.len() != T::COLUMNS.len() {
        return Err(invalid("encoded row width"));
    }
    v.iter().try_for_each(V::validate)?;
    Ok(v)
}
pub(crate) fn key_values<T: StorageRow>(values: &[V]) -> Vec<V> {
    T::KEY_COLUMNS
        .iter()
        .map(|key| values[T::COLUMNS.iter().position(|col| col == key).unwrap()].clone())
        .collect()
}
pub(crate) fn key_filter<T: StorageRow>(keys: &[V]) -> Result<Filter, E> {
    row_type::<T>()?;
    if keys.len() != T::KEY_COLUMNS.len() {
        return Err(invalid("key width"));
    }
    let mut f = Filter::all();
    for (c, v) in T::KEY_COLUMNS.iter().zip(keys) {
        v.validate()?;
        f = f.eq(c, v.clone())
    }
    Ok(f)
}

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
