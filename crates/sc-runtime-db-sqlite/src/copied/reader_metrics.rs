#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CheckpointStatus {
    Unobserved = 0,
    Failed = 1,
    Succeeded = 2,
}

impl CheckpointStatus {
    fn load(source: &AtomicUsize) -> Self {
        match source.load(Ordering::Acquire) {
            value if value == Self::Unobserved as usize => Self::Unobserved,
            value if value == Self::Failed as usize => Self::Failed,
            value if value == Self::Succeeded as usize => Self::Succeeded,
            value => unreachable!("invalid reader checkpoint status {value}"),
        }
    }
}
impl CheckpointStatus {
    fn as_option(self) -> Option<bool> {
        match self {
            Self::Unobserved => None,
            Self::Failed => Some(false),
            Self::Succeeded => Some(true),
        }
    }
}

/// Snapshot of the per-lane counters. This is intentionally a value object so
/// observability can sample it without holding a worker or SQLite connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderLaneMetricsSnapshot {
    pub lane: &'static str,
    pub queue_depth: usize,
    pub saturated: u64,
    pub in_flight: usize,
    pub wait_nanos: u64,
    pub execution_nanos: u64,
    pub expired_in_queue: u64,
    pub interrupted_while_active: u64,
    pub quarantined: u64,
    pub current_quarantined_workers: usize,
    pub retired_replaced_workers: u64,
    pub quarantine_exhausted_rejections: u64,
    pub pool_size: usize,
    pub last_checkpoint_succeeded: Option<bool>,
    pub current_wal_frames: Option<u64>,
}

/// Backend-neutral value export for reader diagnostics. Lanes are keyed by
/// name so a future lane can join without changing this public value shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderLanesMetricsSnapshot {
    lanes: BTreeMap<&'static str, ReaderLaneMetricsSnapshot>,
}

impl ReaderLanesMetricsSnapshot {
    pub(crate) fn from_lanes(lanes: impl IntoIterator<Item = ReaderLaneMetricsSnapshot>) -> Self {
        Self {
            lanes: lanes
                .into_iter()
                .map(|snapshot| (snapshot.lane, snapshot))
                .collect(),
        }
    }
}
impl ReaderLanesMetricsSnapshot {
    #[must_use]
    pub fn lane(&self, name: &str) -> Option<&ReaderLaneMetricsSnapshot> {
        self.lanes.get(name)
    }
}
impl ReaderLanesMetricsSnapshot {
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &ReaderLaneMetricsSnapshot)> {
        self.lanes.iter().map(|(&name, snapshot)| (name, snapshot))
    }
}

#[derive(Debug)]
struct ReaderLaneMetrics {
    lane: &'static str,
    queue_depth: AtomicUsize,
    saturated: AtomicU64,
    in_flight: AtomicUsize,
    wait_nanos: AtomicU64,
    execution_nanos: AtomicU64,
    expired_in_queue: AtomicU64,
    interrupted_while_active: AtomicU64,
    quarantined: AtomicU64,
    current_quarantined_workers: AtomicUsize,
    retired_replaced_workers: AtomicU64,
    quarantine_exhausted_rejections: AtomicU64,
    pool_size: AtomicUsize,
    last_checkpoint_succeeded: AtomicUsize,
    current_wal_frames: AtomicU64,
}

impl ReaderLaneMetrics {
    fn new(lane: &'static str, pool_size: usize) -> Self {
        Self {
            lane,
            queue_depth: AtomicUsize::new(0),
            saturated: AtomicU64::new(0),
            in_flight: AtomicUsize::new(0),
            wait_nanos: AtomicU64::new(0),
            execution_nanos: AtomicU64::new(0),
            expired_in_queue: AtomicU64::new(0),
            interrupted_while_active: AtomicU64::new(0),
            quarantined: AtomicU64::new(0),
            current_quarantined_workers: AtomicUsize::new(0),
            retired_replaced_workers: AtomicU64::new(0),
            quarantine_exhausted_rejections: AtomicU64::new(0),
            pool_size: AtomicUsize::new(pool_size),
            last_checkpoint_succeeded: AtomicUsize::new(CheckpointStatus::Unobserved as usize),
            current_wal_frames: AtomicU64::new(0),
        }
    }
}
impl ReaderLaneMetrics {
    fn snapshot(&self) -> ReaderLaneMetricsSnapshot {
        let checkpoint = CheckpointStatus::load(&self.last_checkpoint_succeeded);
        ReaderLaneMetricsSnapshot {
            lane: self.lane,
            queue_depth: self.queue_depth.load(Ordering::Relaxed),
            saturated: self.saturated.load(Ordering::Relaxed),
            in_flight: self.in_flight.load(Ordering::Relaxed),
            wait_nanos: self.wait_nanos.load(Ordering::Relaxed),
            execution_nanos: self.execution_nanos.load(Ordering::Relaxed),
            expired_in_queue: self.expired_in_queue.load(Ordering::Relaxed),
            interrupted_while_active: self.interrupted_while_active.load(Ordering::Relaxed),
            quarantined: self.quarantined.load(Ordering::Relaxed),
            current_quarantined_workers: self.current_quarantined_workers.load(Ordering::Relaxed),
            retired_replaced_workers: self.retired_replaced_workers.load(Ordering::Relaxed),
            quarantine_exhausted_rejections: self
                .quarantine_exhausted_rejections
                .load(Ordering::Relaxed),
            pool_size: self.pool_size.load(Ordering::Relaxed),
            last_checkpoint_succeeded: checkpoint.as_option(),
            current_wal_frames: checkpoint
                .as_option()
                .map(|_| self.current_wal_frames.load(Ordering::Relaxed)),
        }
    }
}

impl ReaderPool {
    pub(crate) fn metrics(&self) -> ReaderLaneMetricsSnapshot {
        self.inner.metrics.snapshot()
    }
}
