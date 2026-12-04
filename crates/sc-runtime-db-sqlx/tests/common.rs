use sc_storage::{
    AtomicStorage, Condition, Filter, FilterOperator, Order, Storage, TransactionMode,
    TransactionSpec,
};
use sc_storage::{StorageError, StorageErrorKind, StorageRow, StorageValue as V};

#[derive(Clone, Debug, PartialEq)]
pub struct NullableComposite {
    id: i64,
    payload: String,
}

impl StorageRow for NullableComposite {
    const TABLE: &'static str = "nullable_composite_probe";
    const COLUMNS: &'static [&'static str] = &["nullable_id", "id", "payload"];
    const KEY_COLUMNS: &'static [&'static str] = &["nullable_id", "id"];

    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![
            V::Null,
            V::Integer(self.id),
            V::Text(self.payload.clone()),
        ])
    }

    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 3]>::try_from(values) {
            Ok([V::Null, V::Integer(id), V::Text(payload)]) => Ok(Self { id, payload }),
            _ => Err(StorageError::new(
                StorageErrorKind::Other,
                "TEST.DECODE",
                "invalid nullable composite row",
                false,
                "Inspect the composite key test fixture.",
            )),
        }
    }
}

pub async fn composite_nullable_key_preserves_full_identity<D>(db: &D) -> Result<(), StorageError>
where
    D: AtomicStorage + Storage<NullableComposite>,
{
    let key = [V::Null, V::Integer(1)];
    let neighbour_key = [V::Null, V::Integer(2)];
    let first = NullableComposite {
        id: 1,
        payload: "first".into(),
    };
    let neighbour = NullableComposite {
        id: 2,
        payload: "kept".into(),
    };
    assert!(db.read_all().await?.is_empty());
    db.transaction(
        &TransactionSpec::new("nullable_composite_insert", TransactionMode::ReadWrite),
        |tx| {
            let first = first.clone();
            let neighbour = neighbour.clone();
            let key = key.clone();
            let neighbour_key = neighbour_key.clone();
            Box::pin(async move {
                tx.insert(&first).await?;
                tx.insert(&neighbour).await?;
                assert_eq!(
                    tx.read::<NullableComposite>(&neighbour_key).await?,
                    Some(neighbour.clone())
                );
                let duplicate = NullableComposite {
                    id: 1,
                    payload: "duplicate".into(),
                };
                let error = tx
                    .insert(&duplicate)
                    .await
                    .expect_err("duplicate full key is refused");
                assert_eq!(error.kind(), StorageErrorKind::Constraint);
                assert_eq!(tx.read::<NullableComposite>(&key).await?, Some(first));
                assert_eq!(
                    tx.read::<NullableComposite>(&neighbour_key).await?,
                    Some(neighbour)
                );
                Ok(())
            })
        },
    )
    .await?;
    assert_eq!(db.read_all().await?.len(), 2);
    assert_eq!(db.read(&key).await?, Some(first));
    assert_eq!(db.read(&neighbour_key).await?, Some(neighbour.clone()));

    let replacement = NullableComposite {
        id: 1,
        payload: "replacement".into(),
    };
    db.write(&replacement).await?;
    assert_eq!(db.read_all().await?.len(), 2);
    assert_eq!(db.read(&key).await?, Some(replacement));
    assert_eq!(db.read(&neighbour_key).await?, Some(neighbour.clone()));

    assert!(db.delete(&key).await?);
    assert_eq!(db.read(&key).await?, None);
    assert_eq!(db.read(&neighbour_key).await?, Some(neighbour.clone()));
    assert!(!db.delete(&key).await?);
    assert_eq!(db.read_all().await?, [neighbour]);
    Ok(())
}

#[derive(Debug)]
pub struct SchemaRow<const MISSING_TABLE: bool>;

const MISSING_COLUMNS: &[&str] = &["id", "label", "score", "ratio", "absent"];

impl<const MISSING_TABLE: bool> StorageRow for SchemaRow<MISSING_TABLE> {
    const TABLE: &'static str = if MISSING_TABLE {
        "conformance_missing_table"
    } else {
        "conformance_items"
    };
    const COLUMNS: &'static [&'static str] = if MISSING_TABLE {
        &["id"]
    } else {
        MISSING_COLUMNS
    };
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![V::Integer(1); Self::COLUMNS.len()])
    }

    fn decode(_: Vec<V>) -> Result<Self, StorageError> {
        Err(StorageError::new(
            StorageErrorKind::Other,
            "STO.INVALID_VALUE",
            "unused conformance decoder",
            false,
            "",
        ))
    }
}

#[derive(Debug)]
pub struct InvalidRow;

impl StorageRow for InvalidRow {
    const TABLE: &'static str = "conformance_items";
    const COLUMNS: &'static [&'static str] = &["id"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(Vec::new())
    }

    fn decode(_: Vec<V>) -> Result<Self, StorageError> {
        Err(StorageError::new(
            StorageErrorKind::Other,
            "STO.INVALID_VALUE",
            "invalid row is used only to test write validation",
            false,
            "",
        ))
    }
}

