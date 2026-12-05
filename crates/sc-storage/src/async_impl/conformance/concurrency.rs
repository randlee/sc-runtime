//! Adapter tests supply controlled signals; the suite uses no clock or runtime.
use crate::conformance::{Item, fixtures::item};
use crate::{
    AtomicStorage, Storage, StorageError, StorageErrorKind, StorageValue as V, TransactionMode,
    TransactionSpec,
};
use std::{
    future::{Future, poll_fn},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::Poll,
};

async fn both<A: Future, B: Future>(a: A, b: B) -> (A::Output, B::Output) {
    let mut a = std::pin::pin!(a);
    let mut b = std::pin::pin!(b);
    let (mut left, mut right) = (None, None);
    poll_fn(|cx| {
        if left.is_none()
            && let Poll::Ready(value) = a.as_mut().poll(cx)
        {
            left = Some(value);
        }
        if right.is_none()
            && let Poll::Ready(value) = b.as_mut().poll(cx)
        {
            right = Some(value);
        }
        match (left.take(), right.take()) {
            (Some(a), Some(b)) => Poll::Ready((a, b)),
            (a, b) => {
                left = a;
                right = b;
                Poll::Pending
            }
        }
    })
    .await
}

/// REQ-STO-0004: a real engine refuses a write violating the suite key check.
/// # Errors
/// Returns unexpected setup/read failures.
pub async fn constraint_failure_is_typed<S>(storage: &S, code: &str) -> Result<(), StorageError>
where
    S: AtomicStorage + Storage<Item>,
{
    let error = storage
        .write(&item(-1, "constraint failure", None))
        .await
        .expect_err("engine must refuse the negative key");
    assert_constraint_failure(&error, code);
    assert!(storage.read_all().await?.is_empty());
    Ok(())
}

/// Checks the engine-neutral constraint contract, including retained source.
/// Adapter tests can additionally downcast that source to their native error.
pub fn assert_constraint_failure(error: &StorageError, code: &str) {
    assert_eq!(error.kind(), StorageErrorKind::Constraint);
    assert_eq!(error.code(), code);
    assert!(!error.retryable());
    assert!(std::error::Error::source(error).is_some());
}

/// REQ-STO-0004: an operation waits until the adapter's controlled expiry.
/// `expire` advances the injected clock after the adapter's parked signal resolves.
pub async fn deadline_failure_is_typed<F, T, P, H, E>(
    operation: F,
    parked: P,
    hang_guard: H,
    expire: E,
    code: &str,
    retryable: bool,
) where
    F: Future<Output = Result<T, StorageError>>,
    P: Future<Output = ()>,
    H: Future<Output = ()>,
    E: Future<Output = ()>,
{
    let mut operation = std::pin::pin!(operation);
    poll_fn(|cx| {
        assert!(
            operation.as_mut().poll(cx).is_pending(),
            "operation must wait behind the held resource"
        );
        Poll::Ready(())
    })
    .await;
    let mut parked = std::pin::pin!(parked);
    let mut hang_guard = std::pin::pin!(hang_guard);
    poll_fn(|cx| {
        if parked.as_mut().poll(cx).is_ready() {
            return Poll::Ready(());
        }
        assert!(
            hang_guard.as_mut().poll(cx).is_pending(),
            "hang guard fired before operation reached the parked signal"
        );
        assert!(
            operation.as_mut().poll(cx).is_pending(),
            "operation completed before reaching the parked signal"
        );
        Poll::Pending
    })
    .await;
    expire.await;
    let error = match operation.await {
        Err(error) => error,
        Ok(_) => panic!("held operation must expire"),
    };
    assert_eq!(error.kind(), StorageErrorKind::Timeout);
    assert_eq!(error.code(), code);
    assert_eq!(error.retryable(), retryable);
}

/// REQ-STO-0003: two overlapping counter producers retry with fresh futures.
/// On first runs, `after_reads` holds both after their reads, before either write.
/// # Errors
/// Returns unexpected adapter errors.
pub async fn server_transactions_retry_with_fresh_producers<S, W, E>(
    storage: &S,
    after_reads: W,
) -> Result<(), StorageError>
where
    S: AtomicStorage + Storage<Item>,
    W: Fn() -> E + Send + Sync + 'static,
    E: Future<Output = ()> + Send + 'static,
{
    storage.write(&item(1, "counter", Some(0))).await?;
    let attempts = Arc::new(AtomicUsize::new(0));
    let after_reads = Arc::new(after_reads);
    let run = || {
        let attempts = Arc::clone(&attempts);
        let after_reads = Arc::clone(&after_reads);
        async move {
            let mut first = true;
            storage
                .transaction(
                    &TransactionSpec::new("conformance retry", TransactionMode::ReadWrite),
                    |tx| {
                        let wait = first;
                        first = false;
                        let attempts = Arc::clone(&attempts);
                        let after_reads = Arc::clone(&after_reads);
                        Box::pin(async move {
                            attempts.fetch_add(1, Ordering::SeqCst);
                            let mut row = tx
                                .read::<Item>(&[V::Integer(1)])
                                .await?
                                .expect("counter exists");
                            if wait {
                                after_reads().await;
                            }
                            row.score = Some(row.score.unwrap() + 1);
                            tx.write(&row).await
                        })
                    },
                )
                .await
        }
    };
    let (a, b) = both(run(), run()).await;
    a?;
    b?;
    assert_eq!(
        Storage::<Item>::read(storage, &[V::Integer(1)])
            .await?
            .unwrap()
            .score,
        Some(2)
    );
    assert!(attempts.load(Ordering::SeqCst) >= 3);
    Ok(())
}

