#![cfg(test)]
use super::*;
use crate::test_rows::{self, Composite, Scalar, scalar};
use sc_storage::{Condition, FilterOperator as Op, Storage, StorageValue as V};
mod pool_contract;

#[tokio::test]
async fn scalar_and_composite_round_trips_are_durable_and_isolate_full_keys() {
    let (_dir, path) = test_rows::file();
    let db = test_rows::open(&path).unwrap();
    let mut row = scalar(1, Some("quote's \"é"));
    db.write(&row).await.unwrap();
    assert_eq!(
        Storage::<Scalar>::read(&db, &[V::Integer(1)])
            .await
            .unwrap(),
        Some(row.clone())
    );
    assert!(
        Storage::<Scalar>::read(&db, &[V::Integer(9)])
            .await
            .unwrap()
            .is_none()
    );
    let external = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        external
            .query_row("SELECT COUNT(*) FROM \"scalar\"\" rows\"", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    row.label = Some("replaced".into());
    db.write(&row).await.unwrap();
    assert_eq!(Storage::<Scalar>::read_all(&db).await.unwrap(), [row]);
    let mut expected = vec![];
    for (tenant, n) in [("a", 1), ("a", 2), ("b", 1)] {
        let row = Composite {
            tenant: tenant.into(),
            n,
            value: "value'".into(),
        };
        db.write(&row).await.unwrap();
        expected.push(row);
    }
    let key = [V::Text("a".into()), V::Integer(1)];
    expected[0].value = "new".into();
    db.write(&expected[0]).await.unwrap();
    assert_eq!(
        Storage::<Composite>::read(&db, &key).await.unwrap(),
        Some(expected[0].clone())
    );
    let all = Storage::<Composite>::read_all(&db).await.unwrap();
    assert_eq!(all.len(), 3);
    for row in expected {
        assert!(all.contains(&row));
    }
    assert!(Storage::<Composite>::delete(&db, &key).await.unwrap());
    assert!(!Storage::<Composite>::delete(&db, &key).await.unwrap());
    assert!(
        Storage::<Composite>::read(&db, &key)
            .await
            .unwrap()
            .is_none()
    );
}

async fn ids(
    db: &SqliteDatabase,
    filter: Filter,
    column: &str,
    descending: bool,
    limit: u32,
) -> Vec<i64> {
    let order = Order::new::<Scalar>(column, descending).unwrap();
    Storage::<Scalar>::read_where(db, &filter, &order, NonZeroU32::new(limit).unwrap())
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
        assert_eq!(
            Storage::<Scalar>::count(&db, &f).await.unwrap(),
            expected.len() as u64
        );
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
        assert_eq!(Storage::<Scalar>::count(&db, &f).await.unwrap(), count);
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
async fn nan_and_wrong_key_are_rejected_before_submission() {
    let (_dir, path) = test_rows::file();
    let db = test_rows::open(path).unwrap();
    let mut row = scalar(1, None);
    row.score = f64::NAN;
    let error = db.write(&row).await.unwrap_err();
    assert_eq!(error.code(), "STO.INVALID_VALUE");
    assert!(!error.retryable());
    assert_eq!(Storage::<Scalar>::read_all(&db).await.unwrap(), []);
    assert_eq!(
        Storage::<Composite>::delete(&db, &[V::Integer(1)])
            .await
            .unwrap_err()
            .code(),
        "STO.KEY_MISMATCH"
    );
}
#[tokio::test]
async fn nullable_composite_keys_replace_and_delete_the_full_identity() {
    #[derive(Debug, PartialEq)]
    struct Nullable {
        n: i64,
        value: String,
    }
    impl StorageRow for Nullable {
        const TABLE: &'static str = "nullable";
        const COLUMNS: &'static [&'static str] = &["k", "n", "value"];
        const KEY_COLUMNS: &'static [&'static str] = &["k", "n"];
        fn encode(&self) -> Result<Vec<V>, StorageError> {
            Ok(vec![
                V::Null,
                V::Integer(self.n),
                V::Text(self.value.clone()),
            ])
        }
        fn decode(values: Vec<V>) -> Result<Self, StorageError> {
            match <[V; 3]>::try_from(values) {
                Ok([V::Null, V::Integer(n), V::Text(value)]) => Ok(Self { n, value }),
                _ => Err(crate::writer::ops::invalid_value("nullable row")),
            }
        }
    }
    let (_dir, path) = test_rows::file();
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE nullable(k TEXT,n INTEGER,value TEXT,UNIQUE(k,n))")
        .unwrap();
    let db = test_rows::open(path).unwrap();
    db.write(&Nullable {
        n: 1,
        value: "old".into(),
    })
    .await
    .unwrap();
    db.write(&Nullable {
        n: 2,
        value: "keep".into(),
    })
    .await
    .unwrap();
    db.write(&Nullable {
        n: 1,
        value: "new".into(),
    })
    .await
    .unwrap();
    assert_eq!(Storage::<Nullable>::read_all(&db).await.unwrap().len(), 2);
    assert_eq!(
        Storage::<Nullable>::read(&db, &[V::Null, V::Integer(1)])
            .await
            .unwrap(),
        Some(Nullable {
            n: 1,
            value: "new".into()
        })
    );
    assert!(
        Storage::<Nullable>::delete(&db, &[V::Null, V::Integer(1)])
            .await
            .unwrap()
    );
    assert!(
        !Storage::<Nullable>::delete(&db, &[V::Null, V::Integer(1)])
            .await
            .unwrap()
    );
    assert_eq!(
        Storage::<Nullable>::read_all(&db).await.unwrap(),
        [Nullable {
            n: 2,
            value: "keep".into()
        }]
    );
}
#[tokio::test]
async fn binary_conflict_identity_does_not_overwrite_a_nocase_key() {
    let (_dir, path) = test_rows::file();
    rusqlite::Connection::open(&path).unwrap().execute_batch("DROP TABLE composite; CREATE TABLE composite(n INTEGER,value TEXT,tenant TEXT COLLATE NOCASE,PRIMARY KEY(tenant,n)); INSERT INTO composite VALUES(1,'preserve','a'); CREATE TABLE audit(tenant TEXT); CREATE TRIGGER attempted BEFORE INSERT ON composite BEGIN INSERT INTO audit VALUES(new.tenant); END").unwrap();
    let db = test_rows::open(&path).unwrap();
    let error = db
        .write(&Composite {
            tenant: "A".into(),
            n: 1,
            value: "wrong identity".into(),
        })
        .await
        .expect_err("a different binary key must not be stored");
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Constraint);
    assert_eq!(error.code(), "DBSQ.SQLITE");
    assert!(!error.retryable());
    assert_eq!(
        Storage::<Composite>::read(&db, &[V::Text("a".into()), V::Integer(1)])
            .await
            .unwrap()
            .unwrap()
            .value,
        "preserve"
    );
    let native = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        native
            .query_row("SELECT COUNT(*) FROM audit", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert!(
        Storage::<Composite>::read(&db, &[V::Text("A".into()), V::Integer(1)])
            .await
            .unwrap()
            .is_none()
    );
}
#[tokio::test]
async fn shared_memory_reads_observe_committed_typed_writes() {
    let db = SqliteDatabase::open_in_memory_with_observability(test_rows::observability()).unwrap();
    let op = crate::writer::ops::WriteOp::Raw {
        sql: "CREATE TABLE composite (n INTEGER,value TEXT,tenant TEXT,PRIMARY KEY(tenant,n))"
            .into(),
        params: vec![],
    };
    db.writer.submit_async(op).await.unwrap();
    let row = Composite {
        tenant: "m".into(),
        n: 1,
        value: "memory".into(),
    };
    db.write(&row).await.unwrap();
    assert_eq!(Storage::<Composite>::read_all(&db).await.unwrap(), [row]);
}

