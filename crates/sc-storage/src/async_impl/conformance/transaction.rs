//! Real adapters call these functions with both conformance tables empty.
use crate::conformance::{
    Item, Pair,
    fixtures::{by, item},
};
use crate::{
    AtomicStorage, Filter, Storage, StorageError, StorageErrorKind, StorageQuery,
    StorageValue as V, TransactionMode as Mode, TransactionSpec,
};
use std::num::NonZeroU32;

fn pair() -> Pair {
    Pair {
        tenant: "tenant".into(),
        sequence: 1,
        payload: vec![0, 255],
    }
}
fn pair_key() -> [V; 2] {
    [V::Text("tenant".into()), V::Integer(1)]
}
fn producer_error() -> StorageError {
    StorageError::new(
        StorageErrorKind::Other,
        "CONFORMANCE.PRODUCER",
        "producer refused",
        false,
        "Correct the producer input.",
    )
}

/// REQ-STO-0003: two row types become visible together after commit.
/// # Errors
/// Returns unexpected adapter/codec errors.
pub async fn transaction_commits_two_row_types<S>(storage: &S) -> Result<(), StorageError>
where
    S: AtomicStorage + Storage<Item> + Storage<Pair>,
{
    assert!(Storage::<Item>::read_all(storage).await?.is_empty());
    assert!(Storage::<Pair>::read_all(storage).await?.is_empty());
    let spec = TransactionSpec::new("conformance commit", Mode::ReadWrite);
    storage
        .transaction(&spec, |tx| {
            Box::pin(async move {
                tx.write(&item(1, "committed", None)).await?;
                tx.write(&pair()).await
            })
        })
        .await?;
    assert_eq!(
        Storage::<Item>::read(storage, &[V::Integer(1)]).await?,
        Some(item(1, "committed", None))
    );
    assert_eq!(
        Storage::<Pair>::read(storage, &pair_key()).await?,
        Some(pair())
    );
    Ok(())
}

/// REQ-STO-0003: producer failure discards writes to both row types.
/// # Errors
/// Returns unexpected adapter/codec errors.
pub async fn transaction_rolls_back_producer_error<S>(storage: &S) -> Result<(), StorageError>
where
    S: AtomicStorage + Storage<Item> + Storage<Pair>,
{
    assert!(Storage::<Item>::read_all(storage).await?.is_empty());
    assert!(Storage::<Pair>::read_all(storage).await?.is_empty());
    let spec = TransactionSpec::new("conformance rollback", Mode::ReadWrite);
    let result: Result<(), StorageError> = storage
        .transaction(&spec, |tx| {
            Box::pin(async move {
                tx.write(&item(1, "discarded", None)).await?;
                tx.write(&pair()).await?;
                Err(producer_error())
            })
        })
        .await;
    assert_eq!(result.err().map(|e| e.code()), Some("CONFORMANCE.PRODUCER"));
    assert!(Storage::<Item>::read_all(storage).await?.is_empty());
    assert!(Storage::<Pair>::read_all(storage).await?.is_empty());
    Ok(())
}

/// Checks the outcome when a producer ignores a database constraint error.
///
/// # Errors
/// Returns unexpected adapter errors.
pub async fn transaction_ignored_statement_error<S>(
    storage: &S,
    aborts: bool,
) -> Result<(), StorageError>
where
    S: AtomicStorage + Storage<Item>,
{
    assert!(Storage::<Item>::read_all(storage).await?.is_empty());
    let spec = TransactionSpec::new("ignored statement error", Mode::ReadWrite);
    let result = storage
        .transaction(&spec, |tx| {
            Box::pin(async move {
                tx.write(&item(1, "first", None)).await?;
                let refused = tx.write(&item(-1, "violates check", None)).await;
                assert_eq!(
                    refused.err().map(|e| e.kind()),
                    Some(StorageErrorKind::Constraint)
                );
                Ok(())
            })
        })
        .await;
    if aborts {
        assert_eq!(
            result
                .err()
                .map(|e| crate::conformance::original_failure(&e).kind()),
            Some(StorageErrorKind::Constraint)
        );
        assert!(Storage::<Item>::read_all(storage).await?.is_empty());
    } else {
        result?;
        assert_eq!(
            Storage::<Item>::read(storage, &[V::Integer(1)]).await?,
            Some(item(1, "first", None))
        );
    }
    Ok(())
}

