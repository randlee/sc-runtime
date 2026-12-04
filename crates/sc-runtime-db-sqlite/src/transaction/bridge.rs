use super::{Begin, Completion, closed, serve};
use crate::{AtmError, SharedDb};
use sc_storage::StorageError;
use std::sync::{Arc, OnceLock};
use tokio::sync::mpsc;

pub(crate) type Owner = Arc<OnceLock<Result<Bridge, Arc<std::io::Error>>>>;
pub(crate) struct Bridge {
    pub(crate) sender: Option<mpsc::Sender<Begin>>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Bridge {
    pub(crate) fn start(database: &SharedDb) -> std::io::Result<Self> {
        let mut database = database.clone();
        // The native view borrows the same engine owners, without keeping its
        // own bridge alive. Public clones still share the original lazy owner.
        database.transaction_bridge = Owner::default();
        let (sender, mut receiver) = mpsc::channel(crate::writer::CHANNEL_CAPACITY);
        let worker = std::thread::Builder::new()
            .name("sqlite-transaction-bridge".into())
            .spawn(move || {
                while let Some(begin) = receiver.blocking_recv() {
                    let mut begin = Some(begin);
                    let mut completion: Option<Completion> = None;
                    let result = database.with_transaction(|transaction| {
                        completion = serve(transaction, begin.take().expect("one bridge request"));
                        Ok(())
                    });
                    let error = result
                        .err()
                        .map(|error| outer_error(error, begin.is_none()));
                    if let Some(begin) = begin {
                        begin.ready.send(Err(error.unwrap_or_else(closed)));
                    } else if let Some(reply) = completion {
                        reply(error.as_ref());
                    }
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            worker: Some(worker),
        })
    }
}
fn outer_error(error: AtmError, commit: bool) -> StorageError {
    // The phase is known from whether the copied closure ran. The copied
    // boundary retains its error class; never infer classes from text.
    let kind = error.kind();
    StorageError::new(
        kind,
        if commit {
            crate::constants::CODE_COMMIT
        } else {
            crate::constants::CODE_OPEN
        },
        error.message(),
        false,
        crate::error_catalog::guidance(error.code()),
    )
    .with_source(error)
}
impl Drop for Bridge {
    fn drop(&mut self) {
        drop(self.sender.take());
        let Some(worker) = self.worker.take() else {
            return;
        };
        let (sender, finished) = std::sync::mpsc::sync_channel(1);
        let helper = std::thread::Builder::new()
            .name("sqlite-transaction-join".into())
            .spawn(move || {
                let result = worker.join();
                let _ = sender.send(result);
            });
        if let Ok(helper) = helper {
            match finished.recv_timeout(crate::writer::WRITER_SHUTDOWN_JOIN_DEADLINE) {
                Ok(Ok(())) => {
                    let _ = helper.join();
                }
                result => tracing::warn!(
                    ?result,
                    "sqlite transaction bridge shutdown failed or exceeded its bound"
                ),
            }
        } else {
            tracing::warn!("failed to start sqlite transaction bridge join helper");
        }
    }
}
