//! Shared bounded substrate for all SQLite read lanes.
//!
//! A lane owns independent defensive read-only connections. The workers are
//! deliberately OS threads because rusqlite connections are thread-affine, but
//! Tokio callers only await bounded channels and oneshots: normal read fan-out
//! never passes through a global blocking bridge.

use std::num::NonZeroUsize;
#[cfg(test)]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use crate::ReadLaneError;
use rusqlite::{Connection, InterruptHandle};
use sc_storage::StorageError;

use crate::shared_db::SharedDbTarget;
use crate::shared_db_reader_lanes::open_read_connection_for_target;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RequestId(usize);

impl RequestId {
    fn next(source: &AtomicUsize) -> Self {
        Self(source.fetch_add(1, Ordering::Relaxed))
    }
}

#[cfg(test)]
#[derive(Debug)]
struct ReaderLaneMetrics {
    queue_depth: AtomicUsize,
    saturated: AtomicU64,
    expired_in_queue: AtomicU64,
    interrupted_while_active: AtomicU64,
    quarantined: AtomicU64,
    current_quarantined_workers: AtomicUsize,
    retired_replaced_workers: AtomicU64,
    quarantine_exhausted_rejections: AtomicU64,
    pool_size: AtomicUsize,
    changed: tokio::sync::Notify,
}

#[cfg(test)]
impl ReaderLaneMetrics {
    fn new(pool_size: usize) -> Self {
        Self {
            queue_depth: AtomicUsize::new(0),
            saturated: AtomicU64::new(0),
            expired_in_queue: AtomicU64::new(0),
            interrupted_while_active: AtomicU64::new(0),
            quarantined: AtomicU64::new(0),
            current_quarantined_workers: AtomicUsize::new(0),
            retired_replaced_workers: AtomicU64::new(0),
            quarantine_exhausted_rejections: AtomicU64::new(0),
            pool_size: AtomicUsize::new(pool_size),
            changed: tokio::sync::Notify::new(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct ReaderPool {
    inner: Arc<PoolInner>,
    // This Arc is owned only by public ReaderPool handles, unlike `inner`,
    // which short-lived watchdogs may retain. Its Drop runs with Arc's atomic
    // last-owner semantics, so it shuts down readers exactly once.
    _ownership: Arc<PoolShutdownGuard>,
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
}

impl ReaderPoolConfig {
    pub(crate) const fn shared_defaults() -> Self {
        Self {
            pool_size: NonZeroUsize::MIN.saturating_add(7),
            queue_depth: NonZeroUsize::MIN.saturating_add(31),
            interrupt_grace: Duration::from_millis(250),
            request_deadline: Duration::from_secs(10),
            shutdown_join_deadline: Duration::from_secs(5),
            max_quarantined: NonZeroUsize::MIN.saturating_add(7),
        }
    }
}

/// The one composition-owned shared-read-pool configuration surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedReadPoolConfig {
    pub(crate) pool: ReaderPoolConfig,
}

impl Default for SharedReadPoolConfig {
    fn default() -> Self {
        Self {
            pool: ReaderPoolConfig::shared_defaults(),
        }
    }
}

type QuarantineCheck = Box<dyn FnOnce() + Send>;
type QuarantineWatchdog = Arc<dyn Fn(Duration, QuarantineCheck) + Send + Sync>;

fn spawn_quarantine_watchdog(grace: Duration, check: QuarantineCheck) {
    thread::spawn(move || {
        thread::park_timeout(grace);
        check();
    });
}

#[cfg(test)]
type JoinWaiter = fn(thread::JoinHandle<()>);

struct PoolInner {
    lane: &'static str,
    target: Arc<SharedDbTarget>,
    config: ReaderPoolConfig,
    queue_per_worker: usize,
    // Registry updates use infallible moves or Vec operations (allocation
    // failure aborts). No user SQL runs under this lock, so unwind recovery
    // retains valid active/retired ownership.
    workers: Mutex<WorkerRegistry>,
    shutting_down: AtomicBool,
    next_worker_index: AtomicUsize,
    next_worker_id: AtomicUsize,
    next_request: AtomicUsize,
    #[cfg(test)]
    metrics: Arc<ReaderLaneMetrics>,
    watchdog: QuarantineWatchdog,
    #[cfg(test)]
    join_waiter: Mutex<Option<JoinWaiter>>,
    #[cfg(test)]
    now: Mutex<Option<Instant>>,
    #[cfg(test)]
    lifecycle_events: Mutex<Option<tokio::sync::mpsc::UnboundedSender<WorkerLifecycleEvent>>>,
    #[cfg(test)]
    worker_exit_count: Arc<AtomicUsize>,
    #[cfg(test)]
    shutdown_count: AtomicUsize,
}

struct PoolShutdownGuard {
    inner: Arc<PoolInner>,
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkerLifecycleEvent {
    Quarantined,
    RetiredReplaced,
}

struct Worker {
    id: usize,
    sender: tokio::sync::mpsc::Sender<WorkerMessage>,
    interrupt: Arc<InterruptHandle>,
    state: Arc<WorkerState>,
    handle: thread::JoinHandle<()>,
}

struct WorkerRegistry {
    active: Vec<Worker>,
    retired: Vec<(thread::JoinHandle<()>, Arc<WorkerState>)>,
}

struct WorkerState {
    completed: AtomicBool,
    quarantined: AtomicBool,
    active_request: Mutex<Option<RequestId>>,
    #[cfg(test)]
    after_clear: Mutex<Option<RequestTransitionGate>>,
    #[cfg(test)]
    before_interrupt: Mutex<Option<RequestTransitionGate>>,
    #[cfg(test)]
    before_quarantine: Mutex<Option<RequestTransitionGate>>,
    #[cfg(test)]
    reclaimed: Mutex<Option<std::sync::mpsc::Sender<RequestId>>>,
    #[cfg(test)]
    exited: Mutex<Option<mpsc::Sender<()>>>,
}

#[cfg(test)]
impl WorkerState {
    fn record_exit(&self, worker_exit_count: &AtomicUsize) {
        worker_exit_count.fetch_add(1, Ordering::Relaxed);
        if let Some(sender) = self.exited.lock().expect("test exit signal").as_ref() {
            let _ = sender.send(());
        }
    }
}

#[cfg(test)]
struct RequestTransitionGate {
    arrived: std::sync::mpsc::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}

struct WorkerReservation {
    id: usize,
    sender: tokio::sync::mpsc::Sender<WorkerMessage>,
    interrupt: Arc<InterruptHandle>,
    state: Arc<WorkerState>,
}

struct Request {
    id: RequestId,
    #[cfg(test)]
    now: Option<Instant>,
    deadline: Instant,
    run: Box<ReaderJob>,
}

enum WorkerMessage {
    Request(Request),
    Shutdown,
}

type ReaderJob = dyn FnOnce(&Connection, &SharedDbTarget, RequestDisposition) + Send;

enum RequestDisposition {
    Execute,
    ExpiredInQueue,
    Rejected(ReadLaneError),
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

impl ReaderPool {
    #[cfg(feature = "blocking")]
    pub(crate) fn submit_blocking<T, F>(
        &self,
        deadline: Duration,
        operation: F,
    ) -> Result<T, ReadLaneError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection, &SharedDbTarget) -> Result<T, ReadLaneError> + Send + 'static,
    {
        self.submit_blocking_at(deadline_at(self.now(), deadline)?, deadline, operation)
    }
    #[cfg(feature = "blocking")]
    fn submit_blocking_at<T, F>(
        &self,
        expires_at: Instant,
        deadline: Duration,
        operation: F,
    ) -> Result<T, ReadLaneError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection, &SharedDbTarget) -> Result<T, ReadLaneError> + Send + 'static,
    {
        let reservation = self.reserve_worker()?;
        let request_id = RequestId::next(&self.inner.next_request);
        let (reply, response) = mpsc::sync_channel(1);
        let request = Request {
            id: request_id,
            #[cfg(test)]
            now: *self
                .inner
                .now
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            deadline: expires_at,
            run: Box::new(move |connection, target, disposition| {
                let result = match disposition {
                    RequestDisposition::Execute => execute_read(connection, target, operation),
                    RequestDisposition::ExpiredInQueue => {
                        Err(deadline_expired("waiting in queue", deadline))
                    }
                    RequestDisposition::Rejected(error) => Err(error),
                };
                let _ = reply.send(result);
            }),
        };
        self.enqueue_request(&reservation, request, expires_at, deadline)?;
        response
            .recv_timeout(expires_at.saturating_duration_since(Instant::now()))
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => {
                    self.expire_waiting_request(reservation, request_id, deadline)
                }
                mpsc::RecvTimeoutError::Disconnected => ReadLaneError::Closed {
                    message: "reader worker closed its reply channel".to_owned(),
                },
            })?
    }

    /// Pushes `request` onto the worker's bounded queue, retrying until the
    /// deadline elapses or the queue accepts the request.
    #[cfg(feature = "blocking")]
    fn enqueue_request(
        &self,
        reservation: &WorkerReservation,
        mut request: Request,
        expires_at: Instant,
        deadline: Duration,
    ) -> Result<(), ReadLaneError> {
        #[cfg(test)]
        let metrics = &self.inner.metrics;
        loop {
            #[cfg(test)]
            metrics.queue_depth.fetch_add(1, Ordering::Relaxed);
            match reservation.sender.try_send(WorkerMessage::Request(request)) {
                Ok(()) => return Ok(()),
                Err(tokio::sync::mpsc::error::TrySendError::Full(WorkerMessage::Request(
                    returned,
                ))) => {
                    #[cfg(test)]
                    metrics.queue_depth.fetch_sub(1, Ordering::Relaxed);
                    if Instant::now() >= expires_at {
                        #[cfg(test)]
                        metrics.expired_in_queue.fetch_add(1, Ordering::Relaxed);
                        return Err(deadline_expired("waiting in queue", deadline));
                    }
                    request = returned;
                    thread::park_timeout(Duration::from_millis(2));
                }
                Err(tokio::sync::mpsc::error::TrySendError::Full(WorkerMessage::Shutdown)) => {
                    return Err(ReadLaneError::Closed {
                        message: "invalid reader message".to_owned(),
                    });
                }
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                    #[cfg(test)]
                    metrics.queue_depth.fetch_sub(1, Ordering::Relaxed);
                    return Err(ReadLaneError::Closed {
                        message: "reader worker stopped".to_owned(),
                    });
                }
            }
        }
    }

