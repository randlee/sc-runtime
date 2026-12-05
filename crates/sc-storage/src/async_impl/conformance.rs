//! Async functions of the conformance suite, written against `Storage<T>` alone.
mod concurrency;
mod transaction;
pub use concurrency::*;
pub use transaction::*;

use crate::conformance::fixtures::{
    ALL, NOT_EMPTY, THREE, by, ids, item, operator_cases, row_count, score_is, scored,
};
use crate::conformance::{Item, Pair};
use crate::{
    Condition, Filter, FilterOperator as Op, Order, Storage, StorageError, StorageErrorKind,
    StorageQuery, StorageRow, StorageValue as V,
};

fn pair(tenant: &str, sequence: i64, payload: &[u8]) -> Pair {
    Pair {
        tenant: tenant.into(),
        sequence,
        payload: payload.into(),
    }
}

fn pair_key(tenant: &str, sequence: i64) -> [V; 2] {
    [V::Text(tenant.into()), V::Integer(sequence)]
}

fn assert_unknown_column<T>(result: Result<T, StorageError>) {
    let refusal = result
        .err()
        .map(|error| (error.code(), error.kind(), error.retryable()));
    let expected = ("STO.UNKNOWN_COLUMN", StorageErrorKind::Other, false);
    assert_eq!(refusal, Some(expected));
}

async fn fill<R: StorageRow, S: Storage<R>>(storage: &S, rows: &[R]) -> Result<(), StorageError> {
    assert!(storage.read_all().await?.is_empty(), "{NOT_EMPTY}");
    for row in rows {
        storage.write(row).await?;
    }
    Ok(())
}

/// REQ-STO-0001: writes a row, reads it by key, reads a missing key, writes
/// the same key again and reads all rows.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn write_read_replace_read_all<S: Storage<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    let first = item(1, "first", Some(10));
    fill(storage, std::slice::from_ref(&first)).await?;
    assert_eq!(storage.read(&[V::Integer(1)]).await?, Some(first.clone()));
    assert_eq!(storage.read(&[V::Integer(2)]).await?, None);
    let replaced = Item {
        label: "replaced".into(),
        score: None,
        ratio: 1.5,
        ..first
    };
    storage.write(&replaced).await?;
    assert_eq!(storage.read_all().await?, std::slice::from_ref(&replaced));
    let second = item(2, "second", Some(20));
    storage.write(&second).await?;
    let mut all = storage.read_all().await?;
    all.sort_by_key(|row| row.id);
    assert_eq!(all, [replaced, second]);
    Ok(())
}

/// REQ-STO-0001 for a two-column key: the same steps, and a row that differs
/// in one key column is a second stored row.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn two_column_key_write_read_replace_read_all<S: Storage<Pair>>(
    storage: &S,
) -> Result<(), StorageError> {
    fill(storage, &[pair("north", 1, b"first")]).await?;
    let stored = storage.read(&pair_key("north", 1)).await?;
    assert_eq!(stored, Some(pair("north", 1, b"first")));
    assert_eq!(storage.read(&pair_key("north", 2)).await?, None);
    assert_eq!(storage.read(&pair_key("south", 1)).await?, None);
    storage.write(&pair("north", 1, b"replaced")).await?;
    assert_eq!(storage.read_all().await?, [pair("north", 1, b"replaced")]);
    storage.write(&pair("north", 2, b"second")).await?;
    storage.write(&pair("south", 1, b"third")).await?;
    let mut all = storage.read_all().await?;
    all.sort_by(|a, b| (&a.tenant, a.sequence).cmp(&(&b.tenant, b.sequence)));
    let expected = [
        pair("north", 1, b"replaced"),
        pair("north", 2, b"second"),
        pair("south", 1, b"third"),
    ];
    assert_eq!(all, expected);
    Ok(())
}

