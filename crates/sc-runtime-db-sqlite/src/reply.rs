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
    waiting: Arc<AtomicBool>,
}

/// Dropped on cancellation or timeout, before unexecuted work can start.
pub(crate) struct Waiting(Arc<AtomicBool>);
impl Drop for Waiting {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl<T> ReplySlot<T> {
    #[cfg(all(test, feature = "blocking"))]
    pub(crate) fn new(sender: SyncSender<Result<T, SqliteWriterError>>) -> Self {
        Self {
            sender: Some(Sender::Blocking(sender)),
            waiting: Arc::new(AtomicBool::new(true)),
        }
    }
    pub(crate) fn channel(sender: Sender<T>) -> (Self, Waiting) {
        let waiting = Arc::new(AtomicBool::new(true));
        (
            Self {
                sender: Some(sender),
                waiting: Arc::clone(&waiting),
            },
            Waiting(waiting),
        )
    }
    pub(crate) fn is_closed(&self) -> bool {
        if !self.waiting.load(Ordering::Acquire) {
            return true;
        }
        #[cfg(feature = "async")]
        if let Some(Sender::Async(sender)) = &self.sender {
            return sender.is_closed();
        }
        false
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