    pub(crate) fn start(
        lane: &'static str,
        target: Arc<SharedDbTarget>,
        config: ReaderPoolConfig,
    ) -> Result<Self, StorageError> {
        Self::start_with_watchdog(lane, target, config, Arc::new(spawn_quarantine_watchdog))
    }

    fn start_with_watchdog(
        lane: &'static str,
        target: Arc<SharedDbTarget>,
        config: ReaderPoolConfig,
        watchdog: QuarantineWatchdog,
    ) -> Result<Self, StorageError> {
        let inner = Arc::new(PoolInner {
            lane,
            target,
            queue_per_worker: config.queue_depth.get().div_ceil(config.pool_size.get()),
            config,
            workers: Mutex::new(WorkerRegistry {
                active: Vec::with_capacity(config.pool_size.get()),
                retired: Vec::new(),
            }),
            shutting_down: AtomicBool::new(false),
            next_worker_index: AtomicUsize::new(0),
            next_worker_id: AtomicUsize::new(config.pool_size.get()),
            next_request: AtomicUsize::new(0),
            #[cfg(test)]
            metrics: Arc::new(ReaderLaneMetrics::new(config.pool_size.get())),
            watchdog,
            #[cfg(test)]
            join_waiter: Mutex::new(None),
            #[cfg(test)]
            now: Mutex::new(None),
            #[cfg(test)]
            lifecycle_events: Mutex::new(None),
            #[cfg(test)]
            worker_exit_count: Arc::new(AtomicUsize::new(0)),
            #[cfg(test)]
            shutdown_count: AtomicUsize::new(0),
        });
        let pool = Self {
            _ownership: Arc::new(PoolShutdownGuard {
                inner: Arc::clone(&inner),
            }),
            inner,
        };
        for worker_id in 0..config.pool_size.get() {
            pool.inner.spawn_worker(worker_id)?;
        }
        Ok(pool)
    }

    fn now(&self) -> Instant {
        #[cfg(test)]
        if let Some(now) = *self
            .inner
            .now
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            return now;
        }
        Instant::now()
    }

    #[cfg(any(feature = "async", test))]
    pub(crate) async fn submit<T, F>(
        &self,
        deadline: Duration,
        operation: F,
    ) -> Result<T, ReadLaneError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection, &SharedDbTarget) -> Result<T, ReadLaneError> + Send + 'static,
    {
        self.submit_at(deadline_at(self.now(), deadline)?, deadline, operation)
            .await
    }

    #[cfg(any(feature = "async", test))]
    async fn submit_at<T, F>(
        &self,
        expires_at: Instant,
        deadline: Duration,
        operation: F,
    ) -> Result<T, ReadLaneError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection, &SharedDbTarget) -> Result<T, ReadLaneError> + Send + 'static,
    {
        let reservation = self.reserve_worker()?;
        let request_id = RequestId::next(&self.inner.next_request);
        let (reply, response) = tokio::sync::oneshot::channel();
        let request = Request {
            id: request_id,
            #[cfg(test)]
            now: *self
                .inner
                .now
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            deadline: expires_at,
            run: Box::new(move |connection, target, disposition| {
                let result = match disposition {
                    RequestDisposition::Execute => execute_read(connection, target, operation),
                    RequestDisposition::ExpiredInQueue => {
                        Err(deadline_expired("waiting in queue", deadline))
                    }
                    RequestDisposition::Rejected(error) => Err(error),
                };
                let _ = reply.send(result);
            }),
        };
        #[cfg(test)]
        self.inner
            .metrics
            .queue_depth
            .fetch_add(1, Ordering::Relaxed);
        let remaining = expires_at.saturating_duration_since(self.now());
        match tokio::time::timeout(
            remaining,
            reservation.sender.send(WorkerMessage::Request(request)),
        )
        .await
        {
            Err(_) => {
                #[cfg(test)]
                self.inner
                    .metrics
                    .queue_depth
                    .fetch_sub(1, Ordering::Relaxed);
                #[cfg(test)]
                self.inner
                    .metrics
                    .expired_in_queue
                    .fetch_add(1, Ordering::Relaxed);
                return Err(deadline_expired("waiting in queue", deadline));
            }
            Ok(Err(_)) => {
                #[cfg(test)]
                self.inner
                    .metrics
                    .queue_depth
                    .fetch_sub(1, Ordering::Relaxed);
                return Err(ReadLaneError::Closed {
                    message: "reader worker stopped".to_owned(),
                });
            }
            Ok(Ok(())) => {}
        }
        let remaining = expires_at.saturating_duration_since(self.now());
        match tokio::time::timeout(remaining, response).await {
            Err(_) => Err(self.expire_waiting_request(reservation, request_id, deadline)),
            Ok(Err(_)) => Err(ReadLaneError::Closed {
                message: "reader worker closed its reply channel".to_owned(),
            }),
            Ok(Ok(result)) => result,
        }
    }

    pub(crate) fn request_deadline(&self) -> Duration {
        self.inner.config.request_deadline
    }

    fn reserve_worker(&self) -> Result<WorkerReservation, ReadLaneError> {
        self.inner.reserve_worker()
    }

    fn schedule_quarantine(&self, reservation: WorkerReservation, request_id: RequestId) {
        let grace = self.inner.config.interrupt_grace;
        let pool = Arc::clone(&self.inner);
        (self.inner.watchdog)(
            grace,
            Box::new(move || {
                if !pool.shutting_down.load(Ordering::Acquire) {
                    pool.quarantine_if_still_active(reservation.id, request_id);
                }
            }),
        );
    }

    fn expire_waiting_request(
        &self,
        reservation: WorkerReservation,
        request_id: RequestId,
        deadline: Duration,
    ) -> ReadLaneError {
        let interrupted = {
            let active = reservation
                .state
                .active_request
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if *active == Some(request_id) {
                // The same lock protects worker activation and clearing, so
                // this interrupt cannot cross into another request.
                #[cfg(test)]
                if let Some(gate) = reservation
                    .state
                    .before_interrupt
                    .lock()
                    .expect("test interrupt gate")
                    .take()
                {
                    gate.arrived
                        .send(())
                        .expect("test observes checked request");
                    hexide_testing::recv_guarded(&gate.release, &"test releases interruption");
                }
                reservation.interrupt.interrupt();
                true
            } else {
                false
            }
        };
        if interrupted {
            #[cfg(test)]
            self.inner
                .metrics
                .interrupted_while_active
                .fetch_add(1, Ordering::Relaxed);
            self.schedule_quarantine(reservation, request_id);
            deadline_expired("executing active query", deadline)
        } else {
            #[cfg(test)]
            self.inner
                .metrics
                .expired_in_queue
                .fetch_add(1, Ordering::Relaxed);
            deadline_expired("waiting in queue", deadline)
        }
    }
}

