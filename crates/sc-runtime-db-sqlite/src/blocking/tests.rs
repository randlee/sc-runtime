#![cfg(test)]
use super::*;
use crate::test_rows::{self, Composite, Scalar, scalar};
use sc_storage::{Filter, Order, StorageValue as V, blocking::BlockingStorage};
#[test]
fn blocking_round_trips_run_without_any_runtime() {
    let (_dir, path) = test_rows::file();
    std::thread::spawn(move || {
        let db = open(path, test_rows::options()).unwrap();
        let row = scalar(1, Some("blocking'"));
        db.write(&row).unwrap();
        assert_eq!(
            BlockingStorage::<Scalar>::read(&db, &[V::Integer(1)]).unwrap(),
            Some(row.clone())
        );
        assert_eq!(
            BlockingStorage::<Scalar>::read_all(&db).unwrap().as_slice(),
            std::slice::from_ref(&row)
        );
        assert!(
            BlockingStorage::<Scalar>::read(&db, &[V::Integer(2)])
                .unwrap()
                .is_none()
        );
        let filter = Filter::new(vec![]).unwrap();
        let order = Order::new::<Scalar>("id", false).unwrap();
        assert_eq!(
            BlockingStorage::<Scalar>::read_where(&db, &filter, &order, std::num::NonZeroU32::MIN)
                .unwrap(),
            [row]
        );
        assert_eq!(BlockingStorage::<Scalar>::count(&db, &filter).unwrap(), 1);
        for (tenant, n) in [("a", 1), ("a", 2), ("b", 1)] {
            db.write(&Composite {
                tenant: tenant.into(),
                n,
                value: "x".into(),
            })
            .unwrap();
        }
        let row = Composite {
            tenant: "a".into(),
            n: 1,
            value: "new".into(),
        };
        db.write(&row).unwrap();
        let key = [V::Text("a".into()), V::Integer(1)];
        assert_eq!(
            BlockingStorage::<Composite>::read(&db, &key).unwrap(),
            Some(row)
        );
        assert_eq!(
            BlockingStorage::<Composite>::read_all(&db).unwrap().len(),
            3
        );
        assert!(BlockingStorage::<Composite>::delete(&db, &key).unwrap());
        assert!(!BlockingStorage::<Composite>::delete(&db, &key).unwrap());
        assert!(BlockingStorage::<Scalar>::delete(&db, &[V::Integer(1)]).unwrap());
    })
    .join()
    .unwrap();
}
#[test]
fn raw_view_and_typed_database_share_one_actor_and_commit_order() {
    let (_dir, path) = test_rows::file();
    let db = open(path, test_rows::options()).unwrap();
    let raw = db.writer();
    raw.execute(
        "INSERT INTO composite VALUES (?1,?2,?3)",
        &[
            SqlValue::Integer(1),
            SqlValue::Text("raw".into()),
            SqlValue::Text("a".into()),
        ],
    )
    .unwrap();
    assert_eq!(
        BlockingStorage::<Composite>::read_all(&db).unwrap()[0].value,
        "raw"
    );
    db.write(&Composite {
        tenant: "a".into(),
        n: 1,
        value: "typed".into(),
    })
    .unwrap();
    let actor = raw
        .transaction(|connection| {
            connection.execute("INSERT INTO composite VALUES (2,'after','a')", &[])?;
            Ok(std::thread::current().id())
        })
        .unwrap();
    let again = db
        .writer()
        .transaction(|_| Ok(std::thread::current().id()))
        .unwrap();
    assert_eq!(actor, again);
    let rows = BlockingStorage::<Composite>::read_all(&db).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|r| r.value == "typed"));
}
#[test]
fn options_and_open_policy_are_applied_to_native_connections() {
    let (_dir, path) = test_rows::file();
    let options = crate::SqliteOpenOptions {
        channel_capacity: 3,
        reader_count: 2,
        drain_budget: std::time::Duration::ZERO,
        write_deadline: crate::constants::FAILURE_GUARD,
        busy_timeout: std::time::Duration::from_millis(123),
    };
    let db = open(path, options.clone()).unwrap();
    assert_eq!(db.options(), &options);
    let flags = db.writer().transaction(|conn| {
        // Foreign-key enforcement is tested by execution on the actual writer.
        conn.execute("CREATE TABLE parent(id INTEGER PRIMARY KEY)", &[])?;
        conn.execute("CREATE TABLE child(id INTEGER REFERENCES parent(id))", &[])?;
        conn.execute("INSERT INTO child VALUES (9)", &[])
    });
    assert!(flags.is_err());
    assert!(
        open(
            ":memory:",
            crate::SqliteOpenOptions {
                reader_count: 0,
                ..test_rows::options()
            }
        )
        .is_err()
    );
}

fn open(
    path: impl AsRef<std::path::Path>,
    options: crate::SqliteOpenOptions,
) -> Result<SqliteDatabase, sc_storage::StorageError> {
    let mut db = SqliteDatabase::open(path, options)?;
    test_rows::guard_core(&mut db.core);
    Ok(db)
}
#[test]
fn excessive_channel_capacity_is_a_typed_open_error() {
    let error = SqliteDatabase::open(
        ":memory:",
        crate::SqliteOpenOptions {
            channel_capacity: usize::MAX,
            ..test_rows::options()
        },
    )
    .err()
    .unwrap();
    assert_eq!(error.code(), "DBSQ.OPEN");
}

#[test]
fn native_busy_timeout_overflow_is_a_typed_open_error() {
    let error = SqliteDatabase::open(
        ":memory:",
        crate::SqliteOpenOptions {
            busy_timeout: std::time::Duration::MAX,
            ..test_rows::options()
        },
    )
    .err()
    .unwrap();
    assert_eq!(error.code(), "DBSQ.OPEN");
}