/// REQ-STO-0003/0012: CRUD, existing-key refusal and queries work before commit.
/// # Errors
/// Returns unexpected adapter/codec errors.
pub async fn transaction_handle_crud_and_queries<S>(storage: &S) -> Result<(), StorageError>
where
    S: AtomicStorage + Storage<Item> + Storage<Pair>,
{
    assert!(Storage::<Item>::read_all(storage).await?.is_empty());
    assert!(Storage::<Pair>::read_all(storage).await?.is_empty());
    let spec = TransactionSpec::new("conformance handle", Mode::ReadWrite);
    storage
        .transaction(&spec, |tx| {
            Box::pin(async move {
                let stored = item(1, "inside", Some(5));
                tx.insert(&stored).await?;
                assert_eq!(
                    tx.read::<Item>(&[V::Integer(1)]).await?,
                    Some(stored.clone())
                );
                let error = tx
                    .insert(&item(1, "duplicate", None))
                    .await
                    .err()
                    .map(|e| e.kind());
                assert_eq!(error, Some(StorageErrorKind::Constraint));
                assert_eq!(
                    tx.read::<Item>(&[V::Integer(1)]).await?,
                    Some(stored.clone())
                );
                tx.insert(&pair()).await?;
                assert_eq!(tx.read::<Pair>(&pair_key()).await?, Some(pair()));
                let filter = Filter::new(vec![])?;
                let matching = Filter::new(vec![crate::Condition::new::<Item>(
                    "label",
                    crate::FilterOperator::Eq,
                    vec![V::Text("inside".into())],
                )?])?;
                assert_eq!(
                    tx.read_where::<Item>(&matching, &by("label", true)?, NonZeroU32::MIN)
                        .await?,
                    std::slice::from_ref(&stored)
                );
                let excluded = Filter::new(vec![crate::Condition::new::<Item>(
                    "score",
                    crate::FilterOperator::Gt,
                    vec![V::Integer(5)],
                )?])?;
                assert!(
                    tx.read_where::<Item>(&excluded, &by("label", true)?, NonZeroU32::MIN)
                        .await?
                        .is_empty()
                );
                assert_eq!(tx.count::<Item>(&filter).await?, 1);
                assert_eq!(tx.count::<Pair>(&filter).await?, 1);
                assert_eq!(
                    tx.read_where::<Item>(&filter, &by("label", true)?, NonZeroU32::MIN)
                        .await?,
                    [stored]
                );
                Ok(())
            })
        })
        .await?;
    assert_eq!(
        Storage::<Item>::read(storage, &[V::Integer(1)]).await?,
        Some(item(1, "inside", Some(5)))
    );
    assert_eq!(Storage::<Pair>::read_all(storage).await?, [pair()]);
    Ok(())
}

fn assert_read_only<R>(result: Result<R, StorageError>) {
    let error = result.err().map(|e| {
        let original = crate::conformance::original_failure(&e);
        (original.code(), original.kind(), original.retryable())
    });
    assert_eq!(
        error,
        Some(("STO.READ_ONLY_TRANSACTION", StorageErrorKind::Other, false))
    );
}

/// REQ-STO-0003: read-only writes/inserts refuse while reads still work.
/// # Errors
/// Returns unexpected adapter/codec errors.
pub async fn read_only_transaction_refuses_mutations<S>(storage: &S) -> Result<(), StorageError>
where
    S: AtomicStorage + Storage<Item>,
{
    assert!(storage.read_all().await?.is_empty());
    storage.write(&item(1, "unchanged", None)).await?;
    let spec = TransactionSpec::new("conformance read only", Mode::ReadOnly);
    storage
        .transaction(&spec, |tx| {
            Box::pin(async move {
                assert_read_only(tx.write(&item(1, "changed", None)).await);
                assert_read_only(tx.insert(&item(2, "new", None)).await);
                assert_eq!(
                    tx.read::<Item>(&[V::Integer(1)]).await?,
                    Some(item(1, "unchanged", None))
                );
                Ok(())
            })
        })
        .await?;
    assert_eq!(storage.read_all().await?, [item(1, "unchanged", None)]);
    Ok(())
}