impl Drop for PoolShutdownGuard {
    fn drop(&mut self) {
        self.inner.shutdown_and_join();
    }
}

fn execute_read<T>(
    connection: &Connection,
    target: &SharedDbTarget,
    operation: impl FnOnce(&Connection, &SharedDbTarget) -> Result<T, ReadLaneError>,
) -> Result<T, ReadLaneError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        operation(connection, target)
    }))
    .unwrap_or_else(|_| {
        Err(ReadLaneError::Unavailable {
            message: "reader operation panicked; inspect the operation before retrying".into(),
        })
    })
}

fn deadline_at(now: Instant, deadline: Duration) -> Result<Instant, ReadLaneError> {
    now.checked_add(deadline)
        .ok_or_else(|| deadline_expired("computing reader deadline", deadline))
}

fn deadline_expired(stage: &'static str, budget: Duration) -> ReadLaneError {
    let budget_ms = u64::try_from(budget.as_millis()).unwrap_or(u64::MAX);
    ReadLaneError::DeadlineExpired {
        stage,
        budget_ms,
        // The reader pool emits this only at the request deadline.  Report
        // the total instead of an inferred remaining duration so operators
        // can compare it directly with the configured request budget.
        elapsed_ms: budget_ms,
    }
}

impl PoolInner {
    fn worker_count(&self) -> usize {
        self.workers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .active
            .len()
    }

    fn spawn_worker(self: &Arc<Self>, id: usize) -> Result<(), StorageError> {
        // Hold the registry lock through registration so shutdown either sees
        // this worker's handle or prevents it from being created at all.
        let mut workers = self
            .workers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(crate::error::failure(
                sc_storage::StorageErrorKind::Closed,
                crate::constants::CODE_CHANNEL_CLOSED,
                format!("SQLite {} reader pool is shutting down", self.lane),
            ));
        }
        let connection = open_read_connection_for_target(self.target.as_ref())?;
        let interrupt = Arc::new(connection.get_interrupt_handle());
        let (sender, receiver) = tokio::sync::mpsc::channel(self.queue_per_worker);
        let state = Arc::new(WorkerState {
            completed: AtomicBool::new(false),
            quarantined: AtomicBool::new(false),
            active_request: Mutex::new(None),
            #[cfg(test)]
            after_clear: Mutex::new(None),
            #[cfg(test)]
            before_interrupt: Mutex::new(None),
            #[cfg(test)]
            before_quarantine: Mutex::new(None),
            #[cfg(test)]
            reclaimed: Mutex::new(None),
            #[cfg(test)]
            exited: Mutex::new(None),
        });
        let weak = Arc::downgrade(self);
        let worker_state = Arc::clone(&state);
        #[cfg(test)]
        let worker_metrics = Arc::clone(&self.metrics);
        let worker_target = Arc::clone(&self.target);
        let lane = self.lane;
        #[cfg(test)]
        let worker_exit_count = Arc::clone(&self.worker_exit_count);
        let exit_state = Arc::clone(&worker_state);
        let handle = thread::Builder::new()
            .name(format!("atm-sqlite-{lane}-reader-{id}"))
            .spawn(move || {
                let retired = run_worker(
                    connection,
                    Arc::clone(&worker_target),
                    receiver,
                    worker_state,
                    #[cfg(test)]
                    worker_metrics,
                );
                // The SQLite connection has to be dropped before a replacement
                // exists; this is the quarantine lifecycle's hard resource cap.
                if retired && let Some(pool) = Weak::upgrade(&weak) {
                    pool.retire_and_replace(id);
                }
                // No SQLite work or registry updates follow this completion witness.
                exit_state.completed.store(true, Ordering::Release);
                #[cfg(test)]
                exit_state.record_exit(&worker_exit_count);
            })
            .map_err(|error| {
                crate::error::failure(
                    sc_storage::StorageErrorKind::Unavailable,
                    crate::constants::CODE_OPEN,
                    format!("failed to start SQLite {lane} reader worker {id}: {error}"),
                )
                .with_source(error)
            })?;
        workers.active.push(Worker {
            id,
            sender,
            interrupt,
            state,
            handle,
        });
        Ok(())
    }

    fn reserve_worker(&self) -> Result<WorkerReservation, ReadLaneError> {
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(ReadLaneError::Closed {
                message: "reader pool is shutting down".to_owned(),
            });
        }
        let workers = self
            .workers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let quarantined = workers
            .active
            .iter()
            .filter(|worker| worker.state.quarantined.load(Ordering::Acquire))
            .count();
        if quarantined >= self.config.max_quarantined.get() {
            #[cfg(test)]
            self.metrics
                .quarantine_exhausted_rejections
                .fetch_add(1, Ordering::Relaxed);
            #[cfg(test)]
            self.metrics.saturated.fetch_add(1, Ordering::Relaxed);
            return Err(ReadLaneError::Saturated {
                reason: "reader quarantine budget exhausted",
            });
        }
        let count = workers.active.len();
        if count == 0 {
            return Err(ReadLaneError::Unavailable {
                message: "reader pool has no workers".to_owned(),
            });
        }
        let start = self.next_worker_index.fetch_add(1, Ordering::Relaxed);
        for worker in workers
            .active
            .iter()
            .cycle()
            .skip(start % count)
            .take(count)
        {
            if !worker.state.quarantined.load(Ordering::Acquire)
                && !worker.sender.is_closed()
                && worker.sender.capacity() > 0
            {
                return Ok(WorkerReservation {
                    id: worker.id,
                    sender: worker.sender.clone(),
                    interrupt: Arc::clone(&worker.interrupt),
                    state: Arc::clone(&worker.state),
                });
            }
        }
        #[cfg(test)]
        self.metrics.saturated.fetch_add(1, Ordering::Relaxed);
        Err(ReadLaneError::Saturated {
            reason: "all bounded reader queues are full",
        })
    }

    fn quarantine_if_still_active(&self, worker_id: usize, request_id: RequestId) {
        let workers = self
            .workers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(worker) = workers.active.iter().find(|worker| worker.id == worker_id) else {
            return;
        };
        let active = worker
            .state
            .active_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *active != Some(request_id) {
            return;
        }
        let existing = workers
            .active
            .iter()
            .filter(|candidate| candidate.state.quarantined.load(Ordering::Acquire))
            .count();
        if existing >= self.config.max_quarantined.get() {
            return;
        }
        #[cfg(test)]
        if let Some(gate) = worker
            .state
            .before_quarantine
            .lock()
            .expect("test quarantine gate")
            .take()
        {
            gate.arrived
                .send(())
                .expect("test observes checked request");
            hexide_testing::recv_guarded(&gate.release, &"test releases quarantine");
        }
        let _changed = worker.state.quarantined.compare_exchange(
            false,
            true,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        #[cfg(test)]
        if _changed.is_ok() {
            #[cfg(test)]
            self.metrics.quarantined.fetch_add(1, Ordering::Relaxed);
            #[cfg(test)]
            self.metrics
                .current_quarantined_workers
                .fetch_add(1, Ordering::Relaxed);
            #[cfg(test)]
            self.emit_lifecycle_event(WorkerLifecycleEvent::Quarantined);
        }
    }

    fn retire_and_replace(self: &Arc<Self>, worker_id: usize) {
        let (was_quarantined, completed) = {
            let mut workers = self
                .workers
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(position) = workers
                .active
                .iter()
                .position(|worker| worker.id == worker_id)
            else {
                return;
            };
            let worker = workers.active.remove(position);
            let was_quarantined = worker.state.quarantined.load(Ordering::Acquire);
            workers.retired.push((worker.handle, worker.state));
            let completed: Vec<_> = workers
                .retired
                .extract_if(.., |(_, state)| state.completed.load(Ordering::Acquire))
                .map(|(handle, _)| handle)
                .collect();
            (was_quarantined, completed)
        };
        // The completion witness excludes SQLite work and registry acquisition.
        // Join outside the registry lock; unsignalled handles remain for shutdown.
        for handle in completed {
            if handle.join().is_err() {
                tracing::warn!(lane = self.lane, "retired SQLite reader panicked");
            }
        }
        if !was_quarantined {
            return;
        }
        #[cfg(test)]
        self.metrics
            .current_quarantined_workers
            .fetch_sub(1, Ordering::Relaxed);
        #[cfg(test)]
        self.metrics
            .retired_replaced_workers
            .fetch_add(1, Ordering::Relaxed);
        #[cfg(test)]
        self.metrics.pool_size.fetch_sub(1, Ordering::Relaxed);
        if self.shutting_down.load(Ordering::Acquire) {
            return;
        }
        let replacement_id = self.next_worker_id.fetch_add(1, Ordering::Relaxed);
        let replacement = self.spawn_worker(replacement_id);
        if let Err(error) = &replacement {
            // The retired worker has already left the live registry.
            tracing::warn!(
                worker_id,
                replacement_id,
                %error,
                "reader worker replacement failed"
            );
        }
        #[cfg(test)]
        self.metrics.pool_size.fetch_add(1, Ordering::Relaxed);
        #[cfg(test)]
        if replacement.is_ok() {
            self.emit_lifecycle_event(WorkerLifecycleEvent::RetiredReplaced);
        }
    }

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

    fn shutdown_and_join(&self) {
        if self.shutting_down.swap(true, Ordering::AcqRel) {
            return;
        }
        #[cfg(test)]
        self.shutdown_count.fetch_add(1, Ordering::Relaxed);
        let (active, mut handles) = {
            let mut workers = self
                .workers
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            (
                std::mem::take(&mut workers.active),
                std::mem::take(&mut workers.retired)
                    .into_iter()
                    .map(|(handle, _)| handle)
                    .collect::<Vec<_>>(),
            )
        };
        for worker in &active {
            worker.interrupt.interrupt();
            match worker.sender.try_send(WorkerMessage::Shutdown) {
                Ok(()) | Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {}
                Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                    tracing::warn!(
                        lane = self.lane,
                        worker_id = worker.id,
                        "SQLite reader shutdown signal skipped because the bounded queue was full; relying on channel disconnect after queued work drains"
                    );
                }
            }
        }
        handles.extend(active.into_iter().map(|worker| worker.handle));
        self.join_workers(handles);
    }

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
            #[cfg(test)]
            if let Some(waiter) = *self.join_waiter.lock().expect("test join waiter") {
                waiter(handle);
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
                    #[cfg(feature = "test-util")]
                    crate::test_util::assert_join_not_hung(self.config.shutdown_join_deadline);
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

    #[cfg(test)]
    fn worker_exit_count(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.worker_exit_count)
    }

    #[cfg(test)]
    fn shutdown_count(&self) -> usize {
        self.shutdown_count.load(Ordering::Acquire)
    }
}