#[tokio::test(flavor = "multi_thread")]
async fn held_sqlite_write_lock_maps_to_timeout() {
    use sc_storage::StorageErrorKind;
    let (_dir, path) = test_rows::file();
    let db = test_rows::open(&path).unwrap();
    tokio::task::block_in_place(|| {
        db.with_connection(|connection| {
            connection.busy_timeout(std::time::Duration::ZERO).unwrap();
            Ok(())
        })
    })
    .unwrap();
    let locker = rusqlite::Connection::open(&path).unwrap();
    locker.execute_batch("BEGIN IMMEDIATE").unwrap(); // completed acquisition is the handshake
    let error = db.write(&scalar(123, Some("locked"))).await.unwrap_err();
    assert_eq!(error.kind(), StorageErrorKind::Timeout);
    locker.execute_batch("ROLLBACK").unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn read_only_writer_maps_public_write_to_unavailable() {
    use sc_storage::StorageErrorKind;

    let (_dir, path) = test_rows::file();
    let db = test_rows::open(&path).unwrap();
    tokio::task::block_in_place(|| {
        db.with_connection(|connection| {
            connection
                .execute_batch("PRAGMA query_only=ON")
                .map_err(|error| crate::AtmError::mailbox_write(error.to_string()))
        })
    })
    .unwrap();

    let error = db
        .write(&scalar(123, Some("read-only")))
        .await
        .expect_err("query-only writer must reject the public write");
    assert_eq!(error.kind(), StorageErrorKind::Unavailable);
}

#[tokio::test]
async fn unreadable_column_and_missing_table_are_schema_mismatch() {
    use sc_storage::StorageErrorKind;
    let (_dir, path) = test_rows::file();
    let db = test_rows::open(&path).unwrap();
    let external = rusqlite::Connection::open(&path).unwrap();
    external
        .execute_batch(
            "INSERT INTO \"scalar\"\" rows\" VALUES (1, CAST(x'80' AS TEXT), 1.25, x'00')",
        )
        .unwrap();
    let error = Storage::<Scalar>::read_all(&db).await.unwrap_err();
    assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
    external
        .execute_batch("DROP TABLE \"scalar\"\" rows\"")
        .unwrap();
    let error = Storage::<Scalar>::read_all(&db).await.unwrap_err();
    assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
}

#[tokio::test]
async fn native_unique_constraint_maps_to_constraint() {
    let (_dir, path) = test_rows::file();
    let external = rusqlite::Connection::open(&path).unwrap();
    external
        .execute_batch(
            "CREATE UNIQUE INDEX unique_label ON \"scalar\"\" rows\"(\"label\"\" value\")",
        )
        .unwrap();
    let db = test_rows::open(&path).unwrap();
    db.write(&scalar(1, Some("duplicate"))).await.unwrap();
    let error = db.write(&scalar(2, Some("duplicate"))).await.unwrap_err();
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Constraint);
}

#[tokio::test]
async fn failed_begin_preserves_sqlite_kind_and_code() {
    use sc_storage::{AtomicStorage, StorageErrorKind, TransactionMode, TransactionSpec};
    let (_dir, path) = test_rows::file();
    let db = test_rows::open(&path).unwrap();
    db.with_connection(|connection| {
        connection
            .busy_timeout(std::time::Duration::ZERO)
            .map_err(|error| crate::AtmError::mailbox_write(error.to_string()))
    })
    .unwrap();
    let locker = rusqlite::Connection::open(&path).unwrap();
    locker.execute_batch("BEGIN IMMEDIATE").unwrap();
    let error = db
        .transaction(
            &TransactionSpec::new("held begin", TransactionMode::ReadWrite),
            |_| Box::pin(async { Ok::<(), sc_storage::StorageError>(()) }),
        )
        .await
        .expect_err("the held native lock must prevent BEGIN");
    assert_eq!(error.kind(), StorageErrorKind::Timeout);
    assert_eq!(error.code(), "DBSQ.SQLITE");
    assert!(!error.retryable());
    assert!(std::error::Error::source(&error).is_some());
    locker.execute_batch("ROLLBACK").unwrap();
}
