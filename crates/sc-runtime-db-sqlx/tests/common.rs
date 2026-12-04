use sc_storage::{
    AtomicStorage, Condition, Filter, FilterOperator, Order, Storage, TransactionMode,
    TransactionSpec,
};
use sc_storage::{StorageError, StorageErrorKind, StorageRow, StorageValue as V};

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
