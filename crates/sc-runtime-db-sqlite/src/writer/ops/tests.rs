use super::*;
use crate::test_rows::{SCHEMA, Scalar, scalar};
use rusqlite::StatementStatus;
use std::rc::Rc;

fn database() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    connection.execute_batch(SCHEMA).unwrap();
    connection
}
fn runs(connection: &Connection, sql: &str) -> i32 {
    connection
        .prepare_cached(sql)
        .unwrap()
        .get_status(StatementStatus::Run)
}

#[test]
fn typed_writes_deletes_and_raw_execution_reuse_prepared_statements() {
    let connection = database();
    let row = RowType::of::<Scalar>().unwrap();
    let sql = row.statements();
    for id in 1..=2 {
        assert_eq!(
            WriteOp::write(&scalar(id, Some("payload")))
                .unwrap()
                .execute(&connection)
                .unwrap(),
            1
        );
        assert!(Rc::ptr_eq(
            &sql,
            &RowType::of::<Scalar>().unwrap().statements()
        ));
    }
    assert_eq!(runs(&connection, &sql.write), 2);
    for id in 1..=2 {
        assert_eq!(
            WriteOp::delete::<Scalar>(&[StorageValue::Integer(id)])
                .unwrap()
                .execute(&connection)
                .unwrap(),
            1
        );
    }
    assert_eq!(runs(&connection, &sql.delete), 2);
    for value in ["first", "second"] {
        assert_eq!(
            crate::batch::execute_sql(
                &connection,
                "INSERT INTO composite VALUES (1, ?, 'tenant')",
                &[SqlValue::Text(value.into())]
            )
            .unwrap(),
            1
        );
        connection.execute_batch("DELETE FROM composite").unwrap();
    }
    assert_eq!(
        runs(&connection, "INSERT INTO composite VALUES (1, ?, 'tenant')"),
        2
    );
}

#[test]
fn keyed_all_filtered_and_count_reads_reuse_prepared_statements() {
    let connection = database();
    WriteOp::write(&scalar(1, Some("payload")))
        .unwrap()
        .execute(&connection)
        .unwrap();
    let sql = RowType::of::<Scalar>().unwrap().statements();
    for _ in 0..2 {
        for kind in [ReadKind::Key(vec![StorageValue::Integer(1)]), ReadKind::All] {
            let rows = decode::<Scalar>(
                ReadOp::new::<Scalar>(kind)
                    .unwrap()
                    .execute(&connection)
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(rows, [scalar(1, Some("payload"))]);
        }
        let count = count(
            ReadOp::new::<Scalar>(ReadKind::Count(Filter::new(vec![]).unwrap()))
                .unwrap()
                .execute(&connection)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(count, 1);
        let op = ReadOp::new::<Scalar>(ReadKind::Where(
            Filter::new(vec![]).unwrap(),
            Order::new::<Scalar>("id", false).unwrap(),
            10,
        ))
        .unwrap();
        assert_eq!(
            decode::<Scalar>(op.execute(&connection).unwrap())
                .unwrap()
                .len(),
            1
        );
    }
    assert_eq!(runs(&connection, &sql.key), 2);
    assert_eq!(runs(&connection, &sql.select), 2);
    assert_eq!(runs(&connection, &sql.count), 2);
    let filtered = format!(
        "{} ORDER BY \"id\" COLLATE BINARY ASC,{} LIMIT 10",
        sql.select, sql.ties
    );
    assert_eq!(runs(&connection, &filtered), 2);
}

#[test]
fn sql_cache_distinguishes_column_and_key_shapes_for_the_same_table() {
    let row = RowType::of::<Scalar>().unwrap();
    let first = row.statements();
    assert!(Rc::ptr_eq(&first, &row.statements()));
    let changed_key = RowType {
        keys: &["label\" value"],
        ..row
    }
    .statements();
    let changed_columns = RowType {
        columns: &["id", "score"],
        ..row
    }
    .statements();
    assert!(!Rc::ptr_eq(&first, &changed_key));
    assert!(!Rc::ptr_eq(&first, &changed_columns));
    assert_ne!(first.delete, changed_key.delete);
    assert_ne!(first.select, changed_columns.select);
}

#[test]
fn text_and_blob_bindings_borrow_the_original_payload_buffers() {
    let text = StorageValue::Text("é\0'".repeat(32 * 1024));
    let blob = StorageValue::Blob(vec![255; 128 * 1024]);
    for value in [&text, &blob] {
        let original = match value {
            StorageValue::Text(text) => text.as_bytes(),
            StorageValue::Blob(blob) => blob.as_slice(),
            _ => unreachable!("text/blob fixture"),
        };
        for _ in 0..3 {
            let binding = BoundValue(value);
            let bytes = match binding.to_sql().unwrap() {
                ToSqlOutput::Borrowed(ValueRef::Text(bytes) | ValueRef::Blob(bytes)) => bytes,
                _ => panic!("binding must borrow its source buffer"),
            };
            assert_eq!(bytes.as_ptr(), original.as_ptr());
            assert_eq!(bytes.len(), original.len());
        }
    }
}

#[test]
fn large_owned_payloads_and_text_keys_round_trip_through_borrowed_bindings() {
    use crate::test_rows::Composite;
    let connection = database();
    let mut row = scalar(1, Some(&"é\0'".repeat(32 * 1024)));
    row.bytes = vec![255; 128 * 1024];
    WriteOp::write(&row).unwrap().execute(&connection).unwrap();
    let read = ReadOp::new::<Scalar>(ReadKind::Key(vec![StorageValue::Integer(1)])).unwrap();
    assert_eq!(
        decode::<Scalar>(read.execute(&connection).unwrap()).unwrap(),
        [row]
    );
    let row = Composite {
        tenant: "key'é".repeat(32 * 1024),
        n: 2,
        value: "payload".into(),
    };
    WriteOp::write(&row).unwrap().execute(&connection).unwrap();
    let key = vec![
        StorageValue::Text(row.tenant.clone()),
        StorageValue::Integer(row.n),
    ];
    let read = ReadOp::new::<Composite>(ReadKind::Key(key)).unwrap();
    for _ in 0..2 {
        assert_eq!(
            decode::<Composite>(read.execute(&connection).unwrap())
                .unwrap()
                .as_slice(),
            std::slice::from_ref(&row)
        );
    }
}

#[test]
fn unstored_row_reports_the_sqlite_code_constant() {
    assert!(written(1).is_ok());
    let error = written(0).expect_err("row not stored");
    assert_eq!(error.code(), crate::constants::CODE_SQLITE);
}
