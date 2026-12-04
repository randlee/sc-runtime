#![cfg(test)]
use super::*;
use crate::test_rows::{self, Composite, Scalar, scalar};
use sc_storage::{Condition, FilterOperator as Op, Storage, StorageValue as V};

#[tokio::test]
async fn scalar_and_composite_round_trips_are_durable_and_isolate_full_keys() {
    let (_dir, path) = test_rows::file();
    let db = SqliteDatabase::open(&path, test_rows::options())
        .await
        .unwrap();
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
    let db = SqliteDatabase::open(path, test_rows::options())
        .await
        .unwrap();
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
    let db = SqliteDatabase::open(path, test_rows::options())
        .await
        .unwrap();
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
    let db = SqliteDatabase::open(path, test_rows::options())
        .await
        .unwrap();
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
async fn memory_reads_use_the_writer_and_open_rejects_zero_readers() {
    let db = SqliteDatabase::open(":memory:", test_rows::options())
        .await
        .unwrap();
    assert!(db.core.readers.is_none());
    let op = crate::writer::ops::WriteOp::Raw {
        sql: "CREATE TABLE composite (n INTEGER,value TEXT,tenant TEXT,PRIMARY KEY(tenant,n))"
            .into(),
        params: vec![],
    };
    submit::write(&db.core.writer, op).await.unwrap();
    let row = Composite {
        tenant: "m".into(),
        n: 1,
        value: "memory".into(),
    };
    db.write(&row).await.unwrap();
    assert_eq!(Storage::<Composite>::read_all(&db).await.unwrap(), [row]);
    let options = SqliteOpenOptions {
        reader_count: 0,
        ..test_rows::options()
    };
    assert_eq!(
        SqliteDatabase::open(":memory:", options)
            .await
            .err()
            .unwrap()
            .code(),
        "DBSQ.OPEN"
    );
}
#[tokio::test]
async fn file_readers_are_read_only_apply_options_and_wait_for_a_free_worker() {
    let (_dir, path) = test_rows::file();
    let options = SqliteOpenOptions {
        reader_count: 2,
        busy_timeout: std::time::Duration::from_millis(123),
        ..test_rows::options()
    };
    let db = SqliteDatabase::open(path, options.clone()).await.unwrap();
    assert_eq!(db.options(), &options);
    db.write(&scalar(1, Some("visible"))).await.unwrap();
    let pool = db.core.readers.as_ref().unwrap();
    let mut releases = vec![];
    for _ in 0..2 {
        let (release, released) = std::sync::mpsc::channel();
        let (ready, started) = tokio::sync::oneshot::channel();
        pool.sender()
            .unwrap()
            .send(crate::reader_pool::ReadWork::Hold(Box::new(
                move |connection| {
                    let foreign = connection
                        .query_row("PRAGMA foreign_keys", [], |r| r.get::<_, i64>(0))
                        .unwrap();
                    let busy = connection
                        .query_row("PRAGMA busy_timeout", [], |r| r.get::<_, i64>(0))
                        .unwrap();
                    let journal = connection
                        .query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
                        .unwrap();
                    assert_eq!((foreign, busy, journal), (1, 123, "wal".into()));
                    assert!(
                        connection
                            .execute("CREATE TABLE forbidden(n INTEGER)", [])
                            .is_err()
                    );
                    ready.send(()).unwrap();
                    crate::constants::await_test_release(&released, "held worker release");
                },
            )))
            .await
            .unwrap();
        tokio::time::timeout(crate::constants::HANDOFF_GUARD, started)
            .await
            .expect("timed out waiting for started")
            .unwrap();
        releases.push(release);
    }
    let mut read = Box::pin(Storage::<Scalar>::read_all(&db));
    std::future::poll_fn(|cx| {
        assert!(std::future::Future::poll(read.as_mut(), cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    releases.pop().unwrap().send(()).unwrap();
    assert_eq!(read.await.unwrap(), [scalar(1, Some("visible"))]);
    drop(releases);
    let finished = std::sync::Arc::clone(&db.core.writer.finished);
    drop(db);
    assert!(finished.load(std::sync::atomic::Ordering::SeqCst));
}
#[tokio::test]
async fn typed_constraint_and_commit_errors_retain_native_sources() {
    let (dir, path) = test_rows::file();
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection.execute_batch("DROP TABLE composite; CREATE TABLE parent(id INTEGER PRIMARY KEY); CREATE TABLE composite(n INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED,value TEXT,tenant TEXT,PRIMARY KEY(tenant,n))").unwrap();
    }
    let db = SqliteDatabase::open(&path, test_rows::options())
        .await
        .unwrap();
    let row = Composite {
        tenant: "a".into(),
        n: 1,
        value: "child".into(),
    };
    let error = db.write(&row).await.unwrap_err();
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Constraint);
    assert_eq!(error.code(), "DBSQ.COMMIT");
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .downcast_ref::<rusqlite::Error>()
            .is_some()
    );
    assert!(
        Storage::<Composite>::read_all(&db)
            .await
            .unwrap()
            .is_empty()
    );
    submit::write(
        &db.core.writer,
        crate::writer::ops::WriteOp::Raw {
            sql: "INSERT INTO parent VALUES(1)".into(),
            params: vec![],
        },
    )
    .await
    .unwrap();
    db.write(&row).await.unwrap();
    assert_eq!(Storage::<Composite>::read_all(&db).await.unwrap(), [row]);
    drop(db);
    drop(dir);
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
    let db = SqliteDatabase::open(path, test_rows::options())
        .await
        .unwrap();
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
#[cfg(feature = "blocking")]
#[tokio::test]
async fn async_and_blocking_views_return_the_same_rows_over_one_core() {
    use sc_storage::blocking::BlockingStorage;
    let (_dir, path) = test_rows::file();
    let db = SqliteDatabase::open(path, test_rows::options())
        .await
        .unwrap();
    for id in 1..=4 {
        db.write(&scalar(id, Some("same"))).await.unwrap();
    }
    let blocking = crate::test_blocking(&db);
    let observed = std::thread::spawn(move || {
        let filter = Filter::new(vec![]).unwrap();
        let order = Order::new::<Scalar>("label\" value", true).unwrap();
        BlockingStorage::<Scalar>::read_where(
            &blocking,
            &filter,
            &order,
            NonZeroU32::new(3).unwrap(),
        )
        .unwrap()
    })
    .join()
    .unwrap();
    let filter = Filter::new(vec![]).unwrap();
    let order = Order::new::<Scalar>("label\" value", true).unwrap();
    assert_eq!(
        Storage::<Scalar>::read_where(&db, &filter, &order, NonZeroU32::new(3).unwrap())
            .await
            .unwrap(),
        observed
    );
    let first = db.writer();
    let second = db.writer();
    let (one, two) = std::thread::spawn(move || {
        (
            first
                .transaction(|_| Ok(std::thread::current().id()))
                .unwrap(),
            second
                .transaction(|_| Ok(std::thread::current().id()))
                .unwrap(),
        )
    })
    .join()
    .unwrap();
    assert_eq!(one, two);
}

#[tokio::test]
async fn invalid_capacity_returns_an_open_error_without_starting_workers() {
    for capacity in [0, usize::MAX] {
        let options = SqliteOpenOptions {
            channel_capacity: capacity,
            ..test_rows::options()
        };
        let error = SqliteDatabase::open(":memory:", options)
            .await
            .err()
            .unwrap();
        assert_eq!(error.code(), "DBSQ.OPEN");
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::Other);
    }
}
#[tokio::test]
async fn binary_conflict_identity_does_not_overwrite_a_nocase_key() {
    let (_dir, path) = test_rows::file();
    rusqlite::Connection::open(&path).unwrap().execute_batch("DROP TABLE composite; CREATE TABLE composite(n INTEGER,value TEXT,tenant TEXT COLLATE NOCASE,PRIMARY KEY(tenant,n)); INSERT INTO composite VALUES(1,'preserve','a'); CREATE TABLE audit(tenant TEXT); CREATE TRIGGER attempted BEFORE INSERT ON composite BEGIN INSERT INTO audit VALUES(new.tenant); END").unwrap();
    let db = SqliteDatabase::open(&path, test_rows::options())
        .await
        .unwrap();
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
async fn cancelled_open_factory_closes_native_workers_before_exiting() {
    use std::sync::atomic::Ordering;
    let (_dir, path) = test_rows::file();
    let (entered, entry) = tokio::sync::oneshot::channel();
    let (release, released) = std::sync::mpsc::channel();
    let (exit, exited) = tokio::sync::oneshot::channel();
    let mut call = Box::pin(SqliteDatabase::open_with(
        move || {
            let core = Core::open(&path, test_rows::options())?;
            entered
                .send(std::sync::Arc::clone(&core.writer.finished))
                .unwrap();
            crate::constants::await_test_release(&released, "held worker release");
            Ok(core)
        },
        || {},
        move || {
            let _ = exit.send(());
        },
    ));
    std::future::poll_fn(|cx| {
        assert!(std::future::Future::poll(call.as_mut(), cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    let finished = tokio::time::timeout(crate::constants::HANDOFF_GUARD, entry)
        .await
        .expect("timed out waiting for entry")
        .unwrap();
    drop(call);
    assert!(!finished.load(Ordering::SeqCst));
    release.send(()).unwrap();
    tokio::time::timeout(crate::constants::HANDOFF_GUARD, exited)
        .await
        .expect("timed out waiting for exited")
        .unwrap();
    assert!(finished.load(Ordering::SeqCst));
}
#[tokio::test]
async fn cancellation_after_factory_readiness_keeps_cleanup_on_the_factory() {
    let (_dir, path) = test_rows::file();
    let caller = std::thread::current().id();
    let (release, released) = std::sync::mpsc::channel();
    let (closed, closure) = tokio::sync::oneshot::channel();
    let (ready, readiness) = tokio::sync::oneshot::channel();
    let (exit, exited) = tokio::sync::oneshot::channel();
    let mut call = Box::pin(SqliteDatabase::open_with(
        move || {
            let mut core = Core::open(&path, test_rows::options())?;
            Arc::get_mut(&mut core).unwrap().on_drop = Some(Box::new(move || {
                let _ = closed.send(std::thread::current().id());
            }));
            released
                .recv_timeout(crate::constants::HANDOFF_GUARD)
                .expect("timed out waiting for released");
            Ok(core)
        },
        move || {
            let _ = ready.send(());
        },
        move || {
            let _ = exit.send(());
        },
    ));
    std::future::poll_fn(|cx| {
        assert!(std::future::Future::poll(call.as_mut(), cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    release.send(()).unwrap();
    tokio::time::timeout(crate::constants::HANDOFF_GUARD, readiness)
        .await
        .expect("timed out waiting for readiness")
        .unwrap();
    // Ready, but unclaimed: cancellation must leave native ownership here.
    drop(call);
    let owner = tokio::time::timeout(crate::constants::HANDOFF_GUARD, closure)
        .await
        .expect("timed out waiting for closure")
        .unwrap();
    assert_ne!(owner, caller);
    tokio::time::timeout(crate::constants::HANDOFF_GUARD, exited)
        .await
        .expect("timed out waiting for exited")
        .unwrap();
}

#[tokio::test]
async fn native_busy_timeout_overflow_is_a_typed_open_error() {
    let error = SqliteDatabase::open(
        ":memory:",
        SqliteOpenOptions {
            busy_timeout: std::time::Duration::MAX,
            ..test_rows::options()
        },
    )
    .await
    .err()
    .unwrap();
    assert_eq!(error.code(), "DBSQ.OPEN");
}
