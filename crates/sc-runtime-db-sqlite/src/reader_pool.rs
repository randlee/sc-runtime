//! Read-only native workers. No runtime is constructed on these threads.
use crate::{
    SqliteOpenOptions, SqliteWriterError,
    reply::ReplySlot,
    writer::join_after_completion,
    writer::ops::{ReadOp, ReadOutput},
};
use std::{
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
};
use tokio::sync::mpsc::{Sender, channel};

pub(crate) enum ReadWork {
    Read(ReadOp, ReplySlot<ReadOutput>),
    #[cfg(feature = "async")]
    Begin(crate::transaction::Begin),
    #[cfg(test)]
    Hold(Box<dyn FnOnce(&rusqlite::Connection) + Send>),
}
pub(crate) struct ReaderPool {
    sender: Option<Sender<ReadWork>>,
    workers: Vec<(thread::JoinHandle<()>, Mutex<mpsc::Receiver<()>>)>,
}
impl ReaderPool {
    pub(crate) fn open(
        path: &Path,
        options: &SqliteOpenOptions,
    ) -> Result<Self, SqliteWriterError> {
        let (sender, receiver) = channel::<ReadWork>(options.channel_capacity);
        let receiver = Arc::new(Mutex::new(receiver));
        let mut pool = Self {
            sender: Some(sender),
            workers: Vec::new(),
        };
        for index in 0..options.reader_count {
            let receiver = Arc::clone(&receiver);
            let path = path.to_owned();
            let busy = options.busy_timeout;
            let (ready, opened) = mpsc::sync_channel(1);
            let (done, finished) = mpsc::sync_channel(1);
            let handle = thread::Builder::new()
                .name(format!("sqlite-reader:{index}"))
                .spawn(move || {
                    let result = rusqlite::Connection::open_with_flags(
                        path,
                        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
                    )
                    .and_then(|connection| {
                        crate::batch::configure_with_timeout(&connection, busy, false)?;
                        Ok(connection)
                    })
                    .map_err(SqliteWriterError::open);
                    match result {
                        Ok(connection) => {
                            if ready.send(Ok(())).is_ok() {
                                reader_loop(&connection, &receiver);
                            }
                        }
                        Err(error) => {
                            let _ = ready.send(Err(error));
                        }
                    }
                    let _ = done.send(());
                })
                .map_err(SqliteWriterError::open)?;
            pool.workers.push((handle, Mutex::new(finished)));
            opened
                .recv()
                .map_err(|_| SqliteWriterError::ChannelClosed)??;
        }
        Ok(pool)
    }
    pub(crate) fn sender(&self) -> Result<&Sender<ReadWork>, SqliteWriterError> {
        self.sender.as_ref().ok_or(SqliteWriterError::ChannelClosed)
    }
}
fn reader_loop(
    connection: &rusqlite::Connection,
    receiver: &Mutex<tokio::sync::mpsc::Receiver<ReadWork>>,
) {
    loop {
        let work = receiver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .blocking_recv();
        match work {
            Some(ReadWork::Read(op, reply)) => {
                if !reply.is_closed() {
                    reply.send(op.execute(connection));
                }
            }
            #[cfg(test)]
            Some(ReadWork::Hold(body)) => body(connection),
            #[cfg(feature = "async")]
            Some(ReadWork::Begin(begin)) => crate::transaction::read_only(connection, begin),
            None => break,
        }
    }
}
impl Drop for ReaderPool {
    fn drop(&mut self) {
        self.sender.take();
        for (worker, mut finished) in self.workers.drain(..) {
            let finished = finished
                .get_mut()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            join_after_completion(worker, |bound| finished.recv_timeout(bound));
        }
    }
}