fn run_worker(
    connection: Connection,
    target: Arc<SharedDbTarget>,
    mut receiver: tokio::sync::mpsc::Receiver<WorkerMessage>,
    state: Arc<WorkerState>,
    #[cfg(test)] metrics: Arc<ReaderLaneMetrics>,
) -> bool {
    while let Some(message) = receiver.blocking_recv() {
        let WorkerMessage::Request(request) = message else {
            return false;
        };
        #[cfg(test)]
        let now = request.now.unwrap_or_else(Instant::now);
        #[cfg(not(test))]
        let now = Instant::now();
        #[cfg(test)]
        metrics
            .queue_depth
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |depth| {
                depth.checked_sub(1)
            })
            .ok();
        #[cfg(test)]
        metrics.changed.notify_one();
        let disposition = {
            let mut active = state
                .active_request
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.quarantined.load(Ordering::Acquire) {
                Some(RequestDisposition::Rejected(ReadLaneError::Saturated {
                    reason: "reader worker is quarantined",
                }))
            } else if now >= request.deadline {
                #[cfg(test)]
                metrics.expired_in_queue.fetch_add(1, Ordering::Relaxed);
                Some(RequestDisposition::ExpiredInQueue)
            } else {
                *active = Some(request.id);
                None
            }
        };
        if let Some(disposition) = disposition {
            (request.run)(&connection, target.as_ref(), disposition);
            continue;
        }
        if handle_active_request(&connection, target.as_ref(), request, &state) {
            return true;
        }
    }
    false
}