fn assert_send<T: Send>(value: T) -> T {
    value
}

/// REQ-STO-0003: a committed producer value is returned, its future is Send,
/// a borrowed producer compiles, and an Other error runs exactly once.
/// # Errors
/// Returns unexpected adapter errors.
pub async fn transaction_value_error_and_borrowed_producer<S: AtomicStorage>(
    storage: &S,
) -> Result<(), StorageError> {
    let input = String::from("committed value");
    let borrowed = &input;
    let spec = TransactionSpec::new("conformance return", Mode::ReadOnly);
    let value = assert_send(storage.transaction(&spec, |_| {
        let owned = borrowed.clone();
        Box::pin(async move { Ok(owned) })
    }))
    .await?;
    assert_eq!(value, input);
    let mut calls = 0;
    let result: Result<(), StorageError> = storage
        .transaction(&spec, |_| {
            calls += 1;
            Box::pin(async { Err(producer_error()) })
        })
        .await;
    assert_eq!(result.err().map(|e| e.code()), Some("CONFORMANCE.PRODUCER"));
    assert_eq!(calls, 1);
    Ok(())
}

/// A conflict reruns the producer and returns the value from its successful run.
pub async fn transaction_retries_conflict<S: AtomicStorage>(
    storage: &S,
) -> Result<(), StorageError> {
    let mut calls = 0;
    storage
        .transaction(
            &TransactionSpec::new("conformance conflict", Mode::ReadOnly),
            |_| {
                calls += 1;
                if calls == 1 {
                    Box::pin(async {
                        Err(StorageError::new(
                            StorageErrorKind::Conflict,
                            "CONFORMANCE.CONFLICT",
                            "controlled producer conflict",
                            true,
                            "Retry the transaction.",
                        ))
                    })
                } else {
                    Box::pin(async { Ok(()) })
                }
            },
        )
        .await?;
    assert_eq!(calls, 2);
    Ok(())
}

/// REQ-STO-0012: a transaction honors the same requested limit as a plain read.
/// # Errors
/// Returns unexpected adapter errors.
pub async fn transaction_read_where_honors_large_limit<S>(storage: &S) -> Result<(), StorageError>
where
    S: AtomicStorage + StorageQuery<Item>,
{
    const LIMIT: NonZeroU32 = NonZeroU32::MIN.saturating_add(1_002);
    assert!(storage.read_all().await?.is_empty());
    let written = storage
        .transaction(
            &TransactionSpec::new("conformance large limit", Mode::ReadWrite),
            |tx| {
                Box::pin(async move {
                    for id in 1..=1_005 {
                        tx.insert(&item(id, "row", None)).await?;
                    }
                    let rows = tx
                        .read_where::<Item>(&Filter::new(vec![])?, &by("id", false)?, LIMIT)
                        .await?;
                    assert_eq!(rows.len(), LIMIT.get() as usize);
                    assert_eq!(
                        rows.iter().map(|row| row.id).collect::<Vec<_>>(),
                        (1..=i64::from(LIMIT.get())).collect::<Vec<_>>()
                    );
                    Ok(rows)
                })
            },
        )
        .await?;
    let plain = storage
        .read_where(&Filter::new(vec![])?, &by("id", false)?, LIMIT)
        .await?;
    assert_eq!(written, plain);
    let read = storage
        .transaction(
            &TransactionSpec::new("conformance large read-only limit", Mode::ReadOnly),
            |tx| {
                Box::pin(async move {
                    tx.read_where::<Item>(&Filter::new(vec![])?, &by("id", false)?, LIMIT)
                        .await
                })
            },
        )
        .await?;
    assert_eq!(read, plain);
    Ok(())
}
