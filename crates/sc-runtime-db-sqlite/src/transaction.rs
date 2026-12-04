//! Native side of caller-driven transactions. No future runs on these threads.
use crate::{
    SqliteWriterError,
    batch::Completion,
    reply::ReplySlot,
    writer::ops::{ReadOp, ReadOutput, WriteOp},
};
use rusqlite::{Connection, Savepoint, Transaction, TransactionBehavior};
use tokio::sync::mpsc;

pub(crate) struct Begin {
    pub(crate) commands: mpsc::Receiver<Command>,
    pub(crate) ready: ReplySlot<Result<bool, sc_storage::StorageError>>,
    pub(crate) schema: Option<crate::schema::Change>,
}
pub(crate) enum Command {
    Read(ReadOp, ReplySlot<ReadOutput>),
    Write(WriteOp, ReplySlot<u64>),
    Commit(ReplySlot<()>),
    SchemaCommit(ReplySlot<Result<(), sc_storage::StorageError>>),
    Rollback(ReplySlot<()>),
}
impl Command {
    pub(crate) fn accept(&self) {
        match self {
            Self::Read(_, reply) => reply.accept(),
            Self::Write(_, reply) => reply.accept(),
            Self::Commit(reply) | Self::Rollback(reply) => reply.accept(),
            Self::SchemaCommit(reply) => reply.accept(),
        }
    }
}
pub(crate) fn serve(transaction: &mut Transaction<'_>, begin: Begin) -> Option<Completion> {
    let Begin {
        mut commands,
        ready,
        mut schema,
    } = begin;
    if ready.is_closed() {
        return None;
    }
    let mut savepoint = match transaction.savepoint() {
        Ok(savepoint) => savepoint,
        Err(error) => {
            ready.send(Err(SqliteWriterError::sqlite(error)));
            return None;
        }
    };
    let active = match schema
        .as_ref()
        .map(|change| change.start(&savepoint))
        .transpose()
    {
        Ok(active) => active.unwrap_or(true),
        Err(error) => {
            ready.send(Ok(Err(error)));
            return None;
        }
    };
    if !active {
        schema = None;
    }
    ready.send(Ok(Ok(active)));
    while let Some(command) = commands.blocking_recv() {
        command.accept();
        match command {
            Command::Read(op, reply) => {
                if !reply.is_closed() {
                    reply.send(op.execute(&savepoint));
                }
            }
            Command::Write(op, reply) => {
                if !reply.is_closed() {
                    reply.send(execute(&mut savepoint, &op));
                }
            }
            Command::SchemaCommit(reply) => {
                if reply.is_closed() {
                    return None;
                }
                let result = schema
                    .as_ref()
                    .map(|change| change.finish(&savepoint))
                    .transpose();
                let result = result.and_then(|_| {
                    savepoint
                        .commit()
                        .map_err(|e| crate::schema::schema_error(SqliteWriterError::commit(e)))
                });
                return Some(reply.completion(Ok(result)));
            }
            Command::Commit(reply) => {
                if reply.is_closed() {
                    return None;
                }
                let result = savepoint.commit().map_err(SqliteWriterError::commit);
                return Some(reply.completion(result));
            }
            Command::Rollback(reply) => {
                let result = savepoint
                    .rollback()
                    .and_then(|()| savepoint.commit())
                    .map_err(SqliteWriterError::sqlite);
                return Some(reply.completion(result));
            }
        }
    }
    // Dropping the last command sender cancels the producer. RAII rolls back.
    None
}
fn execute(savepoint: &mut Savepoint<'_>, op: &WriteOp) -> Result<u64, SqliteWriterError> {
    let statement = savepoint.savepoint().map_err(SqliteWriterError::sqlite)?;
    let count = op.execute(&statement)?;
    if op.stored(count) {
        statement.commit().map_err(SqliteWriterError::commit)?;
    }
    Ok(count)
}
pub(crate) fn read_only(connection: &Connection, begin: Begin) {
    let mut transaction =
        match Transaction::new_unchecked(connection, TransactionBehavior::Deferred) {
            Ok(transaction) => transaction,
            Err(error) => {
                begin.ready.send(Err(SqliteWriterError::sqlite(error)));
                return;
            }
        };
    let completion = serve(&mut transaction, begin);
    let error = transaction.commit().err().map(SqliteWriterError::commit);
    if let Some(reply) = completion {
        reply(error.as_ref());
    }
}
