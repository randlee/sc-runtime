use crate::{
    SqliteWriterError,
    batch::{ExecuteWork, Job},
    core::Core,
    reader_pool::ReadWork,
    reply::{ReplySlot, Sender},
    writer::{
        Writer,
        ops::{ReadOp, ReadOutput, WriteOp},
    },
};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

pub(crate) async fn write(writer: &Writer, op: WriteOp) -> Result<u64, SqliteWriterError> {
    let budget = writer.options.write_deadline;
    write_with_deadlines(writer, op, expires(budget), || expires(budget)).await
}
async fn write_with_deadlines<R>(
    writer: &Writer,
    op: WriteOp,
    admission_expiry: impl std::future::Future<Output = ()>,
    reply_expiry: impl FnOnce() -> R,
) -> Result<u64, SqliteWriterError>
where
    R: std::future::Future<Output = ()>,
{
    let (sender, receiver) = oneshot::channel();
    let (reply, _waiting) = ReplySlot::channel(Sender::Async(sender));
    let job = Job::Execute(ExecuteWork { op, reply });
    let permit = race(
        writer.sender()?.reserve(),
        admission_expiry,
        SqliteWriterError::QueueFull,
    )
    .await?
    .map_err(|_| SqliteWriterError::ChannelClosed)?;
    {
        #[cfg(test)]
        let mut queued = writer.queued.lock();
        send_reserved(writer.sender()?, permit, job)?;
        #[cfg(test)]
        writer.queued.accept(&mut queued);
    }
    race(
        receiver,
        reply_expiry(),
        SqliteWriterError::DeadlineExceeded,
    )
    .await?
    .map_err(|_| SqliteWriterError::ChannelClosed)?
}
pub(crate) async fn read(core: &Core, op: ReadOp) -> Result<ReadOutput, SqliteWriterError> {
    let (sender, receiver) = oneshot::channel();
    let (reply, _waiting) = ReplySlot::channel(Sender::Async(sender));
    let started = tokio::time::Instant::now();
    let budget = core.read_deadline;
    match &core.readers {
        Some(pool) => {
            send(pool.sender()?, ReadWork::Read(op, reply), budget).await?;
        }
        None => {
            let permit = wait(
                core.writer.sender()?.reserve(),
                budget,
                SqliteWriterError::DeadlineExceeded,
            )
            .await?
            .map_err(|_| SqliteWriterError::ChannelClosed)?;
            #[cfg(test)]
            let mut queued = core.writer.queued.lock();
            send_reserved(core.writer.sender()?, permit, Job::Read(op, reply))?;
            #[cfg(test)]
            {
                core.writer.queued.accept(&mut queued);
            }
        }
    }
    wait(
        receiver,
        budget.saturating_sub(started.elapsed()),
        SqliteWriterError::DeadlineExceeded,
    )
    .await?
    .map_err(|_| SqliteWriterError::ChannelClosed)?
}
pub(super) fn send_reserved<T>(
    sender: &mpsc::Sender<T>,
    permit: mpsc::Permit<'_, T>,
    job: T,
) -> Result<(), SqliteWriterError> {
    permit.send(job);
    // A permit acquired before receiver drop can be sent after its final drain.
    crate::reply::ensure_open(sender)
}
async fn send<T>(
    sender: &mpsc::Sender<T>,
    job: T,
    budget: Duration,
) -> Result<(), SqliteWriterError> {
    wait(
        sender.send(job),
        budget,
        SqliteWriterError::DeadlineExceeded,
    )
    .await?
    .map_err(|_| SqliteWriterError::ChannelClosed)?;
    crate::reply::ensure_open(sender)
}

async fn wait<T>(
    future: impl std::future::Future<Output = T>,
    budget: Duration,
    error: SqliteWriterError,
) -> Result<T, SqliteWriterError> {
    race(future, expires(budget), error).await
}
pub(super) async fn expires(budget: Duration) {
    let _ = tokio::time::timeout(budget, std::future::pending::<()>()).await;
}
pub(super) async fn race<T>(
    future: impl std::future::Future<Output = T>,
    expiry: impl std::future::Future<Output = ()>,
    error: SqliteWriterError,
) -> Result<T, SqliteWriterError> {
    tokio::select! { biased;
        value = future => Ok(value),
        () = expiry => Err(error),
    }
}

#[cfg(test)]
mod tests;
