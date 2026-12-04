//! Native side of caller-driven transactions. No future runs on these threads.
use crate::{
    SqliteWriterError,
    reply::ReplySlot,
    writer::ops::{ReadOp, ReadOutput, WriteOp},
};
use rusqlite::{Connection, Savepoint, Transaction, TransactionBehavior};
use sc_storage::{StorageError, StorageErrorKind};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::mpsc;
mod bridge;
pub(crate) use bridge::{Bridge, Owner};
pub(crate) type Completion = Box<dyn FnOnce(Option<&StorageError>) + Send>;

pub(crate) struct Begin {
    pub(crate) commands: mpsc::Receiver<Command>,
    pub(crate) ready: ReplySlot<Result<bool, sc_storage::StorageError>>,
    pub(crate) aborted: Arc<AtomicBool>,
}
pub(crate) enum Command {
    Read(ReadOp, ReplySlot<ReadOutput>),
    Write(WriteOp, ReplySlot<u64>),
    Commit(ReplySlot<()>),
    Rollback(ReplySlot<()>),
}
impl Command {
    fn fail(self, error: &StorageError) -> Option<Completion> {
        match self {
            Self::Read(_, reply) => reply.send(Err(error.clone())),
            Self::Write(_, reply) => reply.send(Err(error.clone())),
            Self::Commit(reply) | Self::Rollback(reply) => {
                return Some(reply.completion(Err(error.clone())));
            }
        }
        None
    }
    pub(crate) fn accept(&self) {
        match self {
            Self::Read(_, reply) => reply.accept(),
            Self::Write(_, reply) => reply.accept(),
            Self::Commit(reply) | Self::Rollback(reply) => reply.accept(),
        }
    }
}
pub(crate) fn serve(transaction: &mut Transaction<'_>, begin: Begin) -> Option<Completion> {
    let Begin {
        mut commands,
        ready,
        aborted,
    } = begin;
    if ready.is_closed() {
        return None;
    }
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
                if !reply.is_closed() {
                    let result = op.execute(&savepoint).map_err(native_error);
                    if savepoint.is_autocommit() {
                        abort_error = result.as_ref().err().cloned();
                        aborted.store(true, Ordering::Release);
                    }
                    reply.send(result);
                }
            }
            Command::Write(op, reply) => {
                if !reply.is_closed() {
                    let result = execute(&mut savepoint, &op);
                    if savepoint.is_autocommit() {
                        abort_error = result.as_ref().err().cloned();
                        aborted.store(true, Ordering::Release);
                    }
                    reply.send(result);
                }
            }
            Command::Commit(reply) => {
                if reply.is_closed() {
                    return None;
                }
                let result = savepoint.commit().map_err(commit);
                return Some(reply.completion(result));
            }
            Command::Rollback(reply) => {
                let result = savepoint
                    .rollback()
                    .and_then(|()| savepoint.commit())
                    .map_err(sqlite);
                return Some(reply.completion(result));
            }
        }
    }
    // Dropping the last command sender cancels the producer. RAII rolls back.
    None
}
fn execute(savepoint: &mut Savepoint<'_>, op: &WriteOp) -> Result<u64, StorageError> {
    let statement = savepoint.savepoint().map_err(sqlite)?;
    let count = op.execute(&statement).map_err(native_error)?;
    if op.stored(count) {
        statement.commit().map_err(commit)?;
    }
    Ok(count)
}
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
    native_error(SqliteWriterError::ChannelClosed)
}
fn sqlite(error: rusqlite::Error) -> StorageError {
    native_error(SqliteWriterError::sqlite(error))
}
fn commit(error: rusqlite::Error) -> StorageError {
    native_error(SqliteWriterError::commit(error))
}
pub(crate) fn native_error(error: SqliteWriterError) -> StorageError {
    let kind = crate::error::writer_kind(&error).unwrap_or(StorageErrorKind::Other);
    let code = error.code();
    StorageError::new(
        kind,
        code,
        error.to_string(),
        crate::error::retryable(code),
        error.recovery(),
    )
    .with_source(error)
}
