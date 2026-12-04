use crate::transaction::Completion;
use sc_storage::StorageError;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(crate) struct ReplySlot<T> {
    sender: tokio::sync::oneshot::Sender<Result<T, StorageError>>,
    accepted: Arc<AtomicBool>,
}
impl<T> ReplySlot<T> {
    pub(crate) fn channel(
        sender: tokio::sync::oneshot::Sender<Result<T, StorageError>>,
    ) -> (Self, Arc<AtomicBool>) {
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
        self.sender.is_closed()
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
        let _ = self.sender.send(result);
    }
}
