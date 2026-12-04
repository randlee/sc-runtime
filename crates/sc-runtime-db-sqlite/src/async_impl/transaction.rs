//! The producer stays on its caller's task; native threads execute typed messages.
use super::{SqliteDatabase, submit};
use crate::{
    SqliteWriterError,
    batch::Job,
    core::{Core, storage_error},
    reader_pool::ReadWork,
    reply::{ReplySlot, Sender},
    transaction::{Begin, Command},
    writer::ops::{ReadKind, ReadOp, ReadOutput, WriteOp, count, written},
};
use sc_storage::{
    AtomicStorage, Filter, Order, RowDescription, StorageError, StorageErrorKind, StorageValue,
    Transaction, TransactionDriver, TransactionFuture, TransactionMode, TransactionSpec,
};
use std::{future::Future, num::NonZeroU32};
use tokio::sync::{mpsc, oneshot};

pub(super) struct Driver {
    sender: mpsc::Sender<Command>,
}
impl Driver {
    pub(super) async fn call<T>(
        &mut self,
        command: impl FnOnce(ReplySlot<T>) -> Command,
    ) -> Result<T, StorageError> {
        self.call_after_send(command, || {}).await
    }
    async fn call_after_send<T>(
        &mut self,
        command: impl FnOnce(ReplySlot<T>) -> Command,
        after_send: impl FnOnce(),
    ) -> Result<T, StorageError> {
        let (sender, receiver) = oneshot::channel();
        let (reply, waiting) = ReplySlot::channel(Sender::Async(sender));
        self.sender
            .send(command(reply))
            .await
            .map_err(|_| storage_error(SqliteWriterError::ChannelClosed))?;
        after_send();
        // A consumed finish closes the native receiver before outer commit replies.
        // An orphaned late-permit send has no acceptance and must still fail closed.
        if self.sender.is_closed() && !waiting.accepted() {
            return Err(storage_error(SqliteWriterError::ChannelClosed));
        }
        receiver
            .await
            .map_err(|_| storage_error(SqliteWriterError::ChannelClosed))?
            .map_err(storage_error)
    }
    async fn read(
        &mut self,
        row: RowDescription,
        kind: ReadKind,
    ) -> Result<ReadOutput, StorageError> {
        self.call(|reply| Command::Read(ReadOp::from_description(row, kind), reply))
            .await
    }
    async fn finish(&mut self, commit: bool) -> Result<(), StorageError> {
        self.call(|reply| {
            if commit {
                Command::Commit(reply)
            } else {
                Command::Rollback(reply)
            }
        })
        .await
    }
}
impl TransactionDriver for Driver {
    fn read<'a>(
        &'a mut self,
        row: RowDescription,
        key: &'a [StorageValue],
    ) -> TransactionFuture<'a, Option<Vec<StorageValue>>> {
        Box::pin(async move {
            rows(self.read(row, ReadKind::Key(key.to_vec())).await?).map(|mut rows| rows.pop())
        })
    }
    fn write<'a>(
        &'a mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> TransactionFuture<'a, ()> {
        Box::pin(async move {
            written(
                self.call(|reply| {
                    Command::Write(WriteOp::from_description(row, values, false), reply)
                })
                .await?,
            )
        })
    }
    fn insert<'a>(
        &'a mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> TransactionFuture<'a, ()> {
        Box::pin(async move {
            written(
                self.call(|reply| {
                    Command::Write(WriteOp::from_description(row, values, true), reply)
                })
                .await?,
            )
        })
    }
    fn delete<'a>(
        &'a mut self,
        row: RowDescription,
        key: &'a [StorageValue],
    ) -> TransactionFuture<'a, bool> {
        Box::pin(async move {
            self.call(|reply| Command::Write(WriteOp::delete_description(row, key.to_vec()), reply))
                .await
                .map(|changed| changed > 0)
        })
    }
    fn read_where<'a>(
        &'a mut self,
        row: RowDescription,
        filter: &'a Filter,
        order: &'a Order,
        limit: NonZeroU32,
    ) -> TransactionFuture<'a, Vec<Vec<StorageValue>>> {
        Box::pin(async move {
            rows(
                self.read(
                    row,
                    ReadKind::Where(filter.clone(), order.clone(), limit.get().min(1000)),
                )
                .await?,
            )
        })
    }
    fn count<'a>(
        &'a mut self,
        row: RowDescription,
        filter: &'a Filter,
    ) -> TransactionFuture<'a, u64> {
        Box::pin(async move { count(self.read(row, ReadKind::Count(filter.clone())).await?) })
    }
}
fn rows(output: ReadOutput) -> Result<Vec<Vec<StorageValue>>, StorageError> {
    match output {
        ReadOutput::Rows(rows) => Ok(rows),
        ReadOutput::Count(_) => Err(crate::writer::ops::invalid_value("expected rows")),
    }
}
fn transaction_error(error: SqliteWriterError, mode: TransactionMode) -> StorageError {
    if matches!(error, SqliteWriterError::DeadlineExceeded) && mode == TransactionMode::ReadWrite {
        StorageError::new(
            StorageErrorKind::Timeout,
            error.code(),
            error.to_string(),
            false,
            error.recovery(),
        )
    } else {
        storage_error(error)
    }
}

