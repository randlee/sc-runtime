#![cfg(test)]

use super::*;
use crate::writer::{batch::process_batch, stmt_cache::WriterStatementCache};

type Reply = tokio::sync::oneshot::Receiver<Result<WriteOpResult, AtmError>>;

pub(super) fn controlled_batch(values: &[(i64, i64)]) -> (Vec<QueuedWrite>, Vec<Reply>) {
    let (sender, mut receiver) = tokio::sync::mpsc::channel(values.len());
    let mut replies = Vec::new();
    for &(id, marker) in values {
        let (reply, receive) = tokio::sync::oneshot::channel();
        sender
            .try_send(WriterMessage::Submit {
                op: Box::new(WriteOp::Raw {
                    sql: "INSERT INTO batch_members(id, marker) VALUES (?1, ?2)".into(),
                    params: vec![id.into(), marker.into()],
                }),
                reply: ReplyTx::Async(reply),
                timing: WriteTiming::new(),
            })
            .expect("preload bounded batch");
        replies.push(receive);
    }
    drop(sender);
    let mut batch = vec![first_queued_write(&mut receiver)];
    let mut shutting_down = false;
    expect_collection_ready(
        Box::pin(collect_batch(
            &mut receiver,
            &mut batch,
            &mut shutting_down,
            BATCH_TIME_BUDGET,
        ))
        .as_mut(),
    );
    assert_eq!(batch.len(), values.len());
    assert!(shutting_down);
    (batch, replies)
}

#[test]
fn engine_rollback_fails_the_entire_collected_batch_and_leaves_writer_usable() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("rollback.sqlite3");
    let target = SharedDbTarget::Path(path.clone());
    let mut connection = SqliteConnection::open(path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE batch_members(id INTEGER PRIMARY KEY, marker INTEGER UNIQUE ON CONFLICT ROLLBACK)",
        )
        .unwrap();
    let mut cache = WriterStatementCache;
    let (batch, replies) = controlled_batch(&[(1, 10), (2, 10), (3, 30)]);
    process_batch(&target, &mut connection, &mut cache, batch);
    let mut errors = Vec::new();
    for mut reply in replies {
        errors.push(
            reply
                .try_recv()
                .expect("process_batch sent every reply before returning")
                .expect_err("no rolled-back member is stored"),
        );
    }
    let count: i64 = connection
        .query_row("SELECT count(*) FROM batch_members", [], |row| row.get(0))
        .unwrap();
    assert_eq!(
        count, 0,
        "later members must not commit outside the aborted batch"
    );
    assert!(connection.is_autocommit());
    assert_eq!(errors[1].kind(), sc_storage::StorageErrorKind::Constraint);
    assert!(
        errors[1]
            .cause()
            .unwrap()
            .contains("UNIQUE constraint failed")
    );
    for error in &errors {
        assert_eq!(
            error, &errors[1],
            "every member receives the originating error"
        );
    }

    let (batch, replies) = controlled_batch(&[(4, 40)]);
    process_batch(&target, &mut connection, &mut cache, batch);
    for mut reply in replies {
        assert_eq!(
            reply
                .try_recv()
                .expect("process_batch sent every reply before returning")
                .unwrap(),
            1
        );
    }
    let id: i64 = connection
        .query_row("SELECT id FROM batch_members", [], |row| row.get(0))
        .unwrap();
    assert_eq!(id, 4);
}

#[test]
fn statement_abort_preserves_other_collected_batch_members() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("abort.sqlite3");
    let target = SharedDbTarget::Path(path.clone());
    let mut connection = SqliteConnection::open(path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE batch_members(id INTEGER PRIMARY KEY, marker INTEGER UNIQUE ON CONFLICT ABORT)",
        )
        .unwrap();
    let (batch, replies) = controlled_batch(&[(1, 10), (2, 10), (3, 30)]);
    process_batch(&target, &mut connection, &mut WriterStatementCache, batch);
    let mut results = Vec::new();
    for mut reply in replies {
        results.push(
            reply
                .try_recv()
                .expect("process_batch sent every reply before returning"),
        );
    }
    assert_eq!(results[0].as_ref().unwrap(), &1);
    assert_eq!(
        results[1].as_ref().unwrap_err().kind(),
        sc_storage::StorageErrorKind::Constraint
    );
    assert_eq!(results[2].as_ref().unwrap(), &1);
    let ids = connection
        .prepare("SELECT id FROM batch_members ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get::<_, i64>(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(ids, [1, 3]);
}