pub async fn invalid_calls_precede_pool_acquisition<D>(db: D)
where
    D: AtomicStorage
        + Storage<sc_storage::conformance::Item>
        + Storage<InvalidRow>
        + Clone
        + Send
        + Sync
        + 'static,
{
    let holder_db = db.clone();
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let spec = TransactionSpec::new("hold_single_pool_connection", TransactionMode::ReadOnly);
    let holder = tokio::spawn(async move {
        let mut entered_tx = Some(entered_tx);
        let mut release_rx = Some(release_rx);
        holder_db
            .transaction(&spec, move |_transaction| {
                let entered_tx = entered_tx.take().expect("producer runs once");
                let release_rx = release_rx.take().expect("producer runs once");
                Box::pin(async move {
                    let _ = entered_tx.send(());
                    let _ = release_rx.await;
                    Ok(())
                })
            })
            .await
            .expect("held transaction completes")
    });
    entered_rx.await.expect("transaction holds pool connection");

    use sc_storage::conformance::Item;
    let filter = Filter::new(vec![
        Condition::new::<SchemaRow<false>>("absent", FilterOperator::Eq, vec![V::Integer(1)])
            .expect("condition is valid for its source row"),
    ])
    .expect("single-value filter is valid");
    let order = Order::new::<Item>("id", false).expect("item id is a valid order column");
    let read_error = Storage::<Item>::read(&db, &[])
        .await
        .expect_err("empty key is invalid");
    let write_error = Storage::<InvalidRow>::write(&db, &InvalidRow)
        .await
        .expect_err("row encoding has the wrong number of values");
    let filter_error =
        Storage::<Item>::read_where(&db, &filter, &order, std::num::NonZeroU32::new(1).unwrap())
            .await
            .expect_err("filter column is absent from Item");

    assert!(
        !holder.is_finished(),
        "pool-holding transaction remains parked until errors are collected"
    );
    let _ = release_tx.send(());
    holder.await.expect("holder task joins");

    let actual = [read_error, write_error, filter_error]
        .map(|error| (error.kind(), error.code().to_owned()));
    assert_eq!(
        actual,
        [
            (StorageErrorKind::Other, "STO.KEY_MISMATCH".to_owned()),
            (StorageErrorKind::Other, "STO.INVALID_VALUE".to_owned()),
            (StorageErrorKind::Other, "STO.UNKNOWN_COLUMN".to_owned()),
        ]
    );
}

pub fn start_null_key_writers<D>(
    db: D,
    attempts: std::sync::Arc<std::sync::atomic::AtomicUsize>,
) -> Vec<tokio::task::JoinHandle<Result<(), StorageError>>>
where
    D: AtomicStorage
        + Storage<sc_storage::conformance::NullableWrite>
        + Clone
        + Send
        + Sync
        + 'static,
{
    use sc_storage::conformance::NullableWrite;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let mut tasks = Vec::new();
    for payload in ["first", "second"] {
        let db = db.clone();
        let barrier = Arc::clone(&barrier);
        let attempts = Arc::clone(&attempts);
        tasks.push(tokio::spawn(async move {
            let first = AtomicBool::new(true);
            let spec = TransactionSpec::new("concurrent_nullable", TransactionMode::ReadWrite);
            db.transaction(&spec, |tx| {
                attempts.fetch_add(1, Ordering::SeqCst);
                let wait = first.swap(false, Ordering::SeqCst);
                let barrier = Arc::clone(&barrier);
                Box::pin(async move {
                    let _ = tx.read::<NullableWrite>(&[V::Null]).await?;
                    if wait {
                        barrier.wait().await;
                    }
                    tx.write(&NullableWrite {
                        payload: payload.into(),
                    })
                    .await
                })
            })
            .await
        }));
    }
    tasks
}

pub async fn finish_null_key_writers<D: Storage<sc_storage::conformance::NullableWrite>>(
    db: &D,
    tasks: Vec<tokio::task::JoinHandle<Result<(), StorageError>>>,
) {
    use sc_storage::conformance::NullableWrite;
    for task in tasks {
        task.await.unwrap().unwrap();
    }
    let rows = Storage::<NullableWrite>::read_all(db).await.unwrap();
    assert_eq!(rows.len(), 1, "one NULL key after both writers");
    assert!(["first", "second"].contains(&rows[0].payload.as_str()));
}

pub fn start_one_null_writer<D>(db: D) -> tokio::task::JoinHandle<Result<(), StorageError>>
where
    D: AtomicStorage + Send + Sync + 'static,
{
    tokio::spawn(async move {
        let spec = TransactionSpec::new("killed_nullable_writer", TransactionMode::ReadWrite);
        db.transaction(&spec, |tx| {
            Box::pin(async move {
                tx.write(&sc_storage::conformance::NullableWrite {
                    payload: "new".into(),
                })
                .await
            })
        })
        .await
    })
}

#[derive(Debug)]
pub struct UnsupportedRow;
impl StorageRow for UnsupportedRow {
    const TABLE: &'static str = "unsupported_probe";
    const COLUMNS: &'static [&'static str] = &["id", "value"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![V::Integer(1), V::Null])
    }
    fn decode(_: Vec<V>) -> Result<Self, StorageError> {
        Err(StorageError::new(
            StorageErrorKind::Other,
            "TEST.DECODE",
            "decoder should not be reached",
            false,
            "Inspect test.",
        ))
    }
}