/// REQ-STO-0003: serializable A/B write skew leaves exactly one row.
/// Each first run signals and waits through `after_reads` after reading both keys.
/// # Errors
/// Returns unexpected adapter errors.
pub async fn server_transactions_prevent_write_skew<S, W, E>(
    storage: &S,
    after_reads: W,
) -> Result<(), StorageError>
where
    S: AtomicStorage + Storage<Item>,
    W: Fn() -> E + Send + Sync + 'static,
    E: Future<Output = ()> + Send + 'static,
{
    assert!(storage.read_all().await?.is_empty());
    let after_reads = Arc::new(after_reads);
    let run = |own, other| {
        let after_reads = Arc::clone(&after_reads);
        async move {
            let mut first = true;
            storage
                .transaction(
                    &TransactionSpec::new("conformance write skew", TransactionMode::ReadWrite),
                    |tx| {
                        let wait = first;
                        first = false;
                        let after_reads = Arc::clone(&after_reads);
                        Box::pin(async move {
                            let a = tx.read::<Item>(&[V::Integer(1)]).await?;
                            let b = tx.read::<Item>(&[V::Integer(2)]).await?;
                            if wait {
                                assert!(a.is_none() && b.is_none());
                                after_reads().await;
                            }
                            if (other == 1 && a.is_none()) || (other == 2 && b.is_none()) {
                                tx.insert(&item(own, "inserted", None)).await?;
                            }
                            Ok(())
                        })
                    },
                )
                .await
        }
    };
    let (a, b) = both(run(1, 2), run(2, 1)).await;
    a?;
    b?;
    let rows = storage.read_all().await?;
    assert_eq!(rows.len(), 1);
    assert!([1, 2].contains(&rows[0].id));
    Ok(())
}

/// Checks the adapter's configured retry bound on controlled Conflict failures.
pub async fn conflicts_exhaust_the_retry_bound<S: AtomicStorage>(storage: &S, attempts: usize) {
    let mut calls = 0;
    let result = storage
        .transaction(
            &TransactionSpec::new("conformance exhausted retries", TransactionMode::ReadWrite),
            |_| {
                calls += 1;
                Box::pin(async {
                    Err::<(), _>(StorageError::new(
                        StorageErrorKind::Conflict,
                        "CONFORMANCE.CONFLICT",
                        "controlled producer conflict",
                        true,
                        "Retry.",
                    ))
                })
            },
        )
        .await;
    assert_eq!(calls, attempts);
    assert_eq!(result.unwrap_err().kind(), StorageErrorKind::Conflict);
}

/// REQ-STO-0003 SQLite schedule: first holds after both reads; second times out.
/// Adapter-owned signals bound the waits and release the first after refusal.
/// # Errors
/// Returns unexpected adapter errors.
pub async fn serialized_transaction_times_out_behind_first<S, T, A, R, I, L>(
    first_storage: &S,
    shortened_storage: &T,
    after_reads: A,
    released: R,
    entered: I,
    release: L,
) -> Result<(), StorageError>
where
    S: AtomicStorage + Storage<Item>,
    T: AtomicStorage + Storage<Item>,
    A: FnOnce() + Send + 'static,
    R: Future<Output = ()> + Send + 'static,
    I: Future<Output = ()>,
    L: FnOnce(),
{
    let spec = TransactionSpec::new("conformance held writer", TransactionMode::ReadWrite);
    let mut gate = Some((after_reads, released));
    let first = first_storage.transaction(&spec, move |tx| {
        let (signal, released) = gate.take().expect("serialized producer runs once");
        Box::pin(async move {
            assert!(tx.read::<Item>(&[V::Integer(1)]).await?.is_none());
            assert!(tx.read::<Item>(&[V::Integer(2)]).await?.is_none());
            signal();
            released.await;
            tx.insert(&item(1, "first", None)).await
        })
    });
    let control = async {
        entered.await;
        let called = AtomicUsize::new(0);
        let second = shortened_storage
            .transaction(&spec, |tx| {
                called.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move {
                    let a = tx.read::<Item>(&[V::Integer(1)]).await?;
                    let _b = tx.read::<Item>(&[V::Integer(2)]).await?;
                    if a.is_none() {
                        tx.insert(&item(2, "second", None)).await?;
                    }
                    Ok(())
                })
            })
            .await;
        assert_eq!(second.unwrap_err().kind(), StorageErrorKind::Timeout);
        assert_eq!(called.load(Ordering::SeqCst), 0);
        release();
    };
    let (result, ()) = both(first, control).await;
    result?;
    assert_eq!(
        Storage::<Item>::read_all(first_storage).await?,
        [item(1, "first", None)]
    );
    Ok(())
}
