//! Native side of caller-driven transactions. No future runs on these threads.
use crate::error::{commit_error as commit, writer_error as sqlite};
use crate::{
    reply::ReplySlot,
    writer::ops::{ReadOp, ReadOutput, WriteOp},
};
#[cfg(feature = "async")]
use rusqlite::{Connection, TransactionBehavior};
use rusqlite::{Savepoint, Transaction};
use sc_storage::{StorageError, StorageErrorKind};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::mpsc;
mod bridge;
#[cfg(feature = "async")]
pub(crate) use bridge::Bridge;
pub(crate) use bridge::Owner;
pub(crate) type Completion = Box<dyn FnOnce(Option<&StorageError>) + Send>;

pub(crate) struct Begin {
    pub(crate) commands: mpsc::Receiver<Command>,
    pub(crate) ready: ReplySlot<Result<bool, sc_storage::StorageError>>,
    pub(crate) aborted: Arc<AtomicBool>,
}
pub(crate) struct Driver {
    pub(crate) sender: mpsc::Sender<Command>,
    pub(crate) aborted: Arc<AtomicBool>,
}
impl Driver {
    pub(crate) fn channels(
        capacity: usize,
        ready: ReplySlot<Result<bool, StorageError>>,
    ) -> (Begin, Self) {
        let (sender, commands) = mpsc::channel(capacity);
        let aborted = Arc::new(AtomicBool::new(false));
        (
            Begin {
                commands,
                ready,
                aborted: Arc::clone(&aborted),
            },
            Self { sender, aborted },
        )
    }
    pub(crate) fn aborted(&self) -> bool {
        self.aborted.load(Ordering::Acquire)
    }
}
#[derive(Debug)]
pub(crate) enum Terminal {
    Finished,
    EngineAborted,
}
pub(crate) enum Command {
    Read(ReadOp, ReplySlot<ReadOutput>),
    Write(WriteOp, ReplySlot<u64>),
    Commit(ReplySlot<()>),
    Rollback(ReplySlot<Terminal>),
}
impl Command {
    fn fail(self, error: &StorageError) -> Option<Completion> {
        match self {
            Self::Read(_, reply) => reply.send(Err(error.clone())),
            Self::Write(_, reply) => reply.send(Err(error.clone())),
            Self::Commit(reply) => {
                return Some(reply.completion(Err(error.clone())));
            }
            Self::Rollback(reply) => {
                // The actor already observed SQLite's auto-rollback.
                return Some(Box::new(move |_| reply.send(Ok(Terminal::EngineAborted))));
            }
        }
        None
    }
    pub(crate) fn accept(&self) {
        match self {
            Self::Read(_, reply) => reply.accept(),
            Self::Write(_, reply) => reply.accept(),
            Self::Commit(reply) => reply.accept(),
            Self::Rollback(reply) => reply.accept(),
        }
    }
}
pub(crate) fn serve(transaction: &mut Transaction<'_>, begin: Begin) -> Option<Completion> {
    let Begin {
        mut commands,
        ready,
        aborted,
    } = begin;
    let mut savepoint = match transaction.savepoint() {
        Ok(savepoint) => savepoint,
        Err(error) => {
            ready.send(Err(sqlite(error)));
            return None;
        }
    };
    ready.send(Ok(Ok(true)));
    let mut abort_error: Option<StorageError> = None;
    while let Some(command) = commands.blocking_recv() {
        command.accept();
        if let Some(error) = &abort_error {
            if let Some(reply) = command.fail(error) {
                return Some(reply);
            }
            continue;
        }
        match command {
            Command::Read(op, reply) => {
                let result = read(&mut savepoint, &op);
                if savepoint.is_autocommit() {
                    abort_error = result.as_ref().err().cloned();
                    aborted.store(true, Ordering::Release);
                }
                reply.send(result);
            }
            Command::Write(op, reply) => {
                let result = execute(&mut savepoint, &op);
                if savepoint.is_autocommit() {
                    abort_error = result.as_ref().err().cloned();
                    aborted.store(true, Ordering::Release);
                }
                reply.send(result);
            }
            Command::Commit(reply) => {
                let result = savepoint.commit().map_err(commit);
                return Some(reply.completion(result));
            }
            Command::Rollback(reply) => {
                let result = savepoint
                    .rollback()
                    .and_then(|()| savepoint.commit())
                    .map_err(sqlite);
                return Some(reply.completion(result.map(|()| Terminal::Finished)));
            }
        }
    }
    // Dropping the last command sender cancels the producer. RAII rolls back.
    None
}
pub(crate) fn read(savepoint: &mut Savepoint<'_>, op: &ReadOp) -> Result<ReadOutput, StorageError> {
    let statement = savepoint.savepoint().map_err(sqlite)?;
    let result = op.execute(&statement)?;
    statement.commit().map_err(commit)?;
    Ok(result)
}
pub(crate) fn execute(savepoint: &mut Savepoint<'_>, op: &WriteOp) -> Result<u64, StorageError> {
    let statement = savepoint.savepoint().map_err(sqlite)?;
    let count = crate::writer::ops::execute(op, &statement)?;
    statement.commit().map_err(commit)?;
    Ok(count)
}
#[cfg(feature = "async")]
pub(crate) fn read_only(connection: &Connection, begin: Begin) {
    let mut transaction =
        match Transaction::new_unchecked(connection, TransactionBehavior::Deferred) {
            Ok(transaction) => transaction,
            Err(error) => {
                begin.ready.send(Err(sqlite(error)));
                return;
            }
        };
    let completion = serve(&mut transaction, begin);
    let error = transaction.commit().err().map(commit);
    if let Some(reply) = completion {
        reply(error.as_ref());
    }
}

