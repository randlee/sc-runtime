use crate::SqliteWriterError;
use crate::batch::Completion;
#[cfg(feature = "blocking")]
use std::sync::mpsc::SyncSender;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(crate) enum Sender<T> {
    #[cfg(feature = "blocking")]
    Blocking(SyncSender<Result<T, SqliteWriterError>>),
    #[cfg(feature = "async")]
    Async(tokio::sync::oneshot::Sender<Result<T, SqliteWriterError>>),
}

pub(crate) struct ReplySlot<T> {
    sender: Option<Sender<T>>,
    waiting: Arc<Status>,
}
struct Status {
    waiting: AtomicBool,
    #[cfg(feature = "async")]
    accepted: AtomicBool,
}
impl Status {
    fn new() -> Self {
        Self {
            waiting: AtomicBool::new(true),
            #[cfg(feature = "async")]
            accepted: AtomicBool::new(false),
        }
    }
}

/// Dropped on cancellation or timeout, before unexecuted work can start.
pub(crate) struct Waiting(Arc<Status>);
impl Waiting {
    #[cfg(feature = "async")]
    pub(crate) fn accepted(&self) -> bool {
        self.0.accepted.load(Ordering::Acquire)
    }
}
impl Drop for Waiting {
    fn drop(&mut self) {
        self.0.waiting.store(false, Ordering::Release);
    }
}

impl<T> ReplySlot<T> {
    #[cfg(all(test, feature = "blocking"))]
    pub(crate) fn new(sender: SyncSender<Result<T, SqliteWriterError>>) -> Self {
        Self {
            sender: Some(Sender::Blocking(sender)),
            waiting: Arc::new(Status::new()),
        }
    }
    pub(crate) fn channel(sender: Sender<T>) -> (Self, Waiting) {
        let waiting = Arc::new(Status::new());
        (
            Self {
                sender: Some(sender),
                waiting: Arc::clone(&waiting),
            },
            Waiting(waiting),
        )
    }
    pub(crate) fn is_closed(&self) -> bool {
        if !self.waiting.waiting.load(Ordering::Acquire) {
            return true;
        }
        #[cfg(feature = "async")]
        if let Some(Sender::Async(sender)) = &self.sender {
            return sender.is_closed();
        }
        false
    }
    #[cfg(feature = "async")]
    pub(crate) fn accept(&self) {
        self.waiting.accepted.store(true, Ordering::Release);
    }
    pub(crate) fn completion(self, result: Result<T, SqliteWriterError>) -> Completion
    where
        T: Send + 'static,
    {
        Box::new(move |commit_error| {
            let result = match (result, commit_error) {
                (Ok(_), Some(error)) => Err(error.share()),
                (result, _) => result,
            };
            self.send(result);
        })
    }
    pub(crate) fn send(mut self, result: Result<T, SqliteWriterError>) {
        if let Some(sender) = self.sender.take() {
            match sender {
                #[cfg(feature = "blocking")]
                Sender::Blocking(sender) => {
                    let _ = sender.send(result);
                }
                #[cfg(feature = "async")]
                Sender::Async(sender) => {
                    let _ = sender.send(result);
                }
            }
        }
    }
}
impl<T> Drop for ReplySlot<T> {
    fn drop(&mut self) {
        if let Some(sender) = self.sender.take() {
            match sender {
                #[cfg(feature = "blocking")]
                Sender::Blocking(sender) => {
                    let _ = sender.send(Err(SqliteWriterError::ChannelClosed));
                }
                #[cfg(feature = "async")]
                Sender::Async(sender) => {
                    let _ = sender.send(Err(SqliteWriterError::ChannelClosed));
                }
            }
        }
    }
}

pub(crate) fn ensure_open<T>(
    sender: &tokio::sync::mpsc::Sender<T>,
) -> Result<(), SqliteWriterError> {
    if sender.is_closed() {
        Err(SqliteWriterError::ChannelClosed)
    } else {
        Ok(())
    }
}
