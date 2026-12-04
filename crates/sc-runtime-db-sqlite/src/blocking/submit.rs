use crate::{
    SqliteWriterError,
    batch::{ExecuteWork, Job},
    core::Core,
    reader_pool::ReadWork,
    reply::{ReplySlot, Sender as ReplySender},
    writer::{
        Writer,
        ops::{ReadOp, ReadOutput, WriteOp},
    },
};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use tokio::sync::mpsc::{Sender, error::TrySendError};

pub(crate) const RETRY: Duration = Duration::from_millis(5);
pub(crate) fn enqueue<T>(
    sender: &Sender<T>,
    job: T,
    budget: Duration,
) -> Result<(), SqliteWriterError> {
    enqueue_with(sender, job, budget, Instant::now, thread::park_timeout)
}
fn enqueue_with<T>(
    sender: &Sender<T>,
    job: T,
    budget: Duration,
    now: impl Fn() -> Instant,
    wait: impl Fn(Duration),
) -> Result<(), SqliteWriterError> {
    let started = now();
    // Keep ownership across refused sends without cloning a request or its reply.
    let mut pending = Some(job);
    loop {
        let message = pending.take().ok_or(SqliteWriterError::ChannelClosed)?;
        match sender.try_send(message) {
            Ok(()) => return crate::reply::ensure_open(sender),
            Err(TrySendError::Closed(_)) => return Err(SqliteWriterError::ChannelClosed),
            Err(TrySendError::Full(message)) => {
                let elapsed = now().saturating_duration_since(started);
                if elapsed >= budget {
                    return Err(SqliteWriterError::QueueFull);
                }
                pending = Some(message);
                wait(RETRY.min(budget.saturating_sub(elapsed)));
            }
        }
    }
}

pub(crate) fn write(writer: &Writer, op: WriteOp) -> Result<u64, SqliteWriterError> {
    call(writer, writer.options.write_deadline, |reply| {
        Job::Execute(ExecuteWork { op, reply })
    })
}
pub(crate) fn call<T: Send + 'static>(
    writer: &Writer,
    budget: Duration,
    build: impl FnOnce(ReplySlot<T>) -> Job,
) -> Result<T, SqliteWriterError> {
    #[cfg(test)]
    let hook = writer.test_wait.lock().unwrap().clone();
    let (sender, receiver) = mpsc::sync_channel(1);
    let (reply, _waiting) = ReplySlot::channel(ReplySender::Blocking(sender));
    let job = build(reply);
    enqueue_writer(writer, job, budget)?;
    #[cfg(test)]
    {
        let mut count = writer.queued.lock();
        writer.queued.accept(&mut count);
    }
    #[cfg(test)]
    if let Some(hook) = hook.filter(|hook| hook.controls_reply()) {
        return controlled_reply(&*hook, &receiver, budget);
    }
    crate::batch::wait_reply(&receiver, budget, Instant::now())
}
#[cfg(test)]
fn controlled_reply<T>(
    hook: &dyn crate::writer::TestWait,
    receiver: &mpsc::Receiver<Result<T, SqliteWriterError>>,
    budget: Duration,
) -> Result<T, SqliteWriterError> {
    let started = hook.now();
    loop {
        match receiver.try_recv() {
            Ok(result) => return result,
            Err(mpsc::TryRecvError::Disconnected) => return Err(SqliteWriterError::ChannelClosed),
            Err(mpsc::TryRecvError::Empty) => {}
        }
        let elapsed = hook.now().saturating_duration_since(started);
        if elapsed >= budget {
            return Err(SqliteWriterError::DeadlineExceeded);
        }
        hook.reply_wait(budget - elapsed);
    }
}
fn enqueue_writer(writer: &Writer, job: Job, budget: Duration) -> Result<(), SqliteWriterError> {
    #[cfg(test)]
    {
        let hook = writer.test_wait.lock().unwrap().clone();
        if let Some(hook) = hook {
            return enqueue_with(
                writer.sender()?,
                job,
                budget,
                || hook.now(),
                |d| hook.wait(d),
            );
        }
    }
    enqueue(writer.sender()?, job, budget)
}
pub(crate) fn read(core: &Core, op: ReadOp) -> Result<ReadOutput, SqliteWriterError> {
    let started = Instant::now();
    let (sender, receiver) = mpsc::sync_channel(1);
    let (reply, _waiting) = ReplySlot::channel(ReplySender::Blocking(sender));
    let budget = core.read_deadline;
    match &core.readers {
        Some(pool) => read_admission(enqueue(pool.sender()?, ReadWork::Read(op, reply), budget))?,
        None => {
            read_admission(enqueue(core.writer.sender()?, Job::Read(op, reply), budget))?;
            #[cfg(test)]
            {
                let mut count = core.writer.queued.lock();
                core.writer.queued.accept(&mut count);
            }
        }
    }
    match receiver.recv_timeout(budget.saturating_sub(started.elapsed())) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => Err(SqliteWriterError::DeadlineExceeded),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(SqliteWriterError::ChannelClosed),
    }
}
fn read_admission(result: Result<(), SqliteWriterError>) -> Result<(), SqliteWriterError> {
    result.map_err(|error| match error {
        SqliteWriterError::QueueFull => SqliteWriterError::DeadlineExceeded,
        error => error,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn admission_retries_with_bounded_waits_until_controlled_expiry() {
        let (sender, _receiver) = tokio::sync::mpsc::channel(1);
        sender.try_send(1).unwrap();
        let start = Instant::now();
        let advanced = std::cell::Cell::new(Duration::ZERO);
        let waits = std::cell::RefCell::new(vec![]);
        let result = enqueue_with(
            &sender,
            2,
            Duration::from_millis(12),
            || start + advanced.get(),
            |duration| {
                assert!(duration <= RETRY);
                waits.borrow_mut().push(duration);
                advanced.set(advanced.get() + duration);
            },
        );
        assert!(matches!(result, Err(SqliteWriterError::QueueFull)));
        assert_eq!(
            *waits.borrow(),
            [
                Duration::from_millis(5),
                Duration::from_millis(5),
                Duration::from_millis(2)
            ]
        );
        let error = crate::core::storage_error(result.unwrap_err());
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::Timeout);
        assert!(error.retryable());
    }
    #[test]
    fn first_full_observation_is_signaled_before_capacity_is_released() {
        let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
        sender.try_send(1).unwrap();
        let (full, observed) = mpsc::sync_channel(1);
        let (release, released) = mpsc::channel();
        let (finished, result) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            let outcome = enqueue_with(
                &sender,
                2,
                crate::constants::FAILURE_GUARD,
                Instant::now,
                |wait| {
                    assert!(wait <= RETRY);
                    full.send(()).unwrap();
                    released
                        .recv_timeout(crate::constants::HANDOFF_GUARD)
                        .expect("timed out waiting for released");
                },
            );
            let _ = finished.send(outcome);
        });
        observed
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("timed out waiting for observed");
        assert!(matches!(result.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert_eq!(receiver.try_recv().unwrap(), 1);
        release.send(()).unwrap();
        result
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("timed out waiting for result")
            .unwrap();
        assert_eq!(receiver.try_recv().unwrap(), 2);
        crate::constants::join_test_thread(worker, "worker thread completion").unwrap();
    }
    #[test]
    fn reply_wait_has_a_fresh_budget_after_admission() {
        let start = Instant::now();
        let budget = Duration::from_secs(10);
        assert_eq!(
            crate::batch::reply_wait(start, start + Duration::from_secs(9), budget),
            budget
        );
    }
}

#[cfg(test)]
mod native_tests;