fn handle_active_request(
    connection: &Connection,
    target: &SharedDbTarget,
    request: Request,
    state: &WorkerState,
) -> bool {
    (request.run)(connection, target, RequestDisposition::Execute);
    let retired = {
        let mut active = state
            .active_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *active = None;
        state.quarantined.load(Ordering::Acquire)
    };
    #[cfg(test)]
    if let Some(sender) = state
        .reclaimed
        .lock()
        .expect("reclamation signal lock")
        .as_ref()
    {
        let _ = sender.send(request.id);
    }
    if retired {
        return true;
    }
    #[cfg(test)]
    if let Some(gate) = state
        .after_clear
        .lock()
        .expect("test transition gate")
        .take()
    {
        gate.arrived
            .send(())
            .expect("test observes cleared request");
        hexide_testing::recv_guarded(&gate.release, &"test releases next activation");
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{ReaderPool, ReaderPoolConfig, WorkerLifecycleEvent, deadline_at};
    use crate::shared_db::SharedDbTarget;
    use std::num::NonZeroUsize;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    // Failure-only guard, matching the repository's native-I/O test guard.
    // Expiry panics; it never decides a normal lifecycle assertion.
    use hexide_testing::HANG_GUARD;

    fn signal<T>(receiver: &mpsc::Receiver<T>, message: &str) -> T {
        hexide_testing::recv_guarded(receiver, &message)
    }

    async fn async_signal<T>(future: impl std::future::Future<Output = T>) -> T {
        hexide_testing::await_guarded(future, &"reader test signal").await
    }

    fn join_guarded(handle: std::thread::JoinHandle<()>) {
        let (completed, completion) = mpsc::channel();
        let helper = std::thread::spawn(move || {
            let _ = completed.send(handle.join());
        });
        signal(&completion, "reader worker exit signal hung").expect("reader worker panicked");
        helper.join().expect("join signal helper panicked");
    }

    fn require_worker_completion(pool: &ReaderPool) {
        *pool.inner.join_waiter.lock().expect("test join waiter") = Some(join_guarded);
    }

    static NEXT_TEST_POOL_ID: AtomicUsize = AtomicUsize::new(1);

    fn test_pool(config: ReaderPoolConfig) -> ReaderPool {
        ReaderPool::start(
            "test",
            Arc::new(SharedDbTarget::InMemory {
                uri: format!(
                    "file:reader-pool-test-{}?mode=memory&cache=shared",
                    NEXT_TEST_POOL_ID.fetch_add(1, Ordering::Relaxed)
                ),
            }),
            config,
        )
        .expect("reader pool")
    }

    fn controlled_pool(
        config: ReaderPoolConfig,
    ) -> (
        ReaderPool,
        tokio::sync::mpsc::UnboundedReceiver<super::QuarantineCheck>,
    ) {
        let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
        let pool = ReaderPool::start_with_watchdog(
            "test",
            Arc::new(SharedDbTarget::InMemory {
                uri: format!(
                    "file:controlled-reader-{}?mode=memory&cache=shared",
                    NEXT_TEST_POOL_ID.fetch_add(1, Ordering::Relaxed)
                ),
            }),
            config,
            Arc::new(move |_, check| {
                assert!(sender.send(check).is_ok(), "test owns watchdog receiver");
            }),
        )
        .expect("controlled reader pool");
        *pool.inner.now.lock().expect("test clock") = Some(std::time::Instant::now());
        (pool, receiver)
    }

    fn test_config(
        pool_size: usize,
        queue_depth: usize,
        interrupt_grace: Duration,
        max_quarantined: usize,
    ) -> ReaderPoolConfig {
        ReaderPoolConfig {
            pool_size: NonZeroUsize::new(pool_size).expect("non-zero test pool size"),
            queue_depth: NonZeroUsize::new(queue_depth).expect("non-zero test queue depth"),
            interrupt_grace,
            request_deadline: HANG_GUARD,
            shutdown_join_deadline: HANG_GUARD,
            max_quarantined: NonZeroUsize::new(max_quarantined)
                .expect("non-zero test quarantine budget"),
        }
    }

    #[tokio::test]
    async fn panicking_read_does_not_destroy_the_only_worker() {
        let pool = test_pool(test_config(1, 1, Duration::ZERO, 1));
        let error = async_signal(pool.submit(
            HANG_GUARD,
            |_, _| -> Result<(), super::ReadLaneError> {
                panic!("controlled reader operation panic");
            },
        ))
        .await
        .unwrap_err();
        assert!(matches!(error, super::ReadLaneError::Unavailable { .. }));
        let value = async_signal(pool.submit(HANG_GUARD, |connection, _| {
            Ok(connection
                .query_row("SELECT 42", [], |row| row.get::<_, i64>(0))
                .unwrap())
        }))
        .await
        .unwrap();
        assert_eq!(value, 42);
        assert_eq!(pool.inner.worker_count(), 1);
    }

    #[tokio::test]
    async fn held_shared_read_deadline_is_a_typed_timeout() {
        use sc_storage::StorageErrorKind;
        let config = crate::SharedReadPoolConfig {
            pool: super::ReaderPoolConfig {
                request_deadline: Duration::from_millis(10),
                ..test_config(1, 1, Duration::ZERO, 1)
            },
        };
        let mut db = crate::SharedDb::open_in_memory_with_reader_lanes(
            Arc::new(crate::observability::NullSqliteObservability),
            config,
        )
        .unwrap();
        let (watchdog_tx, _watchdogs) = tokio::sync::mpsc::unbounded_channel();
        db.read_pool = ReaderPool::start_with_watchdog(
            "typed-deadline",
            Arc::clone(&db.target),
            config.pool,
            Arc::new(move |_, check| {
                assert!(watchdog_tx.send(check).is_ok());
            }),
        )
        .unwrap();
        *db.read_pool.inner.now.lock().unwrap() = Some(std::time::Instant::now());
        require_worker_completion(&db.read_pool);
        let (reclaimed_tx, reclaimed_rx) = mpsc::channel();
        *db.read_pool.inner.workers.lock().unwrap().active[0]
            .state
            .reclaimed
            .lock()
            .unwrap() = Some(reclaimed_tx);
        let (started_tx, started_rx) = mpsc::channel();
        let (release, held) = mpsc::channel();
        let deadline = config.pool.request_deadline;
        let mut read = Box::pin(db.read_with_deadline_async(deadline, move |connection| {
            started_tx.send(()).unwrap();
            signal(&held, "test releases read");
            connection
                .query_row("SELECT 1", [], |row| row.get::<_, i64>(0))
                .map_err(crate::error::writer_error)
        }));
        poll_pending(read.as_mut()).await;
        signal(&started_rx, "read did not reach its hold gate");
        // No intervening future poll: the operation is held before clock control and expiry.
        tokio::time::pause();
        tokio::time::advance(deadline).await;
        let error = read.await.unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Timeout);
        assert_eq!(error.code(), crate::constants::CODE_DEADLINE_EXCEEDED);
        assert!(!error.retryable());
        assert!(
            std::error::Error::source(&error)
                .unwrap()
                .is::<crate::ReadLaneError>()
        );
        tokio::time::resume();
        release.send(()).unwrap();
        signal(&reclaimed_rx, "held read did not reclaim");
    }

    #[test]
    fn shared_reader_default_deadline_is_config_owned() {
        let expected = Duration::from_secs(10);
        assert_eq!(
            ReaderPoolConfig::shared_defaults().request_deadline,
            expected,
        );
    }

    #[test]
    fn dropping_the_last_reader_pool_handle_joins_all_workers() {
        let pool = test_pool(test_config(2, 2, Duration::from_millis(20), 2));
        require_worker_completion(&pool);
        let exited = pool.inner.worker_exit_count();
        drop(pool);
        assert_eq!(
            exited.load(Ordering::Acquire),
            2,
            "pool drop must return only after every reader worker has exited"
        );
    }

    #[tokio::test]
    async fn dropping_one_reader_pool_owner_keeps_workers_serving_until_the_last_owner_drops() {
        let (pool, _) = controlled_pool(test_config(2, 2, Duration::from_millis(20), 2));
        require_worker_completion(&pool);
        let surviving_owner = pool.clone();
        let exited = pool.inner.worker_exit_count();
        drop(pool);

        assert_eq!(
            exited.load(Ordering::Acquire),
            0,
            "dropping one owner must not begin worker shutdown"
        );
        assert_eq!(
            signaled_read(&surviving_owner, |_, _| {
                Ok::<_, crate::ReadLaneError>("still-serving")
            })
            .await
            .expect("remaining owner keeps reader workers available"),
            "still-serving"
        );

        drop(surviving_owner);
        assert_eq!(
            exited.load(Ordering::Acquire),
            2,
            "dropping the final owner must join every reader worker"
        );
    }

    #[test]
    fn poisoned_registry_preserves_admission_and_joinable_worker_ownership() {
        let pool = test_pool(test_config(2, 2, Duration::ZERO, 2));
        require_worker_completion(&pool);
        let exited = pool.inner.worker_exit_count();
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _guard = pool.inner.workers.lock().expect("unpoisoned registry");
                panic!("controlled registry holder panic");
            }))
            .is_err()
        );
        assert_eq!(pool.inner.worker_count(), 2);
        drop(
            pool.reserve_worker()
                .expect("recover registry for admission"),
        );
        drop(pool);
        assert_eq!(exited.load(Ordering::Acquire), 2);
    }

    #[test]
    fn concurrent_last_reader_pool_drops_trigger_exactly_one_shutdown() {
        let pool = test_pool(test_config(2, 2, Duration::from_millis(20), 2));
        require_worker_completion(&pool);
        let other_owner = pool.clone();
        let exited = pool.inner.worker_exit_count();
        let shutdowns = Arc::clone(&pool.inner);
        let (arrived_tx, arrived_rx) = mpsc::channel();
        let (first_release_tx, first_release_rx) = mpsc::channel();
        let (second_release_tx, second_release_rx) = mpsc::channel();

        std::thread::scope(|scope| {
            let first_arrived = arrived_tx.clone();
            scope.spawn(move || {
                first_arrived.send(()).expect("first drop ready");
                signal(&first_release_rx, "first drop release hung");
                drop(pool);
            });
            scope.spawn(move || {
                arrived_tx.send(()).expect("second drop ready");
                signal(&second_release_rx, "second drop release hung");
                drop(other_owner);
            });
            signal(&arrived_rx, "first drop thread hung");
            signal(&arrived_rx, "second drop thread hung");
            first_release_tx.send(()).expect("first drop held");
            second_release_tx.send(()).expect("second drop held");
        });

        assert_eq!(shutdowns.shutdown_count(), 1);
        assert_eq!(
            exited.load(Ordering::Acquire),
            2,
            "the atomic last-owner guard must join every worker after concurrent drops"
        );
    }

    #[tokio::test]
    async fn zero_shutdown_deadline_detaches_a_worker_held_by_the_test() {
        let mut config = test_config(1, 1, Duration::ZERO, 1);
        config.shutdown_join_deadline = Duration::ZERO;
        let (pool, _) = controlled_pool(config);
        let exited = pool.inner.worker_exit_count();
        let state =
            Arc::clone(&pool.inner.workers.lock().expect("worker registry").active[0].state);
        let (exit_tx, exit_rx) = mpsc::channel();
        *state.exited.lock().expect("exit signal") = Some(exit_tx);
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        tokio::time::pause();
        let mut request = Box::pin(pool.submit_at(
            pool.now() + Duration::from_secs(1),
            Duration::from_secs(1),
            move |_, _| {
                started_tx.send(()).expect("test observes held worker");
                signal(&release_rx, "held worker release hung");
                Ok::<_, crate::ReadLaneError>(())
            },
        ));
        poll_pending(request.as_mut()).await;
        signal(&started_rx, "worker did not reach hold gate");
        drop(request);
        // No completion waiter is installed: exercise the production zero-
        // deadline path while the worker cannot possibly exit its hold gate.
        drop(pool);
        assert_eq!(exited.load(Ordering::Acquire), 0);
        release_tx.send(()).expect("detached worker remains held");
        signal(&exit_rx, "detached worker exit hung");
        assert_eq!(exited.load(Ordering::Acquire), 1);
        tokio::time::resume();
    }

    #[test]
    fn unrepresentable_reader_deadline_fails_closed() {
        assert_eq!(
            deadline_at(std::time::Instant::now(), Duration::MAX),
            Err(crate::ReadLaneError::DeadlineExpired {
                stage: "computing reader deadline",
                budget_ms: u64::MAX,
                elapsed_ms: u64::MAX,
            })
        );
    }

    #[tokio::test]
    async fn two_reader_workers_execute_independent_queries_in_parallel() {
        let (pool, _) = controlled_pool(test_config(2, 2, Duration::ZERO, 2));
        let (reclaimed_tx, reclaimed_rx) = std::sync::mpsc::channel();
        for worker in &pool.inner.workers.lock().expect("workers").active {
            *worker.state.reclaimed.lock().expect("reclamation signal") =
                Some(reclaimed_tx.clone());
        }
        let (left_arrived_tx, left_arrived_rx) = mpsc::channel();
        let (right_arrived_tx, right_arrived_rx) = mpsc::channel();
        let (left_release_tx, left_release_rx) = mpsc::channel();
        let (right_release_tx, right_release_rx) = mpsc::channel();
        let expires = pool.now() + HANG_GUARD;
        let mut left = Box::pin(pool.submit_at(expires, HANG_GUARD, move |connection, _| {
            left_arrived_tx.send(()).expect("right observes left");
            signal(&right_arrived_rx, "right executes concurrently");
            signal(&left_release_rx, "test releases left SQL");
            Ok::<_, crate::ReadLaneError>(
                connection
                    .query_row("SELECT 1", [], |row| row.get::<_, i64>(0))
                    .expect("left SQL"),
            )
        }));
        let mut right = Box::pin(pool.submit_at(expires, HANG_GUARD, move |connection, _| {
            right_arrived_tx.send(()).expect("left observes right");
            signal(&left_arrived_rx, "left executes concurrently");
            signal(&right_release_rx, "test releases right SQL");
            Ok::<_, crate::ReadLaneError>(
                connection
                    .query_row("SELECT 2", [], |row| row.get::<_, i64>(0))
                    .expect("right SQL"),
            )
        }));
        poll_pending(left.as_mut()).await;
        poll_pending(right.as_mut()).await;
        left_release_tx.send(()).expect("left is held");
        right_release_tx.send(()).expect("right is held");
        signal(&reclaimed_rx, "first query reclaimed");
        signal(&reclaimed_rx, "second query reclaimed");
        assert_eq!(left.await.expect("left query"), 1);
        assert_eq!(right.await.expect("right query"), 2);
    }

    #[tokio::test]
    async fn bounded_queue_expires_and_rejects_saturation_without_serializing_reads() {
        let (pool, _) = controlled_pool(test_config(1, 1, Duration::ZERO, 1));
        let pool = Arc::new(pool);
        let (reclaimed_tx, reclaimed_rx) = std::sync::mpsc::channel();
        *pool.inner.workers.lock().expect("worker").active[0]
            .state
            .reclaimed
            .lock()
            .expect("reclamation signal") = Some(reclaimed_tx);
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let active_pool = Arc::clone(&pool);
        let mut active_task = Box::pin(async move {
            active_pool
                .submit_at(active_pool.now() + HANG_GUARD, HANG_GUARD, move |_, _| {
                    let _ = started_tx.send(());
                    signal(&release_rx, "test releases the active worker");
                    Ok::<_, crate::ReadLaneError>(())
                })
                .await
        });
        poll_pending(active_task.as_mut()).await;
        signal(&started_rx, "worker started");
        // Submit through the production path with a controlled, already-
        // expired deadline. The client receives its waiting timeout while the
        // request remains queued for the held worker to drain after release.
        let queue_deadline = Duration::from_millis(10);
        let expires_at = pool.now() - Duration::from_secs(1);
        let queued = pool
            .submit_at(expires_at, queue_deadline, |_, _| {
                Ok::<_, crate::ReadLaneError>(())
            })
            .await
            .expect_err("queued request must expire");
        assert_eq!(
            queued,
            crate::ReadLaneError::DeadlineExpired {
                stage: "waiting in queue",
                budget_ms: 10,
                elapsed_ms: 10,
            }
        );
        let saturated = pool
            .submit(Duration::from_millis(20), |_, _| {
                Ok::<_, crate::ReadLaneError>(())
            })
            .await
            .expect_err("full pool plus queue must fail closed");
        assert!(matches!(saturated, crate::ReadLaneError::Saturated { .. }));
        release_tx
            .send(())
            .expect("active worker waits for release");
        signal(&reclaimed_rx, "active request reclaimed");
        active_task.await.expect("active request");
        wait_for_metrics(&pool, |metrics| {
            metrics.queue_depth.load(Ordering::Relaxed) == 0
        })
        .await;
        let metrics = &pool.inner.metrics;
        assert!(metrics.expired_in_queue.load(Ordering::Relaxed) >= 1);
        assert!(metrics.saturated.load(Ordering::Relaxed) >= 1);
        assert_eq!(metrics.queue_depth.load(Ordering::Relaxed), 0);
    }

    async fn signaled_read<T, F>(pool: &ReaderPool, operation: F) -> Result<T, crate::ReadLaneError>
    where
        T: Send + 'static,
        F: FnOnce(&rusqlite::Connection, &SharedDbTarget) -> Result<T, crate::ReadLaneError>
            + Send
            + 'static,
    {
        let (reclaimed_tx, reclaimed_rx) = std::sync::mpsc::channel();
        *pool.inner.workers.lock().expect("test worker").active[0]
            .state
            .reclaimed
            .lock()
            .expect("test signal") = Some(reclaimed_tx);
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let mut read = Box::pin(pool.submit_at(
            pool.now() + HANG_GUARD,
            HANG_GUARD,
            move |connection, target| {
                signal(&release_rx, "test releases native read");
                operation(connection, target)
            },
        ));
        poll_pending(read.as_mut()).await;
        release_tx.send(()).expect("native read is waiting");
        signal(&reclaimed_rx, "native request reclaimed");
        async_signal(read).await
    }

    async fn poll_pending<F: std::future::Future>(mut future: std::pin::Pin<&mut F>) {
        assert!(
            std::future::poll_fn(|context| {
                std::task::Poll::Ready(future.as_mut().poll(context))
            })
            .await
            .is_pending()
        );
    }

    async fn hold_quarantined_reader(
        pool: &ReaderPool,
    ) -> (
        std::pin::Pin<
            Box<impl std::future::Future<Output = Result<(), crate::ReadLaneError>> + '_>,
        >,
        mpsc::Sender<()>,
        mpsc::Receiver<()>,
    ) {
        let reservation = pool.reserve_worker().expect("active reader");
        let (exit_tx, exit_rx) = mpsc::channel();
        *reservation.state.exited.lock().expect("exit signal") = Some(exit_tx);
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let mut request = Box::pin(pool.submit(HANG_GUARD, move |_, _| {
            started_tx.send(()).expect("test observes held reader");
            signal(&release_rx, "quarantined reader release hung");
            Ok(())
        }));
        poll_pending(request.as_mut()).await;
        signal(&started_rx, "reader did not start");
        let request_id = reservation.state.active_request.lock().unwrap().unwrap();
        pool.inner
            .quarantine_if_still_active(reservation.id, request_id);
        assert!(reservation.state.quarantined.load(Ordering::Acquire));
        (request, release_tx, exit_rx)
    }

    #[tokio::test]
    async fn repeated_replacements_reclaim_completed_retired_handles() {
        let pool = test_pool(test_config(1, 1, Duration::ZERO, 1));
        require_worker_completion(&pool);
        let inner = Arc::clone(&pool.inner);
        const REPLACEMENTS: usize = 12;
        for cycle in 0..REPLACEMENTS {
            let (request, release, exit) = hold_quarantined_reader(&pool).await;
            release.send(()).expect("reader is held");
            async_signal(request).await.expect("held read succeeds");
            signal(&exit, "retired reader exit hung");
            let workers = inner.workers.lock().unwrap();
            assert_eq!(workers.active.len(), 1, "cycle {cycle}");
            assert!(
                workers.retired.len() <= 1,
                "cycle {cycle}: completed handles accumulate"
            );
        }
        drop(pool);
        assert_eq!(
            inner.worker_exit_count.load(Ordering::Acquire),
            REPLACEMENTS + 1
        );
        let workers = inner.workers.lock().unwrap();
        assert!(workers.active.is_empty());
        assert!(workers.retired.is_empty());
    }

    #[tokio::test]
    async fn shutdown_joins_a_quarantined_reader_before_it_can_replace_itself() {
        let pool = test_pool(test_config(1, 1, Duration::ZERO, 1));
        let inner = Arc::clone(&pool.inner);
        let (request, release, exit) = hold_quarantined_reader(&pool).await;
        let (joining_tx, joining_rx) = mpsc::channel();
        // The installed waiter observes shutdown after the registry has been
        // drained, while the real reader still holds its request's release gate.
        *inner.join_waiter.lock().unwrap() = Some(join_held_reader);
        let shutdown_inner = Arc::clone(&inner);
        // JoinWaiter is a function pointer; move its signal to the shutdown
        // thread explicitly rather than relying on another test's thread state.
        let shutdown = std::thread::spawn(move || {
            HELD_JOIN_SIGNAL.with(|slot| *slot.borrow_mut() = Some(joining_tx));
            shutdown_inner.shutdown_and_join();
        });
        signal(
            &joining_rx,
            "shutdown did not take ownership of reader handle",
        );
        assert!(inner.workers.lock().unwrap().active.is_empty());
        release
            .send(())
            .expect("reader is still held during shutdown");
        async_signal(request)
            .await
            .expect("admitted read completes");
        signal(&exit, "shutdown reader exit hung");
        join_guarded(shutdown);
        assert_eq!(inner.worker_exit_count.load(Ordering::Acquire), 1);
        assert!(inner.workers.lock().unwrap().retired.is_empty());
        drop(pool);
    }

    thread_local! {
        static HELD_JOIN_SIGNAL: std::cell::RefCell<Option<mpsc::Sender<()>>> = const { std::cell::RefCell::new(None) };
    }

    fn join_held_reader(handle: std::thread::JoinHandle<()>) {
        HELD_JOIN_SIGNAL.with(|slot| slot.borrow_mut().take().unwrap().send(()).unwrap());
        join_guarded(handle);
    }

    #[tokio::test(start_paused = true)]
    async fn nonresponsive_worker_is_quarantined_then_replaced_only_after_returning() {
        let (pool, mut watchdogs) =
            controlled_pool(test_config(1, 1, Duration::from_millis(20), 1));
        require_worker_completion(&pool);
        let pool = Arc::new(pool);
        let (lifecycle_tx, mut lifecycle_rx) =
            tokio::sync::mpsc::unbounded_channel::<WorkerLifecycleEvent>();
        *pool
            .inner
            .lifecycle_events
            .lock()
            .expect("reader lifecycle event lock") = Some(lifecycle_tx);
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (started_tx, started_rx) = std::sync::mpsc::sync_channel(1);
        let active_pool = Arc::clone(&pool);
        let mut active_task = Box::pin(async move {
            active_pool
                .submit_at(
                    active_pool.now() + Duration::from_secs(30),
                    Duration::from_millis(15),
                    move |_, _| {
                        let _ = started_tx.send(());
                        // Deliberately ignores SQLite's interrupt handle: this is
                        // the adversarial worker required by A3c.
                        // The test controls its return explicitly so worker
                        // retirement is not ordered by a sleep or wall clock.
                        signal(&release_rx, "test releases the active worker");
                        Ok::<_, crate::ReadLaneError>(())
                    },
                )
                .await
        });
        poll_pending(active_task.as_mut()).await;
        signal(&started_rx, "worker started");
        tokio::time::advance(Duration::from_secs(30)).await;
        let timed_out = active_task.await.expect_err("deadline");
        tokio::time::resume();
        assert_eq!(
            timed_out,
            crate::ReadLaneError::DeadlineExpired {
                stage: "executing active query",
                budget_ms: 15,
                elapsed_ms: 15,
            }
        );
        let check = async_signal(watchdogs.recv())
            .await
            .expect("quarantine check scheduled");
        check();
        // Lifecycle notifications are the completion signal.
        let quarantine_event = async_signal(lifecycle_rx.recv())
            .await
            .expect("reader lifecycle event channel remains open");
        assert_eq!(quarantine_event, WorkerLifecycleEvent::Quarantined);
        let quarantined = &pool.inner.metrics;
        assert_eq!(
            quarantined
                .current_quarantined_workers
                .load(Ordering::Relaxed),
            1
        );
        assert_eq!(
            quarantined.pool_size.load(Ordering::Relaxed),
            1,
            "no early replacement is allowed"
        );
        let exhausted = pool
            .submit(Duration::from_millis(20), |_, _| {
                Ok::<_, crate::ReadLaneError>(())
            })
            .await
            .expect_err("quarantine exhaustion rejects new reads");
        assert!(matches!(
            exhausted,
            crate::ReadLaneError::Saturated {
                reason: "reader quarantine budget exhausted"
            }
        ));
        release_tx
            .send(())
            .expect("active worker is waiting for the release signal");
        let replacement_event = async_signal(lifecycle_rx.recv())
            .await
            .expect("reader lifecycle event channel remains open");
        assert_eq!(replacement_event, WorkerLifecycleEvent::RetiredReplaced);
        let replaced = &pool.inner.metrics;
        assert_eq!(
            replaced.current_quarantined_workers.load(Ordering::Relaxed),
            0
        );
        assert_eq!(replaced.retired_replaced_workers.load(Ordering::Relaxed), 1);
        assert_eq!(replaced.pool_size.load(Ordering::Relaxed), 1);
        assert_eq!(
            signaled_read(&pool, |_, _| { Ok::<_, crate::ReadLaneError>("reclaimed") })
                .await
                .expect("replacement serves a new request"),
            "reclaimed"
        );
        let metrics = &pool.inner.metrics;
        assert_eq!(metrics.quarantined.load(Ordering::Relaxed), 1);
        assert_eq!(metrics.interrupted_while_active.load(Ordering::Relaxed), 1);
        assert_eq!(
            metrics
                .quarantine_exhausted_rejections
                .load(Ordering::Relaxed),
            1
        );
        let pool = Arc::try_unwrap(pool).expect("completed task releases its pool owner");
        let surviving_owner = pool.clone();
        let exited = pool.inner.worker_exit_count();
        let inner = Arc::clone(&pool.inner);
        drop(pool);
        assert_eq!(
            inner.shutdown_count(),
            0,
            "a remaining owner must keep the replacement reader alive"
        );
        assert_eq!(
            signaled_read(&surviving_owner, |_, _| {
                Ok::<_, crate::ReadLaneError>("replacement-still-serving")
            })
            .await
            .expect("replacement remains available until the final owner drops"),
            "replacement-still-serving"
        );
        drop(surviving_owner);
        assert_eq!(inner.shutdown_count(), 1);
        assert_eq!(
            exited.load(Ordering::Acquire),
            2,
            "final drop must join a quarantined worker's retired handle and its replacement"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn active_sqlite_statement_is_interrupted_and_worker_capacity_is_reclaimed() {
        let (pool, mut watchdogs) =
            controlled_pool(test_config(1, 1, Duration::from_millis(100), 1));
        let (reclaimed_tx, reclaimed_rx) = std::sync::mpsc::channel();
        *pool.inner.workers.lock().expect("reader registry").active[0]
            .state
            .reclaimed
            .lock()
            .expect("reclamation signal") = Some(reclaimed_tx);
        let (started_tx, started_rx) = std::sync::mpsc::sync_channel(1);
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (interrupted_tx, interrupted_rx) = std::sync::mpsc::sync_channel(1);
        let mut query = Box::pin(pool.submit_at(
            pool.now() + Duration::from_secs(30),
            Duration::from_millis(500),
            move |connection, _| {
                // Prepare before installing the hook: SQLite may invoke a
                // progress callback during preparation, before a VM is active.
                let mut statement = connection
                    .prepare(
                        "WITH RECURSIVE count(value) AS (
                         VALUES(0)
                         UNION ALL
                         SELECT value + 1 FROM count WHERE value < 10
                     )
                     SELECT sum(value) FROM count;",
                    )
                    .expect("prepare controlled SQLite query");
                let mut control = Some((started_tx, release_rx));
                unsafe extern "C" fn hold(context: *mut std::ffi::c_void) -> i32 {
                    // SAFETY: the callback is installed only during this query on
                    // its owning worker; control stays live until it is removed.
                    let control = unsafe {
                        &mut *context.cast::<Option<(
                            std::sync::mpsc::SyncSender<()>,
                            std::sync::mpsc::Receiver<()>,
                        )>>()
                    };
                    if let Some((started, release)) = control.take() {
                        let _ = started.send(());
                        signal(&release, "test releases held SQLite VM");
                    }
                    0
                }
                // SAFETY: this worker exclusively owns the connection. SQLite's
                // callback borrows control only during query_row, then is removed.
                unsafe {
                    rusqlite::ffi::sqlite3_progress_handler(
                        connection.handle(),
                        1,
                        Some(hold),
                        (&mut control
                            as *mut Option<(
                                std::sync::mpsc::SyncSender<()>,
                                std::sync::mpsc::Receiver<()>,
                            )>)
                            .cast(),
                    );
                }
                let result = statement.query_row([], |_| Ok(()));
                // SAFETY: remove the callback before its stack context is dropped.
                unsafe {
                    rusqlite::ffi::sqlite3_progress_handler(
                        connection.handle(),
                        0,
                        None,
                        std::ptr::null_mut(),
                    );
                }
                let interrupted = matches!(
                    &result,
                    Err(rusqlite::Error::SqliteFailure(error, _))
                        if error.code == rusqlite::ErrorCode::OperationInterrupted
                );
                let _ = interrupted_tx.send(interrupted);
                result.map_err(|error| crate::ReadLaneError::Unavailable {
                    message: error.to_string(),
                })
            },
        ));
        poll_pending(query.as_mut()).await;
        signal(&started_rx, "statement is executing");
        tokio::time::advance(Duration::from_secs(30)).await;
        let timed_out = query
            .await
            .expect_err("active query reaches the controlled deadline");
        tokio::time::resume();
        release_tx
            .send(())
            .expect("query remains held until interrupted");
        assert_eq!(
            timed_out,
            crate::ReadLaneError::DeadlineExpired {
                stage: "executing active query",
                budget_ms: 500,
                elapsed_ms: 500,
            }
        );
        assert!(
            signal(&interrupted_rx, "worker reports query termination"),
            "the worker must observe SQLite's interrupt, not merely abandon the query"
        );
        signal(&reclaimed_rx, "reader reclaimed the interrupted request");
        let check = async_signal(watchdogs.recv())
            .await
            .expect("quarantine check scheduled");
        check();
        assert_eq!(
            signaled_read(&pool, |connection, _| {
                connection
                    .query_row("SELECT 1;", [], |row| row.get::<_, i64>(0))
                    .map_err(|error| crate::ReadLaneError::Unavailable {
                        message: error.to_string(),
                    })
            })
            .await
            .expect("interrupted worker remains reusable"),
            1
        );
        let metrics = &pool.inner.metrics;
        assert_eq!(metrics.interrupted_while_active.load(Ordering::Relaxed), 1);
        assert_eq!(
            metrics.current_quarantined_workers.load(Ordering::Relaxed),
            0
        );
        assert_eq!(metrics.pool_size.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn stale_expiry_and_quarantine_cannot_cross_request_turnover() {
        let (pool, mut watchdogs) = controlled_pool(test_config(1, 2, Duration::ZERO, 1));
        let stale = pool.reserve_worker().expect("worker reservation");
        let state = Arc::clone(&stale.state);
        let worker_id = stale.id;
        let old_id = super::RequestId(pool.inner.next_request.load(Ordering::Relaxed));
        let (arrived_tx, arrived_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        *state.after_clear.lock().expect("transition gate") = Some(super::RequestTransitionGate {
            arrived: arrived_tx,
            release: release_rx,
        });
        assert_eq!(
            signaled_read(&pool, |connection, _| {
                connection
                    .query_row("SELECT 1", [], |row| row.get::<_, i64>(0))
                    .map_err(|error| crate::ReadLaneError::Unavailable {
                        message: error.to_string(),
                    })
            })
            .await
            .expect("first request"),
            1
        );
        signal(&arrived_rx, "worker cleared old request");
        let (reclaimed_tx, reclaimed_rx) = std::sync::mpsc::channel();
        *state.reclaimed.lock().expect("reclamation signal") = Some(reclaimed_tx);
        let mut next =
            Box::pin(
                pool.submit_at(pool.now() + HANG_GUARD, HANG_GUARD, |connection, _| {
                    connection
                        .query_row("SELECT 2", [], |row| row.get::<_, i64>(0))
                        .map_err(|error| crate::ReadLaneError::Unavailable {
                            message: error.to_string(),
                        })
                }),
            );
        poll_pending(next.as_mut()).await;
        let outcome = pool.expire_waiting_request(stale, old_id, Duration::ZERO);
        assert!(matches!(
            outcome,
            crate::ReadLaneError::DeadlineExpired {
                stage: "waiting in queue",
                ..
            }
        ));
        pool.inner.quarantine_if_still_active(worker_id, old_id);
        assert!(!state.quarantined.load(Ordering::Acquire));
        assert!(
            watchdogs.try_recv().is_err(),
            "stale expiry did not schedule quarantine"
        );
        release_tx
            .send(())
            .expect("worker waits before next activation");
        signal(&reclaimed_rx, "next real request reclaimed");
        assert_eq!(next.await.expect("next request is uninterrupted"), 2);
        assert_eq!(
            pool.inner
                .metrics
                .interrupted_while_active
                .load(Ordering::Relaxed),
            0
        );
        assert_eq!(pool.inner.metrics.quarantined.load(Ordering::Relaxed), 0);
    }

    async fn checked_action_fences_turnover(quarantine: bool) {
        let (pool, mut watchdogs) = controlled_pool(test_config(1, 2, Duration::ZERO, 1));
        let pool = Arc::new(pool);
        let reservation = pool.reserve_worker().expect("native worker");
        let state = Arc::clone(&reservation.state);
        let id = super::RequestId(pool.inner.next_request.load(Ordering::Relaxed));
        let (events_tx, mut events_rx) = tokio::sync::mpsc::unbounded_channel();
        *pool
            .inner
            .lifecycle_events
            .lock()
            .expect("lifecycle observer") = Some(events_tx);
        let (reclaimed_tx, reclaimed_rx) = std::sync::mpsc::channel();
        *state.reclaimed.lock().expect("reclamation observer") = Some(reclaimed_tx);
        let (checked_tx, checked_rx) = std::sync::mpsc::channel();
        let (proceed_tx, proceed_rx) = std::sync::mpsc::channel();
        let gate = Some(super::RequestTransitionGate {
            arrived: checked_tx,
            release: proceed_rx,
        });
        if quarantine {
            *state.before_quarantine.lock().expect("quarantine gate") = gate;
        } else {
            *state.before_interrupt.lock().expect("interrupt gate") = gate;
        }
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (sql_complete_tx, sql_complete_rx) = std::sync::mpsc::channel();
        let mut first =
            Box::pin(
                pool.submit_at(pool.now() + HANG_GUARD, HANG_GUARD, move |connection, _| {
                    started_tx.send(()).expect("test observes execution");
                    signal(&release_rx, "test releases first request");
                    let result = connection
                        .query_row("SELECT 1", [], |row| row.get::<_, i64>(0))
                        .map_err(|error| crate::ReadLaneError::Unavailable {
                            message: error.to_string(),
                        });
                    sql_complete_tx
                        .send(())
                        .expect("test observes completed SQL");
                    result
                }),
            );
        poll_pending(first.as_mut()).await;
        signal(&started_rx, "first request active");
        let checked = if quarantine {
            let outcome = pool.expire_waiting_request(reservation, id, Duration::ZERO);
            assert!(matches!(
                outcome,
                crate::ReadLaneError::DeadlineExpired {
                    stage: "executing active query",
                    ..
                }
            ));
            let check = async_signal(watchdogs.recv())
                .await
                .expect("watchdog action");
            std::thread::spawn(check)
        } else {
            let expirer = Arc::clone(&pool);
            std::thread::spawn(move || {
                let outcome = expirer.expire_waiting_request(reservation, id, Duration::ZERO);
                assert!(matches!(
                    outcome,
                    crate::ReadLaneError::DeadlineExpired {
                        stage: "executing active query",
                        ..
                    }
                ));
            })
        };
        signal(&checked_rx, "handler checked the live request");
        assert!(
            matches!(
                state.active_request.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            ),
            "request turnover remains fenced through the checked action"
        );
        release_tx
            .send(())
            .expect("first request waits for release");
        // The old request finishes its SQL before interruption. Its worker
        // cannot clear the request ID until the checked action releases the lock.
        signal(&sql_complete_rx, "first SQL completed");
        proceed_tx.send(()).expect("checked action waits for test");
        join_guarded(checked);
        signal(&reclaimed_rx, "first request reclaimed");
        assert_eq!(first.await.expect("first native read"), 1);
        if quarantine {
            assert_eq!(
                async_signal(events_rx.recv())
                    .await
                    .expect("quarantine event"),
                WorkerLifecycleEvent::Quarantined
            );
            assert_eq!(
                async_signal(events_rx.recv())
                    .await
                    .expect("replacement event"),
                WorkerLifecycleEvent::RetiredReplaced
            );
        } else {
            async_signal(watchdogs.recv())
                .await
                .expect("delayed watchdog")();
        }
        assert_eq!(
            signaled_read(&pool, |connection, _| {
                connection
                    .query_row("SELECT 2", [], |row| row.get::<_, i64>(0))
                    .map_err(|error| crate::ReadLaneError::Unavailable {
                        message: error.to_string(),
                    })
            })
            .await
            .expect("next native request is uninterrupted"),
            2
        );
        assert_eq!(
            pool.inner.metrics.quarantined.load(Ordering::Relaxed),
            u64::from(quarantine)
        );
        assert_eq!(
            pool.inner
                .metrics
                .current_quarantined_workers
                .load(Ordering::Relaxed),
            0
        );
    }

    #[tokio::test]
    async fn checked_interrupt_is_atomic_with_request_turnover() {
        checked_action_fences_turnover(false).await;
    }

    #[tokio::test]
    async fn checked_quarantine_is_atomic_with_request_reclamation() {
        checked_action_fences_turnover(true).await;
    }

    async fn wait_for_metrics(
        pool: &ReaderPool,
        predicate: impl Fn(&super::ReaderLaneMetrics) -> bool,
    ) {
        loop {
            let changed = pool.inner.metrics.changed.notified();
            if predicate(&pool.inner.metrics) {
                return;
            }
            async_signal(changed).await;
        }
    }
}