/// REQ-STO-0002: stores a text value that contains quote characters and reads
/// the same value back.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn text_with_quote_round_trips<S: Storage<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    let quoted = item(1, r#"it's a "quoted" `value`; --"#, None);
    fill(storage, std::slice::from_ref(&quoted)).await?;
    assert_eq!(storage.read(&[V::Integer(1)]).await?, Some(quoted));
    Ok(())
}

/// REQ-STO-0012: five rows, one condition, a descending order and a limit of
/// three return the three rows in that order.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn read_where_one_condition_descending_limit<S: StorageQuery<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    let rows = scored();
    fill(storage, &rows[..5]).await?;
    let found = storage
        .read_where(&score_is(Op::Ge, &[20])?, &by("score", true)?, THREE)
        .await?;
    assert_eq!(found, [rows[4].clone(), rows[3].clone(), rows[2].clone()]);
    Ok(())
}

/// REQ-STO-0012: every row returned for two conditions meets both.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn read_where_two_conditions<S: StorageQuery<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    fill(storage, &scored()).await?;
    let filter = Filter::new(vec![
        Condition::new::<Item>("score", Op::Gt, vec![V::Integer(10)])?,
        Condition::new::<Item>("score", Op::Lt, vec![V::Integer(50)])?,
    ])?;
    let found = storage.read_where(&filter, &by("id", false)?, ALL).await?;
    let met = |row: &Item| row.score.is_some_and(|score| score > 10 && score < 50);
    assert!(found.iter().all(met));
    assert_eq!(ids(&found), [2, 3, 4]);
    Ok(())
}

/// REQ-STO-0012: one condition of each operator returns its rows; a null
/// column value and an empty `In` return none.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn read_where_each_operator<S: StorageQuery<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    fill(storage, &scored()).await?;
    for (filter, expected) in operator_cases()? {
        let found = storage.read_where(&filter, &by("id", false)?, ALL).await?;
        assert_eq!(ids(&found), expected, "{filter:?}");
    }
    Ok(())
}

/// REQ-STO-0012: of one row with a null column value and one with a value,
/// `IsNull` returns the first and `IsNotNull` the second.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn is_null_and_is_not_null<S: StorageQuery<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    let rows = [item(1, "valued", Some(0)), item(2, "null", None)];
    fill(storage, &rows).await?;
    let order = by("id", false)?;
    let null = Filter::new(vec![Condition::is_null::<Item>("score")?])?;
    let valued = Filter::new(vec![Condition::is_not_null::<Item>("score")?])?;
    let found = storage.read_where(&null, &order, ALL).await?;
    assert_eq!(found, [rows[1].clone()]);
    let found = storage.read_where(&valued, &order, ALL).await?;
    assert_eq!(found, [rows[0].clone()]);
    Ok(())
}

/// REQ-STO-0012: text values that differ in letter case and in a non-ASCII
/// character are ordered and compared by their UTF-8 bytes.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn text_byte_order<S: StorageQuery<Item>>(storage: &S) -> Result<(), StorageError> {
    let labels = ["a", "B", "é", "z", "b"];
    let rows: Vec<Item> = (1..).zip(labels).map(|(id, l)| item(id, l, None)).collect();
    fill(storage, &rows).await?;
    let every = Filter::new(vec![])?;
    let found = storage
        .read_where(&every, &by("label", false)?, ALL)
        .await?;
    assert_eq!(ids(&found), [2, 1, 5, 4, 3]);
    let found = storage.read_where(&every, &by("label", true)?, ALL).await?;
    assert_eq!(ids(&found), [3, 4, 5, 1, 2]);
    let text = |operator, label: &str| {
        let value = vec![V::Text(label.into())];
        Filter::new(vec![Condition::new::<Item>("label", operator, value)?])
    };
    let after_upper = text(Op::Gt, "Z")?;
    let found = storage
        .read_where(&after_upper, &by("id", false)?, ALL)
        .await?;
    assert_eq!(ids(&found), [1, 3, 4, 5]);
    assert_eq!(storage.count(&text(Op::Eq, "b")?).await?, 1);
    Ok(())
}

