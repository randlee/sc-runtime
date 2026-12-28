//! Native side of caller-driven transactions. No future runs on these threads.
use crate::error::{commit_error as commit, writer_error as sqlite};
use crate::{
    reply::ReplySlot,
    writer::ops::{ReadOp, ReadOutput, WriteOp},
};
use rusqlite::{Savepoint, Transaction};
use sc_error::Error as StorageError;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::mpsc;
mod bridge;
#[cfg(any(feature = "async", test))]
pub(crate) use bridge::Bridge;
pub(crate) use bridge::Owner;
pub(crate) type Completion = Box<dyn FnOnce(Option<&StorageError>) + Send>;

pub(crate) struct Begin {
    pub(crate) commands: mpsc::Receiver<Command>,
    pub(crate) ready: ReplySlot<Result<bool, sc_error::Error>>,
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

/// A failed terminal rollback is not a retryable producer conflict.
pub(crate) fn finish_result<T>(
    result: Result<T, StorageError>,
    terminal: Result<Terminal, StorageError>,
) -> Result<T, StorageError> {
    match terminal {
        Ok(_) => result,
        Err(error) if result.is_err() => Err(crate::error::context(
            sc_storage::codes::other("transaction rollback did not complete"),
            "DBSQ.ROLLBACK_UNCERTAIN",
            "Reconcile the transaction before retrying.",
        )
        .with_source(error)),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmed_rollback_retains_cause_and_conflict_retry() {
        for terminal in [Terminal::Finished, Terminal::EngineAborted] {
            let cause = sc_storage::codes::other("producer refusal")
                .with_field("adapter_code", "TEST.CAUSE")
                .with_hint("inspect");
            let error = finish_result::<()>(Err(cause), Ok(terminal)).unwrap_err();
            assert_eq!(error.code(), sc_storage::codes::OTHER);
            assert!(
                error
                    .fields()
                    .details
                    .contains(&("adapter_code", "TEST.CAUSE".into()))
            );
            assert!(!sc_storage::retry_conflict(&error, &mut 0));
        }
        let conflict = sc_storage::codes::write_conflict("conflict")
            .with_field("adapter_code", "TEST.CONFLICT")
            .with_hint("retry");
        let error = finish_result::<()>(Err(conflict), Ok(Terminal::Finished)).unwrap_err();
        assert_eq!(error.code(), sc_storage::codes::WRITE_CONFLICT);
        assert!(sc_storage::retry_conflict(&error, &mut 0));
        assert!(!sc_storage::retry_conflict(&error, &mut 4));
    }
    #[test]
    fn failed_rollback_overrides_producer_refusal_and_cannot_be_retried() {
        use std::error::Error;

        let result: Result<(), _> = finish_result(
            Err(sc_storage::codes::other("TEST.REFUSED")),
            Err(sc_storage::codes::write_conflict("TEST.ROLLBACK")),
        );
        let error = result.unwrap_err();
        assert!(
            error
                .fields()
                .details
                .contains(&("adapter_code", "DBSQ.ROLLBACK_UNCERTAIN".into()))
        );
        assert!(
            error
                .source()
                .unwrap()
                .to_string()
                .contains("TEST.ROLLBACK")
        );
        assert!(!sc_storage::retry_conflict(&error, &mut 0));
    }
    #[test]
    fn writer_ops_execute_rejects_unstored_row_before_transaction_statement_commit() {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        connection.execute_batch("CREATE TABLE composite(n INTEGER,value TEXT,tenant TEXT COLLATE NOCASE,PRIMARY KEY(tenant,n)); INSERT INTO composite VALUES(1,'preserve','a'); CREATE TABLE audit(tenant TEXT); CREATE TRIGGER attempted BEFORE INSERT ON composite BEGIN INSERT INTO audit VALUES(new.tenant); END").unwrap();
        let mut transaction = connection.transaction().unwrap();
        let mut unit = transaction.savepoint().unwrap();
        let row = crate::writer::ops::RowType {
            table: "composite",
            columns: &["n", "value", "tenant"],
            keys: &["tenant", "n"],
        };
        let op = WriteOp::Write {
            row: row.clone(),
            values: vec![
                sc_storage::StorageValue::Integer(1),
                sc_storage::StorageValue::Text("refused".into()),
                sc_storage::StorageValue::Text("A".into()),
            ],
        };
        {
            let statement = unit.savepoint().unwrap();
            let error = crate::writer::ops::execute(&op, &statement).unwrap_err();
            assert_eq!(error.code(), sc_storage::codes::CONSTRAINT);
            assert!(error.to_string().contains("row was not stored"));
        }
        assert_eq!(
            execute(&mut unit, &op).unwrap_err().code(),
            sc_storage::codes::CONSTRAINT
        );
        assert_eq!(
            unit.query_row("SELECT COUNT(*) FROM audit", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            0
        );
        let op = WriteOp::Write {
            row: row.clone(),
            values: vec![
                sc_storage::StorageValue::Integer(1),
                sc_storage::StorageValue::Text("committed".into()),
                sc_storage::StorageValue::Text("b".into()),
            ],
        };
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
