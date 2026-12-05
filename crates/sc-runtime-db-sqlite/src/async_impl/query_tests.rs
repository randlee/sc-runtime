#![cfg(test)]
//! File-backed query conformance restored from 07cdd62 for item 4a.
use super::*;
use crate::test_rows::{self, Composite, Scalar, scalar};
use sc_storage::{Condition, FilterOperator as Op, Storage, StorageQuery, StorageValue as V};

async fn ids(
    db: &SharedDb,
    filter: Filter,
    column: &str,
    descending: bool,
    limit: u32,
) -> Vec<i64> {
    let order = Order::new::<Scalar>(column, descending).unwrap();
    StorageQuery::<Scalar>::read_where(db, &filter, &order, NonZeroU32::new(limit).unwrap())
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.id)
        .collect()
}
fn condition(column: &str, op: Op, values: Vec<V>) -> Filter {
    Filter::new(vec![Condition::new::<Scalar>(column, op, values).unwrap()]).unwrap()
}
#[tokio::test]
async fn bounded_queries_cover_all_operators_and_null_semantics() {
    let (_dir, path) = test_rows::file();
    let db = test_rows::open(path).unwrap();
    for id in 1..=7 {
        db.write(&scalar(id, if id == 1 { None } else { Some("equal") }))
            .await
            .unwrap();
    }
    for (op, expected) in [
        (Op::Eq, vec![3]),
        (Op::Lt, vec![1, 2]),
        (Op::Le, vec![1, 2, 3]),
        (Op::Gt, vec![4, 5, 6, 7]),
        (Op::Ge, vec![3, 4, 5, 6, 7]),
    ] {
        let f = condition("id", op, vec![V::Integer(3)]);
        assert_eq!(ids(&db, f, "id", false, 20).await, expected);
    }
    assert_eq!(
        ids(
            &db,
            condition("id", Op::In, vec![V::Integer(2), V::Integer(5)]),
            "id",
            false,
            20
        )
        .await,
        [2, 5]
    );
    assert!(
        ids(&db, condition("id", Op::In, vec![]), "id", false, 20)
            .await
            .is_empty()
    );
    assert!(
        ids(
            &db,
            condition("label\" value", Op::Eq, vec![V::Null]),
            "id",
            false,
            20
        )
        .await
        .is_empty()
    );
    for (op, count) in [(Op::IsNull, 1), (Op::IsNotNull, 6)] {
        let f = condition("label\" value", op, vec![]);
        assert_eq!(ids(&db, f, "id", false, 20).await.len(), count as usize);
    }
    assert_eq!(
        ids(&db, Filter::new(vec![]).unwrap(), "id", true, 5).await,
        [7, 6, 5, 4, 3]
    );
    assert_eq!(
        ids(&db, Filter::new(vec![]).unwrap(), "label\" value", true, 3).await,
        [2, 3, 4]
    );
    assert_eq!(
        ids(
            &db,
            condition("id", Op::In, vec![V::Integer(1); 1000]),
            "id",
            false,
            5
        )
        .await,
        [1]
    );
}
#[tokio::test]
async fn text_uses_utf8_bytes_and_nulls_have_fixed_placement() {
    let (_dir, path) = test_rows::file();
    let db = test_rows::open(path).unwrap();
    for (id, label) in [
        (1, Some("é")),
        (2, Some("a")),
        (3, Some("Z")),
        (4, Some("😀")),
        (5, None),
        (6, Some("A")),
    ] {
        db.write(&scalar(id, label)).await.unwrap();
    }
    assert_eq!(
        ids(
            &db,
            Filter::new(vec![]).unwrap(),
            "label\" value",
            false,
            20
        )
        .await,
        [5, 6, 3, 2, 1, 4]
    );
    assert_eq!(
        ids(&db, Filter::new(vec![]).unwrap(), "label\" value", true, 20).await,
        [4, 1, 2, 3, 6, 5]
    );
    assert_eq!(
        ids(
            &db,
            condition("label\" value", Op::Eq, vec![V::Text("a".into())]),
            "id",
            false,
            20
        )
        .await,
        [2]
    );
}
#[tokio::test]
async fn reused_query_values_are_checked_against_the_requested_row_type() {
    let (_dir, path) = test_rows::file();
    let db = test_rows::open(path).unwrap();
    let filter = condition("id", Op::Eq, vec![V::Integer(1)]);
    let composite_order = Order::new::<Composite>("tenant", false).unwrap();
    let error =
        StorageQuery::<Composite>::read_where(&db, &filter, &composite_order, NonZeroU32::MIN)
            .await
            .unwrap_err();
    assert_eq!(error.code(), "STO.UNKNOWN_COLUMN");
    let filter = Filter::new(vec![]).unwrap();
    let scalar_order = Order::new::<Scalar>("score", false).unwrap();
    let error = StorageQuery::<Composite>::read_where(&db, &filter, &scalar_order, NonZeroU32::MIN)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "STO.UNKNOWN_COLUMN");
}

#[tokio::test]
async fn restored_count_matches_filter_rows_and_delete_reports_presence() {
    let (_dir, path) = test_rows::file();
    let db = test_rows::open(path).unwrap();
    for id in 1..=3 {
        db.write(&scalar(id, Some("counted"))).await.unwrap();
    }
    let filter = condition("id", Op::Ge, vec![V::Integer(2)]);
    let order = Order::new::<Scalar>("id", false).unwrap();
    let rows =
        StorageQuery::<Scalar>::read_where(&db, &filter, &order, NonZeroU32::new(10).unwrap())
            .await
            .unwrap();
    assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), [2, 3]);
    let count = StorageQuery::<Scalar>::count(&db, &filter).await.unwrap();
    assert_eq!(count, rows.len() as u64);
    assert!(
        StorageQuery::<Scalar>::delete(&db, &[V::Integer(2)])
            .await
            .unwrap()
    );
    assert!(
        !StorageQuery::<Scalar>::delete(&db, &[V::Integer(2)])
            .await
            .unwrap()
    );
    assert_eq!(
        StorageQuery::<Scalar>::count(&db, &filter).await.unwrap(),
        1
    );
    assert!(
        Storage::<Scalar>::read(&db, &[V::Integer(1)])
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn native_constraint_retains_its_source_through_the_writer_reply() {
    use std::error::Error;
    let (_dir, path) = test_rows::file();
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TRIGGER deny_negative BEFORE INSERT ON composite WHEN NEW.n < 0 BEGIN SELECT RAISE(ABORT, 'negative refused'); END;")
        .unwrap();
    let db = test_rows::open(path).unwrap();
    let error = db
        .write(&Composite {
            tenant: "t".into(),
            n: -1,
            value: "denied".into(),
        })
        .await
        .unwrap_err();
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Constraint);
    assert!(!error.retryable());
    let native = error
        .source()
        .unwrap()
        .downcast_ref::<rusqlite::Error>()
        .unwrap();
    match native {
        rusqlite::Error::SqliteFailure(code, _) => {
            assert_eq!(code.extended_code, rusqlite::ffi::SQLITE_CONSTRAINT_TRIGGER)
        }
        _ => panic!("native trigger refusal must survive the public reply: {native:?}"),
    }
    assert!(
        Storage::<Composite>::read_all(&db)
            .await
            .unwrap()
            .is_empty()
    );
}