/// REQ-STO-0012: a row whose order column is null comes first in an ascending
/// order and last in a descending order.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn null_order_column_place<S: StorageQuery<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    let rows = [
        item(1, "low", Some(10)),
        item(2, "null", None),
        item(3, "high", Some(30)),
    ];
    fill(storage, &rows).await?;
    let every = Filter::new(vec![])?;
    let found = storage
        .read_where(&every, &by("score", false)?, ALL)
        .await?;
    assert_eq!(ids(&found), [2, 1, 3]);
    let found = storage.read_where(&every, &by("score", true)?, ALL).await?;
    assert_eq!(ids(&found), [3, 1, 2]);
    Ok(())
}

/// REQ-STO-0012: deleting one row of a two-column key leaves the row that
/// shares its first key value.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn delete_keeps_row_sharing_first_key<S: StorageQuery<Pair>>(
    storage: &S,
) -> Result<(), StorageError> {
    fill(
        storage,
        &[pair("north", 1, b"gone"), pair("north", 2, b"kept")],
    )
    .await?;
    assert!(storage.delete(&pair_key("north", 1)).await?);
    assert_eq!(storage.read(&pair_key("north", 1)).await?, None);
    let kept = storage.read(&pair_key("north", 2)).await?;
    assert_eq!(kept, Some(pair("north", 2, b"kept")));
    Ok(())
}

/// REQ-STO-0012: three rows that are equal in the order column are returned in
/// ascending key order, whichever the direction.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn equal_order_column_ascending_key<S: StorageQuery<Pair>>(
    storage: &S,
) -> Result<(), StorageError> {
    let rows = [
        pair("north", 2, b"same"),
        pair("south", 1, b"same"),
        pair("north", 1, b"same"),
    ];
    fill(storage, &rows).await?;
    let every = Filter::new(vec![])?;
    let expected = [rows[2].clone(), rows[0].clone(), rows[1].clone()];
    for descending in [false, true] {
        let order = Order::new::<Pair>("payload", descending)?;
        assert_eq!(storage.read_where(&every, &order, ALL).await?, expected);
    }
    Ok(())
}

/// REQ-STO-0012: `count` for a filter with no condition, for one condition of
/// each operator, for a null column value and for `In` with an empty list.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn count_each_filter<S: StorageQuery<Item>>(storage: &S) -> Result<(), StorageError> {
    fill(storage, &scored()).await?;
    assert_eq!(storage.count(&Filter::new(vec![])?).await?, 6);
    for (filter, expected) in operator_cases()? {
        let counted = storage.count(&filter).await?;
        assert_eq!(counted, row_count(&expected), "{filter:?}");
    }
    Ok(())
}

/// REQ-STO-0012: deleting a stored key returns true, deleting it again returns
/// false, and no row is read for it.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub async fn delete_true_then_false<S: StorageQuery<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    fill(storage, &[item(1, "stored", None)]).await?;
    assert!(storage.delete(&[V::Integer(1)]).await?);
    assert!(!storage.delete(&[V::Integer(1)]).await?);
    assert_eq!(storage.read(&[V::Integer(1)]).await?, None);
    Ok(())
}

/// REQ-STO-0012: a filter or an order that names a column the row type does
/// not list is refused with `STO.UNKNOWN_COLUMN`, kind `Other`, not retryable.
///
/// # Errors
/// Returns an error only when the foreign filter or order cannot be built.
pub async fn unknown_column_is_refused<S: StorageQuery<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    let foreign = Condition::new::<Pair>("tenant", Op::Eq, vec![V::Text("north".into())])?;
    let foreign = Filter::new(vec![foreign])?;
    let foreign_order = Order::new::<Pair>("payload", false)?;
    assert_unknown_column(storage.read_where(&foreign, &by("id", false)?, ALL).await);
    let every = Filter::new(vec![])?;
    assert_unknown_column(storage.read_where(&every, &foreign_order, ALL).await);
    assert_unknown_column(storage.count(&foreign).await);
    Ok(())
}

