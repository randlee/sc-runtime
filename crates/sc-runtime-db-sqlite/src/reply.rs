use crate::transaction::Completion;
use sc_storage::StorageError;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(crate) enum Sender<T> {
    #[cfg(feature = "async")]
    Async(tokio::sync::oneshot::Sender<Result<T, StorageError>>),
    #[cfg(feature = "blocking")]
    Blocking(std::sync::mpsc::SyncSender<Result<T, StorageError>>),
}
pub(crate) struct ReplySlot<T> {
    sender: Sender<T>,
    accepted: Arc<AtomicBool>,
}
impl<T> ReplySlot<T> {
    pub(crate) fn channel(sender: Sender<T>) -> (Self, Arc<AtomicBool>) {
        let accepted = Arc::new(AtomicBool::new(false));
        (
            Self {
                sender,
                accepted: Arc::clone(&accepted),
            },
            accepted,
        )
    }
    pub(crate) fn is_closed(&self) -> bool {
        match &self.sender {
            #[cfg(feature = "async")]
            Sender::Async(sender) => sender.is_closed(),
            #[cfg(feature = "blocking")]
            Sender::Blocking(_) => false,
        }
    }
    pub(crate) fn accept(&self) {
        self.accepted.store(true, Ordering::Release);
    }
    pub(crate) fn completion(self, result: Result<T, StorageError>) -> Completion
    where
        T: Send + 'static,
    {
        Box::new(move |commit_error| {
            self.send(match (result, commit_error) {
                (Ok(_), Some(error)) => Err(error.clone()),
                (result, _) => result,
            });
        })
    }
    pub(crate) fn send(self, result: Result<T, StorageError>) {
        match self.sender {
            #[cfg(feature = "async")]
            Sender::Async(sender) => {
                let _ = sender.send(result);
            }
            #[cfg(feature = "blocking")]
            Sender::Blocking(sender) => {
                let _ = sender.send(result);
            }
        }
    }
}
