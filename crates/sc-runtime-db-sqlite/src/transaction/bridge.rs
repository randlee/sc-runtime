use super::{Begin, Completion, serve};
#[cfg(feature = "sync")]
use super::{Command, Driver};
use crate::SharedDb;
use crate::error::closed;
#[cfg(feature = "sync")]
use crate::reply::{ReplySlot, Sender};
use sc_error::Error as StorageError;
use std::sync::{Arc, OnceLock};
#[cfg(feature = "sync")]
use std::{sync::mpsc as std_mpsc, time::Instant};
use tokio::sync::mpsc;

pub(crate) type Owner = Arc<OnceLock<Result<Bridge, Arc<std::io::Error>>>>;
pub(crate) struct Bridge {
    pub(crate) sender: Option<mpsc::Sender<Begin>>,
    worker: Option<std::thread::JoinHandle<()>>,
    #[cfg(all(test, feature = "async"))]
    completed: Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
}
impl Bridge {
    #[cfg(test)]
    pub(crate) fn install_closed_for_test(database: &SharedDb, accept_one: bool) {
        let (sender, mut receiver) = mpsc::channel(1);
        let worker = if accept_one {
            Some(std::thread::spawn(move || drop(receiver.blocking_recv())))
        } else {
            drop(receiver);
            None
        };
        let bridge = Self {
            sender: Some(sender),
            worker,
            #[cfg(feature = "async")]
            completed: Default::default(),
        };
        assert!(database.transaction_bridge.set(Ok(bridge)).is_ok());
    }
    #[cfg(feature = "async")]
    #[cfg(test)]
    pub(crate) fn next_completion(&self) -> tokio::sync::oneshot::Receiver<()> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        *self.completed.lock().unwrap() = Some(sender);
        receiver
    }
    pub(crate) fn ingress(database: &SharedDb) -> Result<&mpsc::Sender<Begin>, StorageError> {
        let bridge = database
            .transaction_bridge
            .get_or_init(|| Self::start(database).map_err(Arc::new))
            .as_ref()
            .map_err(|error| {
                crate::error::failure(
                    sc_storage::codes::other,
                    crate::constants::CODE_OPEN,
                    error.to_string(),
                )
                .with_source(Arc::clone(error))
            })?;
        bridge.sender.as_ref().ok_or_else(closed)
    }
    pub(crate) fn start(database: &SharedDb) -> std::io::Result<Self> {
        let mut database = database.clone();
        // The native view borrows the same engine owners, without keeping its
        // own bridge alive. Public clones still share the original lazy owner.
        database.transaction_bridge = Owner::default();
        let (sender, mut receiver) = mpsc::channel(crate::writer::CHANNEL_CAPACITY);
        #[cfg(all(test, feature = "async"))]
        let completed: Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>> =
            Default::default();
        #[cfg(all(test, feature = "async"))]
        let signal = Arc::clone(&completed);
        let worker = std::thread::Builder::new()
            .name("sqlite-transaction-bridge".into())
            .spawn(move || {
                while let Some(begin) = receiver.blocking_recv() {
                    let mut begin = Some(begin);
                    let mut completion: Option<Completion> = None;
                    let result = database.writer_queue.with_connection(|connection| {
                        crate::sql::raw_guard::scope(connection, |connection| {
                            let mut transaction = connection
                                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                                .map_err(crate::error::writer_error)?;
                            completion = serve(&mut transaction, begin.take().ok_or_else(closed)?);
                            transaction.commit().map_err(crate::error::commit_error)
                        })
                    });
                    let error = result.err();
                    if let Some(begin) = begin {
                        begin.ready.send(Err(error.unwrap_or_else(closed)));
                    } else if let Some(reply) = completion {
                        reply(error.as_ref());
                    }
                    #[cfg(all(test, feature = "async"))]
                    if let Some(sender) = signal.lock().unwrap().take() {
                        let _ = sender.send(());
                    }
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            worker: Some(worker),
            #[cfg(all(test, feature = "async"))]
            completed,
        })
    }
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
            match finished.recv_timeout(crate::writer::default_shutdown_join_deadline()) {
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

#[cfg(feature = "sync")]
impl Driver {
    /// Must not run on a writer/bridge thread or an async runtime worker: it waits synchronously.
    pub(crate) fn open_blocking(db: &SharedDb) -> Result<Self, StorageError> {
        if matches!(
            std::thread::current().name(),
            Some("atm-sqlite-writer" | "sqlite-transaction-bridge")
        ) {
            return Err(crate::error::failure(
                sc_storage::codes::other,
                "DBSQ.BLOCKING_CONTEXT",
                "blocking transaction called from its native writer thread",
            ));
        }
        let (reply, ready) = std_mpsc::sync_channel(1);
        let (ready_reply, _waiting) = ReplySlot::channel(Sender::Blocking(reply));
        let (begin, driver) = Driver::channels(crate::writer::CHANNEL_CAPACITY, ready_reply);
        send(Bridge::ingress(db)?, begin)?;
        receive(ready)???;
        Ok(driver)
    }
    pub(crate) fn call_blocking<T>(
        &mut self,
        command: impl FnOnce(ReplySlot<T>) -> Command,
    ) -> Result<T, StorageError> {
        let (sender, receiver) = std_mpsc::sync_channel(1);
        let (reply, _waiting) = ReplySlot::channel(Sender::Blocking(sender));
        send(&self.sender, command(reply))?;
        let result = receive(receiver);
        if result.is_err() {
            self.aborted
                .store(true, std::sync::atomic::Ordering::Release);
        }
        result?
    }
    pub(crate) fn finish_blocking(
        &mut self,
        commit: bool,
    ) -> Result<super::Terminal, StorageError> {
        if commit {
            let (sender, receiver) = std_mpsc::sync_channel(1);
            let (reply, _waiting) = ReplySlot::channel(Sender::Blocking(sender));
            send(&self.sender, Command::Commit(reply))?;
            return receiver
                .recv()
                .map_err(|_| closed())?
                .map(|()| super::Terminal::Finished);
        }
        let (sender, receiver) = std_mpsc::sync_channel(1);
        let (reply, _waiting) = ReplySlot::channel(Sender::Blocking(sender));
        send(&self.sender, Command::Rollback(reply))?;
        // An admitted terminal operation owns its outcome until SQLite replies.
        receiver.recv().map_err(|_| closed())?
    }
}

#[cfg(feature = "sync")]
fn receive<T>(receiver: std_mpsc::Receiver<T>) -> Result<T, StorageError> {
    receiver
        .recv_timeout(crate::SQLITE_WRITER_REPLY_TIMEOUT)
        .map_err(|error| match error {
            std_mpsc::RecvTimeoutError::Disconnected => closed(),
            std_mpsc::RecvTimeoutError::Timeout => deadline(),
        })
}
#[cfg(feature = "sync")]
fn send<T>(sender: &tokio::sync::mpsc::Sender<T>, mut message: T) -> Result<(), StorageError> {
    let expires = Instant::now() + crate::SQLITE_WRITER_REPLY_TIMEOUT;
    loop {
        match sender.try_send(message) {
            Ok(()) => return Ok(()),
            Err(tokio::sync::mpsc::error::TrySendError::Full(returned)) => {
                if Instant::now() >= expires {
                    return Err(deadline());
                }
                message = returned;
                std::thread::park_timeout(std::time::Duration::from_millis(2));
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => return Err(closed()),
        }
    }
}
#[cfg(feature = "sync")]
fn deadline() -> StorageError {
    crate::error::failure(
        sc_storage::codes::store_unavailable,
        crate::constants::CODE_DEADLINE_EXCEEDED,
        "blocking transaction deadline exceeded",
    )
}

#[cfg(feature = "sync")]
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocking_context_explains_the_required_caller_thread() {
        let db = database();
        let error = std::thread::Builder::new()
            .name("atm-sqlite-writer".into())
            .spawn(move || Driver::open_blocking(&db).err().unwrap())
            .unwrap()
            .join()
            .unwrap();
        assert!(
            error
                .fields()
                .details
                .contains(&("adapter_code", "DBSQ.BLOCKING_CONTEXT".into()))
        );
        assert!(error.fields().hints[0].contains("separate native caller thread"));
        assert!(!error.fields().hints[0].contains("source error"));
    }
    #[test]
    fn blocking_terminal_reply_preserves_native_commit_and_rollback_outcomes() {
        let _guard = hexide_testing::HangGuard::new();
        for veto in [false, true] {
            let db = database();
            let (entry, entered) = std::sync::mpsc::channel();
            let (release, released) = std::sync::mpsc::channel();
            db.writer_queue.with_connection(|connection| {
                connection
                    .commit_hook(Some(move || {
                        entry.send(()).unwrap();
                        hexide_testing::recv_guarded(&released, &"commit hook release");
                        veto
                    }))
                    .unwrap()
            });
            let caller = db.clone();
            let (done, finished) = std::sync::mpsc::channel();
            let worker = std::thread::spawn(move || {
                let mut driver = Driver::open_blocking(&caller).unwrap();
                driver
                    .call_blocking(|reply| {
                        Command::Write(
                            crate::writer::ops::WriteOp::Raw {
                                sql: "INSERT INTO item VALUES(1)".into(),
                                params: vec![],
                            },
                            reply,
                        )
                    })
                    .unwrap();
                done.send(driver.finish_blocking(true)).unwrap();
            });
            hexide_testing::recv_guarded(&entered, &"entered");
            release.send(()).unwrap();
            let result = hexide_testing::recv_guarded(&finished, &"finished");
            worker.join().unwrap();
            db.writer_queue.with_connection(|connection| {
                connection.commit_hook(None::<fn() -> bool>).unwrap();
                let count: i64 = connection
                    .query_row("SELECT count(*) FROM item", [], |row| row.get(0))
                    .unwrap();
                assert_eq!(count, i64::from(!veto));
            });
            if veto {
                assert_eq!(
                    crate::error::diagnostic(&result.unwrap_err()),
                    crate::constants::CODE_COMMIT
                );
            } else {
                result.unwrap();
            }
        }
    }
    fn database() -> SharedDb {
        let db = SharedDb::open_in_memory_with_observability(Arc::new(
            crate::observability::NullSqliteObservability,
        ))
        .unwrap();
        db.apply_schema("CREATE TABLE item(id INTEGER PRIMARY KEY)")
            .unwrap();
        db
    }
    #[test]
    fn cancelled_blocking_begin_does_not_park_the_bridge() {
        let _guard = hexide_testing::HangGuard::new();
        let db = database();
        let queue = Arc::clone(&db.writer_queue);
        let (entered, held) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel();
        let holder = std::thread::spawn(move || {
            queue.with_connection(|_| {
                entered.send(()).unwrap();
                hexide_testing::recv_guarded(&released, &"writer release");
            })
        });
        hexide_testing::recv_guarded(&held, &"held");
        let (contended, waiting) = std::sync::mpsc::channel();
        db.writer_queue.signal_next_contention(contended);
        let (ready, receiver) = std_mpsc::sync_channel(1);
        let (ready, _accepted) = ReplySlot::channel(Sender::Blocking(ready));
        let (begin, driver) = Driver::channels(1, ready);
        send(Bridge::ingress(&db).unwrap(), begin).unwrap();
        hexide_testing::recv_guarded(&waiting, &"waiting");
        drop(receiver);
        drop(driver);
        release.send(()).unwrap();
        holder.join().unwrap();
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut next = Driver::open_blocking(&db).unwrap();
            next.finish_blocking(true).unwrap();
            done.send(()).unwrap();
        });
        hexide_testing::recv_guarded(&finished, &"finished");
    }
    #[test]
    fn dropping_a_blocking_producer_rolls_back_and_leaves_the_bridge_reusable() {
        let _guard = hexide_testing::HangGuard::new();
        let db = database();
        let mut driver = Driver::open_blocking(&db).unwrap();
        driver
            .call_blocking(|reply| {
                Command::Write(
                    crate::writer::ops::WriteOp::Raw {
                        sql: "INSERT INTO item VALUES(1)".into(),
                        params: vec![],
                    },
                    reply,
                )
            })
            .unwrap();
        drop(driver);
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut next = Driver::open_blocking(&db).unwrap();
            let op = crate::writer::ops::ReadOp::raw("SELECT id FROM item".into(), vec![]);
            let rows = next
                .call_blocking(|reply| Command::Read(op, reply))
                .unwrap();
            assert!(rows.is_empty());
            next.finish_blocking(true).unwrap();
            done.send(()).unwrap();
        });
        hexide_testing::recv_guarded(&finished, &"finished");
    }
}