/// Missing generated columns and tables are typed schema failures.
/// # Errors
pub async fn missing_schema_is_schema_mismatch<S, C, T>(
    storage: &S,
    missing_column: &C,
    missing_table: &T,
) -> Result<(), StorageError>
where
    C: StorageRow + std::fmt::Debug,
    T: StorageRow + std::fmt::Debug,
    S: StorageQuery<C> + StorageQuery<T>,
{
    schema_mismatch_cases(storage, missing_column).await?;
    schema_mismatch_cases(storage, missing_table).await
}

async fn schema_mismatch_cases<T: StorageRow + std::fmt::Debug, S: StorageQuery<T>>(
    storage: &S,
    row: &T,
) -> Result<(), StorageError> {
    let order = Order::new::<T>(T::KEY_COLUMNS[0], false)?;
    let filter = Filter::new(vec![])?;
    assert_schema(storage.read_all().await);
    assert_schema(storage.read_where(&filter, &order, ALL).await);
    assert_schema(storage.write(row).await);
    Ok(())
}

fn assert_schema<T: std::fmt::Debug>(result: Result<T, StorageError>) {
    let error = result.unwrap_err();
    assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch, "{error:?}");
}

/// Verifies a NULL in the fixture's NOT NULL score column is a constraint error.
/// The caller supplies an empty conformance_items table with score NOT NULL.
/// # Errors
/// Returns an unexpected storage failure.
pub async fn not_null_violation_is_constraint<S: Storage<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    let error = storage
        .write(&item(1, "null score", None))
        .await
        .expect_err("NOT NULL must reject the row");
    assert_eq!(error.kind(), StorageErrorKind::Constraint);
    assert!(storage.read_all().await?.is_empty());
    Ok(())
}

/// Row with a nullable key for replacement conformance.
#[derive(Clone, Debug, PartialEq)]
pub struct NullableWrite {
    /// Non-key payload.
    pub payload: String,
}
impl StorageRow for NullableWrite {
    const TABLE: &'static str = "nullable_write_probe";
    const COLUMNS: &'static [&'static str] = &["id", "payload"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![V::Null, V::Text(self.payload.clone())])
    }
    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 2]>::try_from(values) {
            Ok([V::Null, V::Text(payload)]) => Ok(Self { payload }),
            _ => Err(StorageError::new(
                StorageErrorKind::Other,
                "STO.INVALID_VALUE",
                "invalid nullable row",
                false,
                "Inspect the row.",
            )),
        }
    }
}

/// REQ-STO-0001: writing the same NULL key replaces its row.
///
/// # Errors
/// Returns an unexpected storage error.
pub async fn nullable_key_write_replaces<S: Storage<NullableWrite>>(
    storage: &S,
) -> Result<(), StorageError> {
    storage
        .write(&NullableWrite {
            payload: "first".into(),
        })
        .await?;
    storage
        .write(&NullableWrite {
            payload: "second".into(),
        })
        .await?;
    assert_eq!(
        storage.read_all().await?,
        [NullableWrite {
            payload: "second".into()
        }]
    );
    Ok(())
}

/// REQ-STO-0003: inserting an existing NULL key refuses without changing it.
///
/// # Errors
/// Returns an unexpected storage error.
pub async fn nullable_key_insert_refuses_duplicate<
    S: Storage<NullableWrite> + crate::AtomicStorage,
>(
    storage: &S,
) -> Result<(), StorageError> {
    let original = NullableWrite {
        payload: "first".into(),
    };
    storage.write(&original).await?;
    let spec = crate::TransactionSpec::new("nullable_insert", crate::TransactionMode::ReadWrite);
    storage
        .transaction(&spec, |tx| {
            Box::pin(async move {
                let result = tx
                    .insert(&NullableWrite {
                        payload: "second".into(),
                    })
                    .await;
                assert_eq!(result.unwrap_err().kind(), StorageErrorKind::Constraint);
                Ok(())
            })
        })
        .await?;
    assert_eq!(storage.read_all().await?, [original]);
    Ok(())
}