pub(crate) fn closed() -> StorageError {
    crate::error::failure(
        StorageErrorKind::Closed,
        crate::constants::CODE_CHANNEL_CLOSED,
        "sqlite transaction channel closed",
    )
}

/// A failed terminal rollback is not a retryable producer conflict.
pub(crate) fn finish_result<T>(
    result: Result<T, StorageError>,
    terminal: Result<Terminal, StorageError>,
) -> Result<T, StorageError> {
    match terminal {
        Ok(_) => result.map_err(|cause| {
            if cause.kind() == StorageErrorKind::Conflict {
                return cause;
            }
            StorageError::new(
                StorageErrorKind::RolledBack,
                cause.code(),
                cause.to_string(),
                cause.retryable(),
                cause.recovery(),
            )
            .with_source(cause)
        }),
        Err(error) if result.is_err() => Err(StorageError::new(
            StorageErrorKind::Other,
            "DBSQ.ROLLBACK_UNCERTAIN",
            "transaction rollback did not complete",
            false,
            "Reconcile the transaction before retrying.",
        )
        .with_source(error)),
        Err(error) => Err(error),
    }
}

pub(crate) fn retry(error: &StorageError, attempts: &mut usize) -> bool {
    *attempts += 1;
    error.kind() == StorageErrorKind::Conflict && *attempts < 5
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmed_rollback_retains_cause_and_conflict_retry() {
        use std::error::Error;
        for terminal in [Terminal::Finished, Terminal::EngineAborted] {
            let cause = StorageError::new(
                StorageErrorKind::Other,
                "TEST.CAUSE",
                "producer refusal",
                false,
                "inspect",
            );
            let error = finish_result::<()>(Err(cause), Ok(terminal)).unwrap_err();
            assert_eq!(error.kind(), StorageErrorKind::RolledBack);
            let cause = error
                .source()
                .unwrap()
                .downcast_ref::<StorageError>()
                .unwrap();
            assert_eq!(cause.kind(), StorageErrorKind::Other);
            assert_eq!(cause.code(), "TEST.CAUSE");
            assert!(!retry(&error, &mut 0));
        }
        let conflict = StorageError::new(
            StorageErrorKind::Conflict,
            "TEST.CONFLICT",
            "conflict",
            true,
            "retry",
        );
        let error = finish_result::<()>(Err(conflict), Ok(Terminal::Finished)).unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Conflict);
        assert!(retry(&error, &mut 0));
        assert!(!retry(&error, &mut 4));
    }
    #[test]
    fn failed_rollback_overrides_producer_refusal_and_cannot_be_retried() {
        use std::error::Error;
        let failure = |kind, code| StorageError::new(kind, code, code, false, "inspect");
        let result: Result<(), _> = finish_result(
            Err(failure(StorageErrorKind::Other, "TEST.REFUSED")),
            Err(failure(StorageErrorKind::Conflict, "TEST.ROLLBACK")),
        );
        let error = result.unwrap_err();
        assert_eq!(error.code(), "DBSQ.ROLLBACK_UNCERTAIN");
        assert!(
            error
                .source()
                .unwrap()
                .to_string()
                .contains("TEST.ROLLBACK")
        );
        assert!(!retry(&error, &mut 0));
    }
    #[test]
    fn writer_ops_execute_rejects_unstored_row_before_transaction_statement_commit() {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        connection.execute_batch("CREATE TABLE composite(n INTEGER,value TEXT,tenant TEXT COLLATE NOCASE,PRIMARY KEY(tenant,n)); INSERT INTO composite VALUES(1,'preserve','a'); CREATE TABLE audit(tenant TEXT); CREATE TRIGGER attempted BEFORE INSERT ON composite BEGIN INSERT INTO audit VALUES(new.tenant); END").unwrap();
        let mut transaction = connection.transaction().unwrap();
        let mut unit = transaction.savepoint().unwrap();
        let row = sc_storage::RowDescription {
            table: "composite",
            columns: &["n", "value", "tenant"],
            key_columns: &["tenant", "n"],
        };
        let op = WriteOp::from_description(
            row,
            vec![
                sc_storage::StorageValue::Integer(1),
                sc_storage::StorageValue::Text("refused".into()),
                sc_storage::StorageValue::Text("A".into()),
            ],
            false,
        );
        {
            let statement = unit.savepoint().unwrap();
            let error = crate::writer::ops::execute(&op, &statement).unwrap_err();
            assert_eq!(error.kind(), StorageErrorKind::Constraint);
            assert!(error.to_string().contains("row was not stored"));
        }
        assert_eq!(
            execute(&mut unit, &op).unwrap_err().kind(),
            StorageErrorKind::Constraint
        );
        assert_eq!(
            unit.query_row("SELECT COUNT(*) FROM audit", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            0
        );
        let op = WriteOp::from_description(
            row,
            vec![
                sc_storage::StorageValue::Integer(1),
                sc_storage::StorageValue::Text("committed".into()),
                sc_storage::StorageValue::Text("b".into()),
            ],
            false,
        );
        execute(&mut unit, &op).unwrap();
        unit.commit().unwrap();
        transaction.commit().unwrap();
        assert_eq!(
            connection
                .query_row("SELECT COUNT(*) FROM audit", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            connection
                .query_row("SELECT value FROM composite WHERE tenant='a'", [], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap(),
            "preserve"
        );
    }
}