impl AtomicStorage for SqliteDatabase {
    async fn transaction<R, F>(
        &self,
        spec: &TransactionSpec,
        producer: F,
    ) -> Result<R, StorageError>
    where
        R: Send,
        F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
    {
        let budget = self.core.writer.options.write_deadline;
        if spec.mode() == TransactionMode::ReadOnly {
            read_with_expiry(
                &self.core,
                spec,
                producer,
                submit::expires(self.core.read_deadline),
            )
            .await
        } else {
            writer_transaction(&self.core, spec, producer, submit::expires(budget), || {
                submit::expires(budget)
            })
            .await
        }
    }
}

pub(super) type Ready = oneshot::Receiver<Result<Result<bool, StorageError>, SqliteWriterError>>;

pub(super) fn begin(capacity: usize) -> (Begin, Ready, crate::reply::Waiting, Driver) {
    let (sender, receiver) = oneshot::channel();
    let (ready, waiting) = ReplySlot::channel(Sender::Async(sender));
    let (sender, commands) = mpsc::channel(capacity);
    (
        Begin {
            commands,
            ready,
            schema: None,
        },
        receiver,
        waiting,
        Driver { sender },
    )
}
async fn producer_run<R, F>(
    mut driver: Driver,
    ready: Ready,
    spec: &TransactionSpec,
    mut producer: F,
) -> Result<R, StorageError>
where
    R: Send,
    F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
{
    ready
        .await
        .map_err(|_| storage_error(SqliteWriterError::ChannelClosed))?
        .map_err(storage_error)??;
    let result = {
        let mut handle = Transaction::new(&mut driver, spec.mode());
        producer(&mut handle).await
    };
    let finished = driver.finish(result.is_ok()).await;
    result.and_then(|value| finished.map(|()| value))
}
async fn writer_transaction<R, F, E>(
    core: &Core,
    spec: &TransactionSpec,
    producer: F,
    admission_expiry: impl Future<Output = ()>,
    reply_expiry: impl FnOnce() -> E,
) -> Result<R, StorageError>
where
    R: Send,
    F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
    E: Future<Output = ()>,
{
    let (begin, ready, _waiting, driver) = begin(core.writer.options.channel_capacity);
    submit_begin(core, begin, admission_expiry).await?;
    submit::race(
        producer_run(driver, ready, spec, producer),
        reply_expiry(),
        SqliteWriterError::DeadlineExceeded,
    )
    .await
    .map_err(|e| transaction_error(e, spec.mode()))?
}
pub(super) async fn submit_begin(
    core: &Core,
    begin: Begin,
    admission_expiry: impl Future<Output = ()>,
) -> Result<(), StorageError> {
    let sender = core.writer.sender().map_err(storage_error)?;
    let permit = submit::race(
        sender.reserve(),
        admission_expiry,
        SqliteWriterError::QueueFull,
    )
    .await
    .map_err(storage_error)?
    .map_err(|_| storage_error(SqliteWriterError::ChannelClosed))?;
    {
        #[cfg(test)]
        let mut queued = core.writer.queued.lock();
        submit::send_reserved(sender, permit, Job::Begin(begin)).map_err(storage_error)?;
        #[cfg(test)]
        core.writer.queued.accept(&mut queued);
    }
    Ok(())
}
async fn read_transaction<R, F>(
    core: &Core,
    spec: &TransactionSpec,
    producer: F,
) -> Result<R, StorageError>
where
    R: Send,
    F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
{
    let (begin, ready, _waiting, driver) = begin(core.writer.options.channel_capacity);
    let pool = core
        .readers
        .as_ref()
        .ok_or_else(|| storage_error(SqliteWriterError::ChannelClosed))?;
    let sender = pool.sender().map_err(storage_error)?;
    sender
        .send(ReadWork::Begin(begin))
        .await
        .map_err(|_| storage_error(SqliteWriterError::ChannelClosed))?;
    crate::reply::ensure_open(sender).map_err(storage_error)?;
    producer_run(driver, ready, spec, producer).await
}

async fn read_with_expiry<R, F>(
    core: &Core,
    spec: &TransactionSpec,
    producer: F,
    expiry: impl Future<Output = ()>,
) -> Result<R, StorageError>
where
    R: Send,
    F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
{
    let run = async {
        if core.readers.is_some() {
            read_transaction(core, spec, producer).await
        } else {
            writer_transaction(
                core,
                spec,
                producer,
                std::future::pending::<()>(),
                std::future::pending::<()>,
            )
            .await
        }
    };
    submit::race(run, expiry, SqliteWriterError::DeadlineExceeded)
        .await
        .map_err(|e| transaction_error(e, spec.mode()))?
}
#[cfg(test)]
mod tests;
