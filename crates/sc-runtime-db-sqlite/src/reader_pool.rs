//! Shared bounded substrate for all SQLite read lanes.
//!
//! A lane owns independent defensive read-only connections. The workers are
//! deliberately OS threads because rusqlite connections are thread-affine, but
//! Tokio callers only await bounded channels and oneshots: normal read fan-out
//! never passes through a global blocking bridge.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use crate::shared_db::SharedDbTarget;
use crate::shared_db_reader_lanes::open_read_connection_for_target;
use crate::{AtmError, ReadLaneError};
use rusqlite::{Connection, InterruptHandle};

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorkerStatus {
    Ready = 0,
    Quarantined = 1,
}

impl WorkerStatus {
    fn load(source: &AtomicUsize) -> Self {
        match source.load(Ordering::Acquire) {
            value if value == Self::Ready as usize => Self::Ready,
            _ => Self::Quarantined,
        }
    }

    fn compare_exchange(source: &AtomicUsize, current: Self, next: Self) -> Result<usize, usize> {
        source.compare_exchange(
            current as usize,
            next as usize,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RequestId(usize);

impl RequestId {
    const NONE: usize = usize::MAX;

    fn next(source: &AtomicUsize) -> Self {
        Self(source.fetch_add(1, Ordering::Relaxed))
    }

    fn is_active(source: &AtomicUsize, expected: Self) -> bool {
        source.load(Ordering::Acquire) == expected.0
    }

    fn activate(self, source: &AtomicUsize) {
        source.store(self.0, Ordering::Release);
    }

    fn clear(source: &AtomicUsize) {
        source.store(Self::NONE, Ordering::Release);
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

pub(crate) const DEFAULT_MAX_READER_CONNECTIONS: NonZeroUsize =
    NonZeroUsize::MIN.saturating_add(31);

/// The one composition-owned shared-read-pool configuration surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedReadPoolConfig {
    pub(crate) pool: ReaderPoolConfig,
    pub(crate) max_connections: NonZeroUsize,
}

impl Default for SharedReadPoolConfig {
    fn default() -> Self {
        Self {
            pool: ReaderPoolConfig::shared_defaults(),
            max_connections: DEFAULT_MAX_READER_CONNECTIONS,
        }
    }
}

impl SharedReadPoolConfig {
    pub(crate) fn validate(self) -> Result<(), AtmError> {
        validate_connection_budget(self.pool, self.max_connections)
    }
}

pub(crate) fn validate_connection_budget(
    pool: ReaderPoolConfig,
    max_connections: NonZeroUsize,
) -> Result<(), AtmError> {
    let worst_case = 1usize
        .saturating_add(pool.pool_size.get())
        .saturating_add(pool.max_quarantined.get())
        .saturating_add(1); // analyst RO connection
    if pool.max_quarantined > pool.pool_size || worst_case > max_connections.get() {
        return Err(AtmError::validation(format!(
            "SQLite shared reader connection budget is invalid: writer=1, read_pool={}, read_max_quarantined={}, analyst=1, total={worst_case}, max_connections={max_connections}",
            pool.pool_size.get(),
            pool.max_quarantined.get(),
        )));
    }
    Ok(())
}

struct PoolInner {
    lane: &'static str,
    target: Arc<SharedDbTarget>,
    config: ReaderPoolConfig,
    queue_per_worker: usize,
    workers: Mutex<WorkerRegistry>,
    shutting_down: AtomicBool,
    next_worker_index: AtomicUsize,
    next_worker_id: AtomicUsize,
    next_request: AtomicUsize,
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
    retired: Vec<thread::JoinHandle<()>>,
}

struct WorkerState {
    status: AtomicUsize,
    active: AtomicBool,
    active_request: AtomicUsize,
}

struct WorkerReservation {
    id: usize,
    sender: tokio::sync::mpsc::Sender<WorkerMessage>,
    interrupt: Arc<InterruptHandle>,
    state: Arc<WorkerState>,
}

struct Request {
    id: RequestId,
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
    pub(crate) fn start(
        lane: &'static str,
        target: Arc<SharedDbTarget>,
        config: ReaderPoolConfig,
    ) -> Result<Self, AtmError> {
        if config.max_quarantined > config.pool_size {
            return Err(AtmError::validation(format!(
                "SQLite {lane} reader pool requires max_quarantined <= pool_size"
            )));
        }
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

    pub(crate) async fn submit<T, F>(
        &self,
        deadline: Duration,
        operation: F,
    ) -> Result<T, ReadLaneError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection, &SharedDbTarget) -> Result<T, ReadLaneError> + Send + 'static,
    {
        self.submit_at(deadline_at(deadline)?, deadline, operation)
            .await
    }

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
            deadline: expires_at,
            run: Box::new(move |connection, target, disposition| {
                let result = match disposition {
                    RequestDisposition::Execute => operation(connection, target),
                    RequestDisposition::ExpiredInQueue => {
                        Err(deadline_expired("waiting in queue", deadline))
                    }
                    RequestDisposition::Rejected(error) => Err(error),
                };
                let _ = reply.send(result);
            }),
        };
        let remaining = expires_at.saturating_duration_since(Instant::now());
        match tokio::time::timeout(
            remaining,
            reservation.sender.send(WorkerMessage::Request(request)),
        )
        .await
        {
            Err(_) => {
                return Err(deadline_expired("waiting in queue", deadline));
            }
            Ok(Err(_)) => {
                return Err(reader_closed("reader worker stopped"));
            }
            Ok(Ok(())) => {}
        }
        let remaining = expires_at.saturating_duration_since(Instant::now());
        match tokio::time::timeout(remaining, response).await {
            Err(_) => Err(self.expire_waiting_request(reservation, request_id, deadline)),
            Ok(Err(_)) => Err(reader_closed("reader worker closed its reply channel")),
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
        thread::spawn(move || {
            // A watchdog is exceptional cleanup, not a Tokio request task.
            // Park gives the thread no runnable work during its grace delay.
            thread::park_timeout(grace);
            if !pool.shutting_down.load(Ordering::Acquire)
                && reservation.state.active.load(Ordering::Acquire)
                && RequestId::is_active(&reservation.state.active_request, request_id)
            {
                pool.quarantine_if_still_active(reservation.id, request_id);
            }
        });
    }

    fn expire_waiting_request(
        &self,
        reservation: WorkerReservation,
        request_id: RequestId,
        deadline: Duration,
    ) -> ReadLaneError {
        if reservation.state.active.load(Ordering::Acquire)
            && RequestId::is_active(&reservation.state.active_request, request_id)
        {
            reservation.interrupt.interrupt();
            self.schedule_quarantine(reservation, request_id);
            deadline_expired("executing active query", deadline)
        } else {
            deadline_expired("waiting in queue", deadline)
        }
    }
}

impl Drop for PoolShutdownGuard {
    fn drop(&mut self) {
        self.inner.shutdown_and_join();
    }
}

fn reader_closed(message: &str) -> ReadLaneError {
    crate::shared_db::read_lane_storage_error(
        AtmError::daemon_unavailable(message).with_kind(Some(sc_storage::StorageErrorKind::Closed)),
    )
}

fn deadline_at(deadline: Duration) -> Result<Instant, ReadLaneError> {
    Instant::now()
        .checked_add(deadline)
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
    fn workers(&self) -> MutexGuard<'_, WorkerRegistry> {
        self.workers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn worker_count(&self) -> usize {
        self.workers().active.len()
    }

    fn spawn_worker(self: &Arc<Self>, id: usize) -> Result<(), AtmError> {
        // Hold the registry lock through registration so shutdown either sees
        // this worker's handle or prevents it from being created at all.
        let mut workers = self.workers();
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(AtmError::daemon_unavailable(format!(
                "SQLite {} reader pool is shutting down",
                self.lane
            )));
        }
        let connection = open_read_connection_for_target(self.target.as_ref())?;
        let interrupt = Arc::new(connection.get_interrupt_handle());
        let (sender, receiver) = tokio::sync::mpsc::channel(self.queue_per_worker);
        let state = Arc::new(WorkerState {
            status: AtomicUsize::new(WorkerStatus::Ready as usize),
            active: AtomicBool::new(false),
            active_request: AtomicUsize::new(RequestId::NONE),
        });
        let weak = Arc::downgrade(self);
        let worker_state = Arc::clone(&state);
        let worker_target = Arc::clone(&self.target);
        let lane = self.lane;
        #[cfg(test)]
        let worker_exit_count = Arc::clone(&self.worker_exit_count);
        let handle = thread::Builder::new()
            .name(format!("atm-sqlite-{lane}-reader-{id}"))
            .spawn(move || {
                let retired = run_worker(
                    connection,
                    Arc::clone(&worker_target),
                    receiver,
                    worker_state,
                );
                // The SQLite connection has to be dropped before a replacement
                // exists; this is the quarantine lifecycle's hard resource cap.
                if retired && let Some(pool) = Weak::upgrade(&weak) {
                    pool.retire_and_replace(id);
                }
                #[cfg(test)]
                worker_exit_count.fetch_add(1, Ordering::Relaxed);
            })
            .map_err(|error| {
                AtmError::daemon_unavailable(format!(
                    "failed to start SQLite {lane} reader worker {id}: {error}"
                ))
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
            return Err(ReadLaneError::Unavailable {
                message: "reader pool is shutting down".to_owned(),
            });
        }
        let workers = self.workers();
        if !workers.active.is_empty()
            && workers
                .active
                .iter()
                .all(|worker| worker.sender.is_closed())
        {
            return Err(reader_closed("reader workers stopped"));
        }
        let quarantined = workers
            .active
            .iter()
            .filter(|worker| WorkerStatus::load(&worker.state.status) == WorkerStatus::Quarantined)
            .count();
        if quarantined >= self.config.max_quarantined.get() {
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
        for offset in 0..count {
            let worker = &workers.active[(start + offset) % count];
            if WorkerStatus::load(&worker.state.status) == WorkerStatus::Ready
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
        Err(ReadLaneError::Saturated {
            reason: "all bounded reader queues are full",
        })
    }

    fn quarantine_if_still_active(&self, worker_id: usize, request_id: RequestId) {
        let workers = self.workers();
        let Some(worker) = workers.active.iter().find(|worker| worker.id == worker_id) else {
            return;
        };
        if !worker.state.active.load(Ordering::Acquire)
            || !RequestId::is_active(&worker.state.active_request, request_id)
        {
            return;
        }
        let existing = workers
            .active
            .iter()
            .filter(|candidate| {
                WorkerStatus::load(&candidate.state.status) == WorkerStatus::Quarantined
            })
            .count();
        if existing >= self.config.max_quarantined.get() {
            return;
        }
        if WorkerStatus::compare_exchange(
            &worker.state.status,
            WorkerStatus::Ready,
            WorkerStatus::Quarantined,
        )
        .is_ok()
        {
            #[cfg(test)]
            self.emit_lifecycle_event(WorkerLifecycleEvent::Quarantined);
        }
    }

    fn retire_and_replace(self: &Arc<Self>, worker_id: usize) {
        let was_quarantined = {
            let mut workers = self.workers();
            let Some(position) = workers
                .active
                .iter()
                .position(|worker| worker.id == worker_id)
            else {
                return;
            };
            let worker = workers.active.remove(position);
            let was_quarantined =
                WorkerStatus::load(&worker.state.status) == WorkerStatus::Quarantined;
            workers.retired.push(worker.handle);
            was_quarantined
        };
        if !was_quarantined {
            return;
        }
        if self.shutting_down.load(Ordering::Acquire) {
            return;
        }
        let replacement_id = self.next_worker_id.fetch_add(1, Ordering::Relaxed);
        if self.spawn_worker(replacement_id).is_err() {
            tracing::warn!(
                worker_id,
                replacement_id,
                "reader worker replacement failed; capacity restored"
            );
        } else {
            #[cfg(test)]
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
            let mut workers = self.workers();
            (
                std::mem::take(&mut workers.active),
                std::mem::take(&mut workers.retired),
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
) -> bool {
    while let Some(message) = receiver.blocking_recv() {
        let WorkerMessage::Request(request) = message else {
            return false;
        };
        let now = Instant::now();
        if WorkerStatus::load(&state.status) != WorkerStatus::Ready {
            (request.run)(
                &connection,
                target.as_ref(),
                RequestDisposition::Rejected(ReadLaneError::Saturated {
                    reason: "reader worker is quarantined",
                }),
            );
            continue;
        }
        if now >= request.deadline {
            (request.run)(
                &connection,
                target.as_ref(),
                RequestDisposition::ExpiredInQueue,
            );
            continue;
        }
        request.id.activate(&state.active_request);
        state.active.store(true, Ordering::Release);
        (request.run)(&connection, target.as_ref(), RequestDisposition::Execute);
        state.active.store(false, Ordering::Release);
        RequestId::clear(&state.active_request);
        if WorkerStatus::load(&state.status) == WorkerStatus::Quarantined {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    mod errors;
    use super::{
        DEFAULT_MAX_READER_CONNECTIONS, ReaderPool, ReaderPoolConfig, WorkerLifecycleEvent,
        deadline_at, validate_connection_budget,
    };
    use crate::shared_db::SharedDbTarget;
    use std::num::NonZeroUsize;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier, mpsc};
    use std::time::Duration;

    const FAILURE_GUARD: Duration = Duration::from_secs(1800);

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
            request_deadline: FAILURE_GUARD,
            shutdown_join_deadline: FAILURE_GUARD,
            max_quarantined: NonZeroUsize::new(max_quarantined)
                .expect("non-zero test quarantine budget"),
        }
    }

    #[test]
    fn documented_default_connection_budget_is_within_the_cap() {
        let config = ReaderPoolConfig::shared_defaults();
        assert_eq!(
            [
                config.pool_size.get(),
                config.queue_depth.get(),
                config.max_quarantined.get()
            ],
            [8, 32, 8]
        );
        assert_eq!(DEFAULT_MAX_READER_CONNECTIONS.get(), 32);
        validate_connection_budget(
            ReaderPoolConfig::shared_defaults(),
            DEFAULT_MAX_READER_CONNECTIONS,
        )
        .expect("1 writer + 8 shared reads + 8 quarantined + 1 analyst = 18");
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
        let pool = test_pool(test_config(2, 2, FAILURE_GUARD, 2));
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
        let pool = test_pool(test_config(2, 2, FAILURE_GUARD, 2));
        let surviving_owner = pool.clone();
        let exited = pool.inner.worker_exit_count();
        drop(pool);

        assert_eq!(
            exited.load(Ordering::Acquire),
            0,
            "dropping one owner must not begin worker shutdown"
        );
        assert_eq!(
            surviving_owner
                .submit(FAILURE_GUARD, |_, _| {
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
    fn concurrent_last_reader_pool_drops_trigger_exactly_one_shutdown() {
        let pool = test_pool(test_config(2, 2, FAILURE_GUARD, 2));
        let other_owner = pool.clone();
        let exited = pool.inner.worker_exit_count();
        let shutdowns = Arc::clone(&pool.inner);
        let barrier = Arc::new(Barrier::new(2));

        std::thread::scope(|scope| {
            let first_barrier = Arc::clone(&barrier);
            scope.spawn(move || {
                first_barrier.wait();
                drop(pool);
            });
            let second_barrier = Arc::clone(&barrier);
            scope.spawn(move || {
                second_barrier.wait();
                drop(other_owner);
            });
        });

        assert_eq!(shutdowns.shutdown_count(), 1);
        assert_eq!(
            exited.load(Ordering::Acquire),
            2,
            "the atomic last-owner guard must join every worker after concurrent drops"
        );
    }

    #[test]
    fn connection_budget_fails_closed_and_names_each_contributor() {
        let error = validate_connection_budget(
            ReaderPoolConfig::shared_defaults(),
            NonZeroUsize::new(17).expect("non-zero maximum connections"),
        )
        .expect_err("18 shared-read connections must not fit under a cap of 17");
        let message = error.message();
        assert!(message.contains("read_pool=8"));
        assert!(message.contains("read_max_quarantined=8"));
        assert!(message.contains("max_connections=17"));
    }

    #[test]
    fn unrepresentable_reader_deadline_fails_closed() {
        assert_eq!(
            deadline_at(Duration::MAX),
            Err(crate::ReadLaneError::DeadlineExpired {
                stage: "computing reader deadline",
                budget_ms: u64::MAX,
                elapsed_ms: u64::MAX,
            })
        );
    }

    fn assert_pending<F: std::future::Future>(mut future: std::pin::Pin<&mut F>) {
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(future.as_mut().poll(&mut context).is_pending());
    }

    #[tokio::test]
    async fn two_reader_workers_execute_independent_queries_in_parallel() {
        let pool = test_pool(test_config(2, 2, FAILURE_GUARD, 2));
        let (entered, entries) = mpsc::channel();
        let right_entered = entered.clone();
        let (release_left, left_gate) = mpsc::channel();
        let (release_right, right_gate) = mpsc::channel();
        let mut left = Box::pin(pool.submit(FAILURE_GUARD, move |_, _| {
            entered.send("left").unwrap();
            left_gate
                .recv_timeout(FAILURE_GUARD)
                .expect("hang guard: left release");
            Ok::<_, crate::ReadLaneError>("left")
        }));
        let mut right = Box::pin(pool.submit(FAILURE_GUARD, move |_, _| {
            right_entered.send("right").unwrap();
            right_gate
                .recv_timeout(FAILURE_GUARD)
                .expect("hang guard: right release");
            Ok::<_, crate::ReadLaneError>("right")
        }));
        assert_pending(left.as_mut());
        assert_pending(right.as_mut());
        // Both native workers must enter while neither operation can return.
        // Receive timeout is only a failure guard, never a boolean result.
        let mut arrived = [
            entries
                .recv_timeout(FAILURE_GUARD)
                .expect("hang guard: first worker entry"),
            entries
                .recv_timeout(FAILURE_GUARD)
                .expect("hang guard: second worker entry"),
        ];
        arrived.sort();
        assert_eq!(arrived, ["left", "right"]);
        assert_pending(left.as_mut());
        assert_pending(right.as_mut());
        release_left.send(()).unwrap();
        release_right.send(()).unwrap();
        assert_eq!(left.await.expect("left query"), "left");
        assert_eq!(right.await.expect("right query"), "right");
    }

    #[tokio::test]
    async fn bounded_queue_expires_and_rejects_saturation_without_serializing_reads() {
        let pool = test_pool(test_config(1, 1, FAILURE_GUARD, 1));
        let (release_tx, release_rx) = mpsc::channel();
        let (started_tx, started_rx) = mpsc::channel();
        let mut active_task = Box::pin(pool.submit(FAILURE_GUARD, move |_, _| {
            started_tx.send(()).unwrap();
            release_rx
                .recv_timeout(FAILURE_GUARD)
                .expect("hang guard: active release");
            Ok::<_, crate::ReadLaneError>(())
        }));
        assert_pending(active_task.as_mut());
        started_rx
            .recv_timeout(FAILURE_GUARD)
            .expect("hang guard: worker entry");
        let sender = pool.inner.workers.lock().unwrap().active[0].sender.clone();
        // Native eligibility is explicitly expired, independent of scheduling.
        let expires_at = std::time::Instant::now() - Duration::from_secs(1);
        let queued = pool
            .submit_at(
                expires_at,
                Duration::ZERO,
                |_, _| -> Result<(), crate::ReadLaneError> {
                    panic!("an already-expired queued operation must never execute")
                },
            )
            .await
            .expect_err("queued request must expire");
        assert_eq!(
            queued,
            crate::ReadLaneError::DeadlineExpired {
                stage: "waiting in queue",
                budget_ms: 0,
                elapsed_ms: 0,
            }
        );
        assert_eq!(
            sender.capacity(),
            0,
            "expired job still occupies the held worker's queue"
        );
        let saturated = pool
            .submit(FAILURE_GUARD, |_, _| Ok::<_, crate::ReadLaneError>(()))
            .await
            .expect_err("full pool plus queue must fail closed");
        assert!(matches!(saturated, crate::ReadLaneError::Saturated { .. }));
        release_tx.send(()).unwrap();
        active_task.await.expect("active request");
        // The active reply precedes the next dequeue. Reserve capacity to prove
        // that the expired request has actually left the queue before reusing it.
        let slot = tokio::time::timeout(FAILURE_GUARD, sender.reserve())
            .await
            .expect("hang guard: expired queue slot drains")
            .unwrap();
        drop(slot);
        assert_eq!(
            pool.submit(FAILURE_GUARD, |connection, _| {
                connection
                    .query_row("SELECT 1;", [], |row| row.get::<_, i64>(0))
                    .map_err(|error| crate::ReadLaneError::Unavailable {
                        message: error.to_string(),
                    })
            })
            .await
            .expect("worker accepts a read after the expired request drains"),
            1
        );
    }

    #[tokio::test(start_paused = true)]
    async fn nonresponsive_worker_is_quarantined_then_replaced_only_after_returning() {
        let pool = Arc::new(test_pool(test_config(1, 1, Duration::ZERO, 1)));
        let (lifecycle_tx, mut lifecycle_rx) =
            tokio::sync::mpsc::unbounded_channel::<WorkerLifecycleEvent>();
        *pool
            .inner
            .lifecycle_events
            .lock()
            .expect("reader lifecycle event lock") = Some(lifecycle_tx);
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (started_tx, started_rx) = std::sync::mpsc::sync_channel(1);
        // Native eligibility uses std::Instant. It stays open under the hang
        // guard; caller expiry is driven only by paused Tokio time after entry.
        let mut active_task = Box::pin(pool.submit(FAILURE_GUARD, move |_, _| {
            let _ = started_tx.send(());
            // Deliberately ignores SQLite's interrupt handle: this is the
            // adversarial worker required by A3c. The test controls its return
            // explicitly so worker retirement is not ordered by a sleep.
            release_rx
                .recv_timeout(FAILURE_GUARD)
                .expect("hang guard: active release");
            Ok::<_, crate::ReadLaneError>(())
        }));
        let waker = std::task::Waker::noop();
        let mut context = std::task::Context::from_waker(waker);
        assert!(matches!(
            std::future::Future::poll(active_task.as_mut(), &mut context),
            std::task::Poll::Pending
        ));
        started_rx
            .recv_timeout(FAILURE_GUARD)
            .expect("hang guard: worker entry");
        tokio::time::advance(FAILURE_GUARD).await;
        let timed_out = active_task.await.expect_err("deadline");
        tokio::time::resume();
        assert_eq!(
            timed_out,
            crate::ReadLaneError::DeadlineExpired {
                stage: "executing active query",
                budget_ms: FAILURE_GUARD.as_millis() as u64,
                elapsed_ms: FAILURE_GUARD.as_millis() as u64,
            }
        );
        // Lifecycle notifications are the completion signal. The timeout is
        // only a generous hang detector and cannot determine normal ordering.
        let quarantine_event = tokio::time::timeout(FAILURE_GUARD, lifecycle_rx.recv())
            .await
            .expect("nonresponsive worker enters quarantine after the interrupt grace")
            .expect("reader lifecycle event channel remains open");
        assert_eq!(quarantine_event, WorkerLifecycleEvent::Quarantined);
        {
            let workers = pool.inner.workers.lock().expect("reader pool lock");
            assert_eq!(workers.active.len(), 1, "no early replacement is allowed");
            assert_eq!(
                super::WorkerStatus::load(&workers.active[0].state.status),
                super::WorkerStatus::Quarantined
            );
        }
        let exhausted = pool
            .submit(FAILURE_GUARD, |_, _| Ok::<_, crate::ReadLaneError>(()))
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
        let replacement_event = tokio::time::timeout(FAILURE_GUARD, lifecycle_rx.recv())
            .await
            .expect("returned worker must retire and be replaced after its connection drops")
            .expect("reader lifecycle event channel remains open");
        assert_eq!(replacement_event, WorkerLifecycleEvent::RetiredReplaced);
        {
            let workers = pool.inner.workers.lock().expect("reader pool lock");
            assert_eq!(workers.active.len(), 1, "replacement restores one worker");
            assert_eq!(workers.retired.len(), 1, "quarantined worker was retired");
            assert_eq!(
                super::WorkerStatus::load(&workers.active[0].state.status),
                super::WorkerStatus::Ready
            );
        }
        assert_eq!(
            pool.submit(FAILURE_GUARD, |_, _| {
                Ok::<_, crate::ReadLaneError>("reclaimed")
            })
            .await
            .expect("replacement serves a new request"),
            "reclaimed"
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
            surviving_owner
                .submit(FAILURE_GUARD, |_, _| {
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
        let pool = test_pool(test_config(1, 1, FAILURE_GUARD, 1));
        let (started_tx, started_rx) = std::sync::mpsc::sync_channel(1);
        let (interrupted_tx, interrupted_rx) = std::sync::mpsc::sync_channel(1);
        // Native eligibility uses std::Instant. It stays open under the hang
        // guard; caller expiry is driven only by paused Tokio time after entry.
        let mut active_task = Box::pin(pool.submit(FAILURE_GUARD, move |connection, _| {
            let mut statement = connection
                .prepare(
                    "WITH RECURSIVE count(value) AS (
                         VALUES(0)
                         UNION ALL
                         SELECT value + 1 FROM count
                     )
                     SELECT value FROM count;",
                )
                .map_err(|error| crate::ReadLaneError::Unavailable {
                    message: error.to_string(),
                })?;
            let mut rows =
                statement
                    .query([])
                    .map_err(|error| crate::ReadLaneError::Unavailable {
                        message: error.to_string(),
                    })?;
            match rows.next() {
                Ok(Some(_)) => {}
                Ok(None) => return Ok(()),
                Err(error) => {
                    let interrupted = matches!(
                        &error,
                        rusqlite::Error::SqliteFailure(sqlite_error, _)
                            if sqlite_error.code == rusqlite::ErrorCode::OperationInterrupted
                    );
                    let _ = interrupted_tx.send(interrupted);
                    return Err(crate::ReadLaneError::Unavailable {
                        message: error.to_string(),
                    });
                }
            }
            started_tx.send(()).expect("test waits for the first row");
            loop {
                match rows.next() {
                    Ok(Some(_)) => {}
                    Ok(None) => return Ok(()),
                    Err(error) => {
                        let interrupted = matches!(
                            &error,
                            rusqlite::Error::SqliteFailure(sqlite_error, _)
                                if sqlite_error.code == rusqlite::ErrorCode::OperationInterrupted
                        );
                        let _ = interrupted_tx.send(interrupted);
                        return Err(crate::ReadLaneError::Unavailable {
                            message: error.to_string(),
                        });
                    }
                }
            }
        }));
        let waker = std::task::Waker::noop();
        let mut context = std::task::Context::from_waker(waker);
        assert!(matches!(
            std::future::Future::poll(active_task.as_mut(), &mut context),
            std::task::Poll::Pending
        ));
        started_rx
            .recv_timeout(FAILURE_GUARD)
            .expect("recursive statement yielded its first row before the deadline");
        tokio::time::advance(FAILURE_GUARD).await;
        let timed_out = active_task
            .await
            .expect_err("active recursive statement must reach its deadline");
        tokio::time::resume();
        assert_eq!(
            timed_out,
            crate::ReadLaneError::DeadlineExpired {
                stage: "executing active query",
                budget_ms: FAILURE_GUARD.as_millis() as u64,
                elapsed_ms: FAILURE_GUARD.as_millis() as u64,
            }
        );
        assert!(
            interrupted_rx
                .recv_timeout(FAILURE_GUARD)
                .expect("worker reports query termination"),
            "the worker must observe SQLite's interrupt, not merely abandon the query"
        );
        assert_eq!(
            pool.submit(FAILURE_GUARD, |connection, _| {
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
    }
}
