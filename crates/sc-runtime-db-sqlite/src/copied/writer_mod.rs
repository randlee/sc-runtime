// Selected from atm-core 08db61f4f4e5057b1f6b77301a9a6766b2224a1d; do not edit copied items.
const BATCH_TIME_BUDGET: Duration = Duration::from_millis(1);
pub(crate) const CHANNEL_CAPACITY: usize = 256;
impl SerialWriterQueue {
    #[cfg(test)]
    pub(crate) fn signal_next_contention(&self, signal: std::sync::mpsc::Sender<()>) {
        *self.contention_signal.lock().expect("contention hook") = Some(signal);
    }
}
impl SerialWriterQueue {
    pub(crate) fn with_connection<T>(
        &self,
        operation: impl FnOnce(&mut SqliteConnection) -> T,
    ) -> T {
        #[cfg(test)]
        if let Some(signal) = self
            .contention_signal
            .lock()
            .expect("contention hook")
            .take()
        {
            match self.connection.try_lock() {
                Ok(mut connection) => return operation(&mut connection),
                Err(std::sync::TryLockError::WouldBlock) => {
                    signal.send(()).expect("signal queued writer");
                }
                Err(std::sync::TryLockError::Poisoned(error)) => {
                    return operation(&mut error.into_inner());
                }
            }
        }
        let mut connection = self
            .connection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        operation(&mut connection)
    }
}
impl SqliteWriter {
    fn join_worker(&self, worker: Option<thread::JoinHandle<()>>) {
        let Some(handle) = worker else { return };
        let (result_tx, result_rx) = mpsc::sync_channel(1);
        let join_helper = thread::spawn(move || {
            let _ = result_tx.send(handle.join());
        });
        match result_rx . recv_timeout (self . shutdown_join_deadline) { Ok (Ok (())) => { let _ = join_helper . join () ; } Ok (Err (_)) => self . finish_failed_join (join_helper , "sqlite writer thread panicked while shutting down; the durable write lane may have exited mid-drain") , Err (RecvTimeoutError :: Timeout) => self . finish_timed_out_join (join_helper) , Err (RecvTimeoutError :: Disconnected) => self . finish_failed_join (join_helper , "sqlite writer join helper disconnected before reporting the worker shutdown result") , }
    }
}
impl WriteTiming {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            enqueued: Instant::now(),
            started: Mutex::new(None),
        })
    }
}
impl WriteTiming {
    fn snapshot(&self) -> (u64, u64) {
        let now = Instant::now();
        let started = *self.started.lock().unwrap_or_else(|p| p.into_inner());
        let ms = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
        (
            ms(started
                .unwrap_or(now)
                .saturating_duration_since(self.enqueued)),
            started.map_or(0, |at| ms(now.saturating_duration_since(at))),
        )
    }
}
impl WriteTiming {
    fn start(&self) {
        *self.started.lock().unwrap_or_else(|p| p.into_inner()) = Some(Instant::now());
    }
}
pub(crate) struct QueuedWrite {
    op: Box<WriteOp>,
    reply: ReplyTx,
    timing: Arc<WriteTiming>,
}
#[derive(Debug)]
pub(crate) struct WriteTiming {
    enqueued: Instant,
    started: Mutex<Option<Instant>>,
}
pub(crate) enum WriterMessage {
    Submit {
        op: Box<WriteOp>,
        reply: ReplyTx,
        timing: Arc<WriteTiming>,
    },
    Shutdown,
}

/// The sole mutable SQLite connection. Both typed writer operations and the
/// remaining blocking control-path boundary borrow this queue, so SQLite
/// mutations cannot race on independent writer connections.
pub(crate) struct SerialWriterQueue {
    connection: Mutex<SqliteConnection>,
    #[cfg(test)]
    contention_signal: Mutex<Option<std::sync::mpsc::Sender<()>>>,
}

const WRITE_OP_DEADLINE: Duration = atm_storage::SQLITE_WRITER_REPLY_TIMEOUT;

const WRITER_SHUTDOWN_JOIN_DEADLINE: Duration = Duration::from_secs(5);

fn fail_submit(
    observability: &dyn SqliteObservability,
    stage: &'static str,
    outcome: SqliteObservabilityOutcome,
    error: StorageError,
) -> StorageError {
    observability.emit_or_warn(SqliteObservabilityEvent::new(
        stage,
        outcome,
        error.message().to_owned(),
        Some(error.code()),
    ));
    error
}
