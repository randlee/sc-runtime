// Selected from atm-core 08db61f4f4e5057b1f6b77301a9a6766b2224a1d; do not edit copied items.
enum RequestDisposition {
    Execute,
    ExpiredInQueue,
    Rejected(ReadLaneError),
}
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkerLifecycleEvent {
    Quarantined,
    RetiredReplaced,
}
enum WorkerMessage {
    Request(Request),
    Shutdown,
}
fn deadline_expired(stage: &'static str, budget: Duration) -> ReadLaneError {
    let budget_ms = u64::try_from(budget.as_millis()).unwrap_or(u64::MAX);
    ReadLaneError::DeadlineExpired {
        stage,
        budget_ms,
        elapsed_ms: budget_ms,
    }
}
impl Drop for PoolShutdownGuard {
    fn drop(&mut self) {
        self.inner.shutdown_and_join();
    }
}
impl PoolInner {
    #[cfg(test)]
    fn emit_lifecycle_event(&self, event: WorkerLifecycleEvent) {
        if let Some(sender) = self
            .lifecycle_events
            .lock()
            .expect("reader lifecycle event lock")
            .as_ref()
        {
            let _ = sender.send(event);
        }
    }
}
impl PoolInner {
    #[cfg(test)]
    fn shutdown_count(&self) -> usize {
        self.shutdown_count.load(Ordering::Acquire)
    }
}
impl PoolInner {
    #[cfg(test)]
    fn worker_exit_count(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.worker_exit_count)
    }
}
impl ReaderPool {
    pub(crate) fn request_deadline(&self) -> Duration {
        self.inner.config.request_deadline
    }
}
impl ReaderPool {
    fn reserve_worker(&self) -> Result<WorkerReservation, ReadLaneError> {
        self.inner.reserve_worker()
    }
}
impl RequestId {
    fn next(source: &AtomicUsize) -> Self {
        Self(source.fetch_add(1, Ordering::Relaxed))
    }
}
impl std::fmt::Debug for ReaderPool {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ReaderPool")
            .field("lane", &self.inner.lane)
            .field("worker_count", &self.inner.worker_count())
            .finish_non_exhaustive()
    }
}
struct PoolShutdownGuard {
    inner: Arc<PoolInner>,
}
#[derive(Clone)]
pub(crate) struct ReaderPool {
    inner: Arc<PoolInner>,
    _ownership: Arc<PoolShutdownGuard>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RequestId(usize);
struct Worker {
    id: usize,
    sender: tokio::sync::mpsc::Sender<WorkerMessage>,
    interrupt: Arc<InterruptHandle>,
    state: Arc<WorkerState>,
    handle: thread::JoinHandle<()>,
}
struct WorkerReservation {
    id: usize,
    sender: tokio::sync::mpsc::Sender<WorkerMessage>,
    interrupt: Arc<InterruptHandle>,
    state: Arc<WorkerState>,
}
type ReaderJob = dyn FnOnce(&Connection, &SharedDbTarget, RequestDisposition) + Send;

fn deadline_at(deadline: Duration) -> Result<Instant, ReadLaneError> {
    Instant::now()
        .checked_add(deadline)
        .ok_or_else(|| deadline_expired("computing reader deadline", deadline))
}

/// Bounded knobs for the one shared SQLite read pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReaderPoolConfig {
    pub(crate) pool_size: NonZeroUsize,
    pub(crate) queue_depth: NonZeroUsize,
    pub(crate) interrupt_grace: Duration,
    pub(crate) request_deadline: Duration,
    pub(crate) shutdown_join_deadline: Duration,
    pub(crate) max_quarantined: NonZeroUsize,
    /// Tool-class reads reserve fewer slots than the full shared pool. Agent
    /// reads deliberately do not consume this budget and may use all workers.
    pub(crate) tool_class_max_in_flight: usize,
}

impl ReaderPoolConfig {
    pub(crate) const fn shared_defaults() -> Self {
        Self {
            pool_size: NonZeroUsize::new(8).expect("non-zero shared read pool size"),
            queue_depth: NonZeroUsize::new(32).expect("non-zero shared read queue depth"),
            interrupt_grace: Duration::from_millis(250),
            request_deadline: Duration::from_secs(10),
            shutdown_join_deadline: Duration::from_secs(5),
            max_quarantined: NonZeroUsize::new(8).expect("non-zero shared read quarantine budget"),
            tool_class_max_in_flight: 6,
        }
    }
}

struct WorkerRegistry {
    active: Vec<Worker>,
    retired: Vec<thread::JoinHandle<()>>,
}

impl PoolInner {
    fn join_workers(&self, handles: Vec<thread::JoinHandle<()>>) {
        let deadline = Instant::now()
            .checked_add(self.config.shutdown_join_deadline)
            .unwrap_or_else(Instant::now);
        for handle in handles {
            if handle.thread().id() == thread::current().id() {
                tracing::warn!(
                    lane = self.lane,
                    "SQLite reader shutdown skipped a self-join; detaching worker handle"
                );
                continue;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                tracing::warn!(
                    lane = self.lane,
                    timeout_ms = self.config.shutdown_join_deadline.as_millis(),
                    "SQLite reader shutdown exceeded the bounded join deadline; detaching worker handle"
                );
                continue;
            }
            let (result_tx, result_rx) = mpsc::sync_channel(1);
            let join_helper = thread::spawn(move || {
                let _ = result_tx.send(handle.join());
            });
            match result_rx.recv_timeout(remaining) {
                Ok(Ok(())) => {
                    let _ = join_helper.join();
                }
                Ok(Err(_)) => {
                    let _ = join_helper.join();
                    tracing::warn!(
                        lane = self.lane,
                        "SQLite reader worker panicked while shutting down"
                    );
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    drop(join_helper);
                    tracing::warn!(
                        lane = self.lane,
                        timeout_ms = self.config.shutdown_join_deadline.as_millis(),
                        "SQLite reader shutdown exceeded the bounded join deadline; detaching join helper"
                    );
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let _ = join_helper.join();
                    tracing::warn!(
                        lane = self.lane,
                        "SQLite reader join helper disconnected before reporting its worker result"
                    );
                }
            }
        }
    }
}
