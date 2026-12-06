//! The producer stays on its caller's task; native threads execute typed messages.

use crate::{
    SharedDb,
    reply::{ReplySlot, Sender},
    transaction::{Begin, Bridge, Command, Driver, closed},
    writer::ops::{ReadKind, ReadOp, ReadOutput, WriteOp, count, rows},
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
#[cfg(test)]
use tokio::sync::mpsc;
use tokio::sync::oneshot;
impl Driver {
    pub(crate) async fn call<T>(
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
    pub(crate) async fn finish(
        &mut self,
        commit: bool,
    ) -> Result<crate::transaction::Terminal, StorageError> {
        if commit {
            self.call(Command::Commit)
                .await
                .map(|()| crate::transaction::Terminal::Finished)
        } else {
            self.call(Command::Rollback).await
        }
    }
}
impl TransactionDriver for Driver {
    fn transaction_aborted(&self, _: &StorageError) -> bool {
        self.aborted()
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
            self.call(|reply| Command::Write(WriteOp::from_description(row, values, false), reply))
                .await
                .map(|_| ())
        })
    }
    fn insert<'a>(
        &'a mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> TransactionFuture<'a, ()> {
        Box::pin(async move {
            self.call(|reply| Command::Write(WriteOp::from_description(row, values, true), reply))
                .await
                .map(|_| ())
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
impl AtomicStorage for SharedDb {
    async fn transaction<R, F>(
        &self,
        spec: &TransactionSpec,
        mut producer: F,
    ) -> Result<R, StorageError>
    where
        R: Send,
        F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
    {
        let mut attempts = 0;
        loop {
            let result = if spec.mode() == TransactionMode::ReadOnly {
                read_with_expiry(
                    self,
                    spec,
                    &mut producer,
                    expires(self.read_pool.request_deadline()),
                )
                .await
            } else {
                writer_transaction(
                    self,
                    spec,
                    &mut producer,
                    expires(crate::SQLITE_WRITER_REPLY_TIMEOUT),
                    || expires(crate::SQLITE_WRITER_REPLY_TIMEOUT),
                )
                .await
            };
            match result {
                Err(error) if crate::transaction::retry(&error, &mut attempts) => {}
                result => return result,
            }
        }
    }
}
pub(super) type Ready = oneshot::Receiver<Result<Result<bool, StorageError>, StorageError>>;

pub(super) fn begin(capacity: usize) -> (Begin, Ready, Arc<AtomicBool>, Driver) {
    let (sender, receiver) = oneshot::channel();
    let (ready, waiting) = ReplySlot::channel(Sender::Async(sender));
    let (begin, driver) = Driver::channels(capacity, ready);
    (begin, receiver, waiting, driver)
}

async fn producer_run<R, F>(
    mut driver: Driver,
    ready: Ready,
    spec: &TransactionSpec,
    mut producer: F,
    expiry: impl Future<Output = ()>,
) -> Result<R, StorageError>
where
    R: Send,
    F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
{
    let result = race(
        async {
            ready.await.map_err(|_| closed())???;
            let mut handle = Transaction::new(&mut driver, spec.mode());
            let result = producer(&mut handle).await;
            handle.finish(result)
        },
        expiry,
        deadline(spec.mode()),
    )
    .await?;
    // Once the producer finishes, await the true terminal outcome. A deadline
    // must never replace a successful COMMIT reply with a timeout.
    let terminal = driver.finish(result.is_ok()).await;
    crate::transaction::finish_result(result, terminal)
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
    producer_run(driver, ready, spec, producer, reply_expiry()).await
}
pub(super) async fn submit_begin(
    db: &SharedDb,
    begin: Begin,
    admission_expiry: impl Future<Output = ()>,
) -> Result<(), StorageError> {
    let sender = Bridge::ingress(db)?;
    race(
        sender.send(begin),
        admission_expiry,
        crate::error::failure(
            StorageErrorKind::Timeout,
            crate::constants::CODE_DEADLINE_EXCEEDED,
            "transaction admission expired",
        ),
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
    if db.target_path().is_none() {
        writer_transaction(db, spec, producer, std::future::pending(), || expiry).await
    } else {
        let (begin, ready, _waiting, driver) = begin(crate::writer::CHANNEL_CAPACITY);
        let reader =
            db.read_with_deadline_async(db.read_pool.request_deadline(), move |connection| {
                crate::transaction::read_only(connection, begin);
                Ok(())
            });
        let produce = producer_run(driver, ready, spec, producer, expiry);
        let (read, produced) = tokio::join!(reader, produce);
        read?;
        produced
    }
}
fn deadline(_: TransactionMode) -> StorageError {
    crate::error::failure(
        StorageErrorKind::Timeout,
        crate::constants::CODE_DEADLINE_EXCEEDED,
        "transaction producer deadline exceeded",
    )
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
