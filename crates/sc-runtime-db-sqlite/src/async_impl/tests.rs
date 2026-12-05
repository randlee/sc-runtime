#![cfg(test)]
use super::*;
use crate::test_rows::{self, Composite, Scalar, scalar};
use sc_storage::{Storage, StorageValue as V};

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
        Storage::<Composite>::read(&db, &[V::Integer(1)])
            .await
            .unwrap_err()
            .code(),
        "STO.KEY_MISMATCH"
    );
}

#[tokio::test]
async fn nullable_composite_keys_replace_the_full_identity() {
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
}

#[tokio::test]
async fn binary_conflict_identity_does_not_overwrite_a_nocase_key() {
    let (_dir, path) = test_rows::file();
    rusqlite::Connection::open(&path).unwrap().execute_batch("DROP TABLE composite; CREATE TABLE composite(n INTEGER,value TEXT,tenant TEXT COLLATE NOCASE,PRIMARY KEY(tenant,n)); INSERT INTO composite VALUES(1,'preserve','a'); CREATE TABLE audit(tenant TEXT); CREATE TRIGGER attempted BEFORE INSERT ON composite BEGIN INSERT INTO audit VALUES(new.tenant); END").unwrap();
    let db = test_rows::open(&path).unwrap();
    assert!(
        db.write(&Composite {
            tenant: "A".into(),
            n: 1,
            value: "wrong identity".into()
        })
        .await
        .is_err()
    );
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
    let db = SharedDb::open_in_memory_with_observability(test_rows::observability()).unwrap();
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
