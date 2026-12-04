#![cfg(test)]
use super::*;

const SCHEMA: &str = "CREATE TABLE item(id INTEGER PRIMARY KEY); CREATE TRIGGER abort_write BEFORE INSERT ON item WHEN NEW.id = -1 BEGIN SELECT RAISE(ROLLBACK, 'engine abort'); END";

#[test]
fn execute_batch_restarts_after_engine_rollback_and_commits_other_jobs() {
    let mut connection = Connection::open_in_memory().unwrap();
    connection.execute_batch(SCHEMA).unwrap();
    let mut results = Vec::new();
    let batch = [1, -1, 2]
        .into_iter()
        .map(|id| {
            let (reply, result) = std::sync::mpsc::sync_channel(1);
            results.push(result);
            Job::Execute(ExecuteWork {
                op: WriteOp::Raw {
                    sql: format!("INSERT INTO item VALUES ({id})"),
                    params: vec![],
                },
                reply: ReplySlot::new(reply),
            })
        })
        .collect();
    process_batch(&mut connection, batch);
    let mut results = results.into_iter().map(|r| r.try_recv().unwrap());
    assert_eq!(results.next().unwrap().unwrap(), 1);
    assert!(matches!(
        results.next().unwrap(),
        Err(SqliteWriterError::Sqlite { .. })
    ));
    assert_eq!(results.next().unwrap().unwrap(), 1);
    let rows = connection
        .prepare("SELECT id FROM item ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get::<_, i64>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(rows, [1, 2]);
}

#[test]
fn blocking_body_cannot_write_after_engine_rollback() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("rollback.db");
    Connection::open(&path)
        .unwrap()
        .execute_batch(SCHEMA)
        .unwrap();
    let writer = crate::blocking::SqliteWriter::open(&path)
        .unwrap()
        .with_test_deadline(crate::constants::FAILURE_GUARD);
    let error = writer
        .transaction(|connection| {
            connection.execute("INSERT INTO item VALUES (1)", &[])?;
            let first = connection
                .execute("INSERT INTO item VALUES (-1)", &[])
                .unwrap_err();
            let later = connection
                .execute("INSERT INTO item VALUES (2)", &[])
                .unwrap_err();
            assert_eq!(later.to_string(), first.to_string());
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(
        error,
        SqliteWriterError::Sqlite { .. } | SqliteWriterError::Commit { .. }
    ));
    let reader = Connection::open(path).unwrap();
    assert_eq!(
        reader
            .query_row("SELECT COUNT(*) FROM item", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    writer.execute("INSERT INTO item VALUES (3)", &[]).unwrap();
}
