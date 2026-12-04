//! The producer stays on its caller's task; native threads execute typed messages.
use super::SqliteDatabase;
use crate::{
    SharedDb, SqliteWriterError,
    reply::ReplySlot,
    transaction::{Begin, Bridge, Command, closed, native_error},
    writer::ops::{ReadKind, ReadOp, ReadOutput, WriteOp, count, written},
};
use sc_storage::{
    AtomicStorage, Filter, Order, RowDescription, StorageError, StorageErrorKind, StorageValue,
    Transaction, TransactionDriver, TransactionFuture, TransactionMode, TransactionSpec,
};
use std::{
    future::Future,
    num::NonZeroU32,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{mpsc, oneshot};
pub(super) struct Driver {
    sender: mpsc::Sender<Command>,
    aborted: Arc<AtomicBool>,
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
        let (reply, waiting) = ReplySlot::channel(sender);
        self.sender
            .send(command(reply))
            .await
            .map_err(|_| closed())?;
        after_send();
        // A consumed finish closes the native receiver before outer commit replies.
        // An orphaned late-permit send has no acceptance and must still fail closed.
        if self.sender.is_closed() && !waiting.load(Ordering::Acquire) {
            return Err(closed());
        }
        receiver.await.map_err(|_| closed())?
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
    fn transaction_aborted(&self, _: &StorageError) -> bool {
        self.aborted.load(Ordering::Acquire)
    }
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
                    ReadKind::Where(filter.clone(), order.clone(), limit.get()),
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
        if spec.mode() == TransactionMode::ReadOnly {
            read_with_expiry(
                self,
                spec,
                producer,
                expires(self.read_pool.request_deadline()),
            )
            .await
        } else {
            writer_transaction(
                self,
                spec,
                producer,
                expires(crate::SQLITE_WRITER_REPLY_TIMEOUT),
                || expires(crate::SQLITE_WRITER_REPLY_TIMEOUT),
            )
            .await
        }
    }
}
pub(super) type Ready = oneshot::Receiver<Result<Result<bool, StorageError>, StorageError>>;

pub(super) fn begin(capacity: usize) -> (Begin, Ready, Arc<AtomicBool>, Driver) {
    let (sender, receiver) = oneshot::channel();
    let (ready, waiting) = ReplySlot::channel(sender);
    let (sender, commands) = mpsc::channel(capacity);
    let aborted = Arc::new(AtomicBool::new(false));
    (
        Begin {
            commands,
            ready,
            aborted: Arc::clone(&aborted),
        },
        receiver,
        waiting,
        Driver { sender, aborted },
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
    ready.await.map_err(|_| closed())???;
    let result = {
        let mut handle = Transaction::new(&mut driver, spec.mode());
        let result = producer(&mut handle).await;
        handle.finish(result)
    };
    let finished = driver.finish(result.is_ok()).await;
    result.and_then(|value| finished.map(|()| value))
}
async fn writer_transaction<R, F, E>(
    db: &SharedDb,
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
    let (begin, ready, _waiting, driver) = begin(crate::writer::CHANNEL_CAPACITY);
    submit_begin(db, begin, admission_expiry).await?;
    race(
        producer_run(driver, ready, spec, producer),
        reply_expiry(),
        deadline(spec.mode()),
    )
    .await?
}
pub(super) async fn submit_begin(
    db: &SharedDb,
    begin: Begin,
    admission_expiry: impl Future<Output = ()>,
) -> Result<(), StorageError> {
    let bridge = db
        .transaction_bridge
        .get_or_init(|| Bridge::start(db).map_err(Arc::new))
        .as_ref()
        .map_err(|e| native_error(SqliteWriterError::open(Arc::clone(e))))?;
    let sender = bridge.sender.as_ref().ok_or_else(closed)?;
    race(
        sender.send(begin),
        admission_expiry,
        native_error(SqliteWriterError::QueueFull),
    )
    .await?
    .map_err(|_| closed())
}
async fn read_with_expiry<R, F>(
    db: &SharedDb,
    spec: &TransactionSpec,
    producer: F,
    expiry: impl Future<Output = ()>,
) -> Result<R, StorageError>
where
    R: Send,
    F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
{
    let run = async {
        if db.target_path().is_none() {
            writer_transaction(
                db,
                spec,
                producer,
                std::future::pending(),
                std::future::pending::<()>,
            )
            .await
        } else {
            let (begin, ready, _waiting, driver) = begin(crate::writer::CHANNEL_CAPACITY);
            let reader =
                db.read_with_deadline_async(db.read_pool.request_deadline(), move |connection| {
                    crate::transaction::read_only(connection, begin);
                    Ok(())
                });
            let produce = producer_run(driver, ready, spec, producer);
            let (read, produced) = tokio::join!(reader, produce);
            read.map_err(|error| super::storage_error(error, None, false))?;
            produced
        }
    };
    race(run, expiry, deadline(spec.mode())).await?
}
fn deadline(mode: TransactionMode) -> StorageError {
    let error = native_error(SqliteWriterError::DeadlineExceeded);
    if mode == TransactionMode::ReadWrite {
        StorageError::new(
            StorageErrorKind::Timeout,
            error.code(),
            error.to_string(),
            false,
            error.recovery(),
        )
    } else {
        error
    }
}
async fn expires(budget: std::time::Duration) {
    let _ = tokio::time::timeout(budget, std::future::pending::<()>()).await;
}
async fn race<T>(
    future: impl Future<Output = T>,
    expiry: impl Future<Output = ()>,
    error: StorageError,
) -> Result<T, StorageError> {
    tokio::select! { biased; value=future=>Ok(value),()=expiry=>Err(error), }
}
#[cfg(test)]
mod tests;
