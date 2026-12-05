//! The scheduler: starts and stops schedules and spawns the worker that runs them.
//!
//! [`Scheduler::start`] checks the payload size and that the expression has
//! a future occurrence before anything is written (name, expression and
//! timeout are already valid by type), draws the schedule's jitter, computes
//! its first run and stores it. [`Scheduler::spawn_worker`] starts the one
//! tokio task that ticks every active schedule. `start` and `stop` signal it
//! to reload, so a new schedule ticks without a restart.
//!
//! Scheduler operations are async; legacy synchronous stores run on tokio's
//! blocking pool so a busy provider does not block an executor thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;

#[cfg(feature = "blocking")]
use crate::SqliteScheduleStore;
use crate::constants::{DEFAULT_RELOAD_POLL, EXHAUSTED, MIN_RELOAD_POLL};
use crate::coord::RunCoord;
use crate::limits::{ScheduleLimits, encode_payload};
use crate::worker::{Report, Worker, WorkerParts};
use crate::{
    Clock, CronError, Generation, JitterSource, Job, NewSchedule, RunOutcome, Schedule, ScheduleId,
    ScheduleName, ScheduleSpec, StoreError, StoreErrorKind, Timestamp, jitter,
};
use sc_command::observability::SharedCanonicalLog;
use sc_observability_types::Level;

mod consumer;
mod run_due;

/// What the worker does with occurrences that came due while it could not run them.
///
/// Occurrences are missed while the worker is not running (process down,
/// before [`Scheduler::spawn_worker`]) or cannot wake (host suspended). An
/// occurrence counts as missed once the occurrence after it is also due.
/// A run that is merely late, with the following occurrence still in the
/// future, always runs. Either way the schedule then continues from its next
/// future occurrence, and a backlog is never run one by one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MissedTickPolicy {
    /// Replay all missed occurrences as one catch-up run as soon as the worker sees them.
    #[default]
    Coalesce,
    /// Drop missed occurrences; run again at the next future occurrence.
    Skip,
}

/// What `start`, `stop` and their async forms share, so the async forms can
/// move it onto the blocking pool.
struct Core<C, J> {
    store: Arc<dyn crate::async_store::AsyncStore>,
    restore_store: Option<Arc<crate::CronStorage>>,
    clock: Arc<C>,
    jitter: Arc<J>,
    reload: watch::Sender<u64>,
    controller: Arc<crate::operation::Controller>,
}

impl<C: Clock, J: JitterSource> Core<C, J> {
    /// The row `spec` describes, as of the clock's now: the payload checked,
    /// a future occurrence required, the jitter drawn and the next run
    /// computed. `start` and `replace_and_set_enabled` share it.
    fn new_schedule(&self, spec: ScheduleSpec) -> Result<(NewSchedule, DateTime<Utc>), CronError> {
        self.controller.mark_started();
        encode_payload(&spec.payload)?;
        spec.validate_environment()?;
        let now = self.clock.now();
        spec.expr.require_future(now)?;
        let jitter = jitter::draw(&spec.expr, now, self.jitter.as_ref());
        let next = spec.expr.next_run(jitter, now).ok_or_else(|| {
            CronError::BadExpression("expression has no future occurrence".into())
        })?;
        let schedule = NewSchedule {
            spec,
            jitter,
            next_run_at: Timestamp::from_datetime(next),
        };
        Ok((schedule, now))
    }

    async fn start(&self, spec: ScheduleSpec) -> Result<Schedule, CronError> {
        self.start_scoped(spec, None).await
    }

    async fn start_scoped(
        &self,
        spec: ScheduleSpec,
        context: Option<crate::StoreOperationContext>,
    ) -> Result<Schedule, CronError> {
        let (schedule, now) = self.new_schedule(spec)?;
        let created = crate::async_store::execute(
            Arc::clone(&self.store),
            crate::async_store::Request::Create(schedule, Timestamp::from_datetime(now)),
            context,
        )
        .await?;
        self.signal_reload();
        Ok(created)
    }

    async fn stop(
        &self,
        id: ScheduleId,
        generation: Generation,
        reason: &str,
    ) -> Result<Timestamp, CronError> {
        self.stop_scoped(id, generation, reason, None).await
    }

    async fn stop_scoped(
        &self,
        id: ScheduleId,
        generation: Generation,
        reason: &str,
        context: Option<crate::StoreOperationContext>,
    ) -> Result<Timestamp, CronError> {
        self.controller.mark_started();
        let at = Timestamp::from_datetime(self.clock.now());
        if !crate::async_store::execute::<bool>(
            Arc::clone(&self.store),
            crate::async_store::Request::Stop(id, generation, at, reason.to_owned()),
            context,
        )
        .await?
        {
            return Err(CronError::Fenced { id, generation });
        }
        self.signal_reload();
        Ok(at)
    }

    async fn set_enabled(&self, name: &ScheduleName, enabled: bool) -> Result<(), CronError> {
        self.controller.mark_started();
        if !crate::async_store::execute::<bool>(
            Arc::clone(&self.store),
            crate::async_store::Request::Flags(vec![(name.clone(), enabled)]),
            None,
        )
        .await?
        {
            return Err(CronError::NotFound(name.clone()));
        }
        self.signal_reload();
        Ok(())
    }

    async fn set_enabled_many(&self, flags: &[(ScheduleName, bool)]) -> Result<(), CronError> {
        self.controller.mark_started();
        if !crate::async_store::execute::<bool>(
            Arc::clone(&self.store),
            crate::async_store::Request::Flags(flags.to_vec()),
            None,
        )
        .await?
        {
            return Err(self
                .first_missing(flags.iter().map(|(name, _)| name))
                .await?);
        }
        self.signal_reload();
        Ok(())
    }

    async fn replace_and_set_enabled(
        &self,
        spec: ScheduleSpec,
        enabled: bool,
        flags: &[(ScheduleName, bool)],
    ) -> Result<Schedule, CronError> {
        let (schedule, now) = self.new_schedule(spec)?;
        let Some(written) = crate::async_store::execute::<Option<Schedule>>(
            Arc::clone(&self.store),
            crate::async_store::Request::Replace(
                schedule,
                enabled,
                Timestamp::from_datetime(now),
                flags.to_vec(),
            ),
            None,
        )
        .await?
        else {
            return Err(self
                .first_missing(flags.iter().map(|(name, _)| name))
                .await?);
        };
        self.signal_reload();
        Ok(written)
    }

    /// The invalid-spec error for the first of `names` with no active schedule, after
    /// a store call refused the list for one; a name gone by the time of this
    /// read is reported as the first name.
    async fn first_missing<'n>(
        &self,
        mut names: impl Iterator<Item = &'n ScheduleName> + Clone,
    ) -> Result<CronError, CronError> {
        let active: Vec<Schedule> = crate::async_store::execute(
            Arc::clone(&self.store),
            crate::async_store::Request::List,
            None,
        )
        .await?;
        let first = names.clone().next().cloned();
        let missing = names
            .find(|name| !active.iter().any(|s| s.spec.name == **name))
            .cloned()
            .or(first);
        Ok(match missing {
            Some(name) => CronError::NotFound(name),
            None => CronError::InvalidSpec("an empty list of schedules changed nothing".into()),
        })
    }

    fn signal_reload(&self) {
        self.reload
            .send_modify(|version| *version = version.wrapping_add(1));
    }
}

/// Starts, stops and runs schedules kept in a [`ScheduleStore`].
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use std::time::Duration;
///
/// use sc_cron::{
///     CronError, CronRow, CronStorage, ScheduleLimits, ScheduleSpec, Scheduler,
///     SystemClock, SystemJitter,
/// };
///
/// # async fn example<A>(adapter: A) -> Result<(), CronError>
/// # where A: sc_storage::Storage<CronRow> + sc_storage::AtomicStorage + Send + Sync + 'static {
/// let limits = ScheduleLimits::default();
/// let scheduler = Scheduler::new(
///     Arc::new(CronStorage::new(adapter, limits)),
///     Arc::new(SystemClock),
///     Arc::new(SystemJitter),
/// );
/// let spec = ScheduleSpec::new("sync", "*/30 * * * * *", Duration::from_secs(25), serde_json::json!({}))?;
/// let schedule = scheduler.start_async(spec.clone()).await?;
/// assert!(schedule.is_active());
///
/// // A second start of an active name is refused and stores nothing.
/// assert!(matches!(scheduler.start_async(spec).await, Err(CronError::AlreadyActive(_))));
/// assert_eq!(scheduler.store().list_active().await?.len(), 1);
/// # Ok::<(), CronError>(())
/// # }
/// ```
pub struct Scheduler<S, C: Clock, J: JitterSource> {
    store: Arc<S>,
    core: Arc<Core<C, J>>,
    policy: MissedTickPolicy,
    reload_poll: Duration,
    worker_live: Arc<AtomicBool>,
    coord: Arc<RunCoord>,
    environment: Arc<crate::HookEnvironmentHost>,
    #[cfg(feature = "monty")]
    hosts: Arc<crate::MontyHostRegistry>,
}

impl<S, C, J> Scheduler<S, C, J>
where
    C: Clock,
    J: JitterSource,
{
    /// Returns another handle to the same store, clock, worker, and coordination state.
    #[must_use]
    pub fn share(&self) -> Self {
        Self {
            store: Arc::clone(&self.store),
            core: Arc::clone(&self.core),
            policy: self.policy,
            reload_poll: self.reload_poll,
            worker_live: Arc::clone(&self.worker_live),
            coord: Arc::clone(&self.coord),
            environment: Arc::clone(&self.environment),
            #[cfg(feature = "monty")]
            hosts: Arc::clone(&self.hosts),
        }
    }

    /// Subscribes to how many Monty feeds are still inside a run.
    ///
    /// The count changes when a feed starts and when it leaves. A test waits
    /// on it instead of sleeping while the interpreter runs.
    #[cfg(all(test, feature = "monty"))]
    #[must_use]
    pub(crate) fn subscribe_monty_feeds(&self) -> watch::Receiver<usize> {
        self.coord.subscribe_feed_level()
    }

    /// Waits until a shutdown deadline has elapsed during a Monty feed more
    /// than `above` times.
    ///
    /// Returns false when the scheduler drops the watch.
    #[cfg(all(test, feature = "monty"))]
    pub(crate) async fn wait_monty_shutdown_deadlines(&self, above: u64) -> bool {
        let mut seen = self.coord.subscribe_shutdown_deadlines();
        seen.wait_for(|value| *value > above).await.is_ok()
    }
}

impl<S, C, J> Scheduler<S, C, J>
where
    C: Clock + 'static,
    J: JitterSource + 'static,
{
    fn build(
        store: Arc<S>,
        erased: Arc<dyn crate::async_store::AsyncStore>,
        restore_store: Option<Arc<crate::CronStorage>>,
        clock: Arc<C>,
        jitter: Arc<J>,
        logger: SharedCanonicalLog,
    ) -> Self {
        erased.attach_logger(Arc::clone(&logger));
        let event = crate::component_event(
            logger.service_name().clone(),
            "cron.scheduler",
            "logger.attached",
            Level::Info,
            "success",
            None,
            serde_json::Map::new(),
        );
        crate::events::emit(&logger, event, None);
        Self {
            store,
            core: Arc::new(Core {
                store: erased,
                restore_store,
                clock: Arc::clone(&clock),
                jitter,
                reload: watch::channel(0).0,
                controller: Arc::new(crate::operation::Controller::new()),
            }),
            policy: MissedTickPolicy::default(),
            reload_poll: DEFAULT_RELOAD_POLL,
            worker_live: Arc::new(AtomicBool::new(false)),
            coord: Arc::new(RunCoord::with_logger(logger)),
            environment: Arc::new(crate::HookEnvironmentHost::new()),
            #[cfg(feature = "monty")]
            hosts: Arc::new(crate::MontyHostRegistry::new()),
        }
    }

    /// Installs daemon-owned environment authority for future occurrences.
    #[must_use]
    pub fn with_hook_environment(mut self, host: crate::HookEnvironmentHost) -> Self {
        self.environment = Arc::new(host);
        self
    }

    /// Returns the row ceiling the store enforces.
    ///
    /// This is [`ScheduleStore::limits`]. The scheduler does not keep another
    /// copy.
    pub fn limits(&self) -> ScheduleLimits {
        self.core.store.limits()
    }

    /// Sets the missed-tick policy for workers spawned after this call.
    #[must_use]
    pub fn with_missed_tick_policy(mut self, policy: MissedTickPolicy) -> Self {
        self.policy = policy;
        self
    }

    /// Sets the longest a worker spawned after this call goes between
    /// reloads of the active schedules (REQ-CRON-0014).
    ///
    /// A schedule started, restarted, enabled, disabled or stopped by another
    /// process or scheduler sends this scheduler's worker no signal, so the
    /// worker reloads at least once per `interval` on the scheduler's clock,
    /// whatever the rows are. Such a change is therefore noticed at most
    /// `interval` after it is stored (a reload that fails is retried with a
    /// backoff, so the bound holds while the store can be read). A disable or
    /// stop is also noticed earlier, at the schedule's next tick. Each reload
    /// is one `list_active` query, so the poll costs one query per interval.
    /// The default is [`DEFAULT_RELOAD_POLL`] (30 s); an interval under one
    /// second is raised to one second.
    #[must_use]
    pub fn with_reload_poll(mut self, interval: Duration) -> Self {
        self.reload_poll = interval.max(MIN_RELOAD_POLL);
        self
    }

    /// Installs one immutable registry for subsequent Monty feeds.
    ///
    /// The default registry is empty; CLI adapters and application handlers
    /// are registered explicitly by the embedding application.
    #[cfg(feature = "monty")]
    #[must_use]
    pub fn with_monty_hosts(mut self, registry: crate::MontyHostRegistry) -> Self {
        self.hosts = Arc::new(registry);
        self
    }

    /// Returns the store, for reading schedules and their run state.
    #[must_use]
    pub fn store(&self) -> &Arc<S> {
        &self.store
    }

    /// Stores a new schedule, checking it before any write.
    ///
    /// Restarting an ended name keeps its id and raises its generation, so
    /// any run still in flight from the old generation is fenced. This
    /// calls the store asynchronously.
    ///
    /// # Errors
    ///
    /// [`CronError::InvalidSpec`] for a payload over
    /// [`MAX_PAYLOAD_BYTES`](crate::MAX_PAYLOAD_BYTES), or when a new name
    /// would pass the embedder's schedule row limit, and
    /// [`CronError::BadExpression`] for an expression with no future
    /// occurrence, both before anything is stored; then the store's errors,
    /// including [`CronError::AlreadyActive`]. The row-limit refusal names
    /// the limit and the current count.
    pub async fn start_async(&self, spec: ScheduleSpec) -> Result<Schedule, CronError> {
        self.core.start(spec).await
    }

    /// Ends schedule `(id, generation)` with `reason`; its ticks stop.
    ///
    /// A run already in flight is cancelled and records nothing. This calls
    /// the store asynchronously.
    ///
    /// # Errors
    ///
    /// [`CronError::Fenced`] if `(id, generation)` is not the active
    /// schedule, or the store's errors.
    pub async fn stop_async(
        &self,
        id: ScheduleId,
        generation: Generation,
        reason: &str,
    ) -> Result<(), CronError> {
        self.core.stop(id, generation, reason).await.map(|_| ())
    }

    /// Enables or disables the active schedule `name`; only its `enabled`
    /// flag changes (REQ-CRON-0014).
    ///
    /// A disabled schedule never fires. It keeps its id, generation,
    /// expression, payload and stored next run, so enabling it again resumes
    /// it: a run that came due while it was disabled counts as missed and is
    /// handled per the [`MissedTickPolicy`]. A run in flight when it is
    /// disabled is cancelled and records nothing, as with
    /// [`Scheduler::stop`]. This scheduler's worker is told at once. A worker
    /// in another process or on another scheduler is not told: it notices the
    /// change at its next reload, at most [`Scheduler::with_reload_poll`]
    /// (default 30 s) after the write, or for a disable when its next tick
    /// finds the schedule disabled, if that is sooner. This calls the store asynchronously.
    ///
    /// # Errors
    ///
    /// [`CronError::NotFound`] if no active schedule has this name, or the
    /// store's errors.
    pub async fn set_enabled_async(
        &self,
        name: &ScheduleName,
        enabled: bool,
    ) -> Result<(), CronError> {
        self.core.set_enabled(name, enabled).await
    }

    /// Sets the `enabled` flag of every named active schedule in one store
    /// transaction (REQ-CRON-0017), and tells this scheduler's worker as
    /// [`Scheduler::set_enabled`] does (REQ-CRON-0014).
    ///
    /// Another connection sees every flag of the list change at once, or
    /// none. A worker in another process notices at its next reload. This
    /// calls the store synchronously; from async code use
    /// [`Scheduler::set_enabled_many_async`].
    ///
    /// # Errors
    ///
    /// [`CronError::NotFound`] naming a listed schedule that is not active,
    /// with nothing changed, or the store's errors.
    pub async fn set_enabled_many_async(
        &self,
        flags: Vec<(ScheduleName, bool)>,
    ) -> Result<(), CronError> {
        self.core.set_enabled_many(&flags).await
    }

    /// Writes the schedule `spec` with its `enabled` flag and sets each
    /// listed other schedule's flag, in one store transaction (REQ-CRON-0017).
    ///
    /// The jitter, the next run and the creation time come from the injected
    /// sources, as [`Scheduler::start`] does, and the same checks run before
    /// anything is written. A new name is created; an ended name is restarted
    /// in place; an active name is replaced in place with its generation
    /// raised, so a run of the old generation is fenced. The worker is told as
    /// [`Scheduler::set_enabled`] does. This lets a caller keep "at most one
    /// of these schedules enabled" across a create or an update, which
    /// [`Scheduler::start`] (always enabled, `AlreadyActive` for an active
    /// name) cannot. This calls the store asynchronously.
    ///
    /// # Errors
    ///
    /// As [`Scheduler::start`] for the spec; [`CronError::InvalidSpec`] if
    /// `flags` names `spec`'s schedule; [`CronError::NotFound`] naming a
    /// listed schedule that is not active, with nothing written; or the
    /// store's errors.
    pub async fn replace_and_set_enabled_async(
        &self,
        spec: ScheduleSpec,
        enabled: bool,
        flags: Vec<(ScheduleName, bool)>,
    ) -> Result<Schedule, CronError> {
        self.core
            .replace_and_set_enabled(spec, enabled, &flags)
            .await
    }

    /// Spawns the worker that runs each active schedule's stored hook.
    ///
    /// A [`HookTarget::Rust`](crate::HookTarget::Rust) row calls `job`. A
    /// [`HookTarget::Python`](crate::HookTarget::Python) row runs
    /// `python3 <module> cron.stop` and, when that continues,
    /// `python3 <module> cron.tick`, with one JSON object on stdin. The
    /// worker loads the active schedules from the store, then sleeps on the
    /// clock until the next run, run deadline or reload signal. A failed
    /// load is retried with a backoff of 1 s doubling to 60 s. It also
    /// reloads at least once per [`Scheduler::with_reload_poll`] (default
    /// 30 s), so a schedule started, restarted, enabled or stopped by another
    /// process is noticed within that interval.
    ///
    /// Stop the worker with [`WorkerHandle::shutdown`] and await it: that is
    /// the only way to know in-flight outcomes were recorded before the
    /// process exits. Dropping the handle only signals the worker, which
    /// then drains detached.
    ///
    /// Run timeouts cancel a run at its next `.await`. A job that blocks a
    /// runtime thread without awaiting cannot be cancelled, and on a
    /// current-thread runtime it would also stall the worker; use a
    /// multi-thread runtime and `spawn_blocking` for blocking work (see
    /// [`Job`]).
    ///
    /// # Panics
    ///
    /// Panics outside a tokio runtime, or if a worker from this scheduler is
    /// still running: two workers would run every schedule twice.
    #[must_use]
    pub fn spawn_worker(&self, job: Arc<dyn Job>) -> WorkerHandle {
        let runtime = tokio::runtime::Handle::current();
        assert!(
            self.claim_worker().is_ok(),
            "sc-cron: a worker for this scheduler is already running"
        );
        self.spawn_claimed_worker(job, false, runtime)
    }

    fn claim_worker(&self) -> Result<(), CronError> {
        self.worker_live
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| {
                crate::consumer_contract::unavailable(
                    crate::error::StoreErrorReason::WorkerAlreadyRunning,
                )
            })?;
        self.core.controller.mark_started();
        Ok(())
    }

    fn spawn_claimed_worker(
        &self,
        job: Arc<dyn Job>,
        cooperative: bool,
        runtime: tokio::runtime::Handle,
    ) -> WorkerHandle {
        self.core.controller.bind_runtime(runtime.clone());
        let live = LiveGuard(Arc::clone(&self.worker_live));
        let reload = self.core.reload.subscribe();
        let (shutdown, shutdown_rx) = oneshot::channel();
        let worker = Worker::new(WorkerParts {
            store: Arc::clone(&self.core.store),
            clock: Arc::clone(&self.core.clock),
            job,
            policy: self.policy,
            coord: Arc::clone(&self.coord),
            reload_poll: self.reload_poll,
            shutdown: shutdown_rx,
            environment: Arc::clone(&self.environment),
            controller: Arc::clone(&self.core.controller),
            cooperative,
            #[cfg(feature = "monty")]
            hosts: Arc::clone(&self.hosts),
        });
        let controller = Arc::clone(&self.core.controller);
        let task = runtime.spawn(async move {
            let _live = live;
            worker.run(reload).await;
            controller.worker_finished();
        });
        WorkerHandle {
            shutdown: Some(shutdown),
            controller: Arc::clone(&self.core.controller),
            cooperative,
            task: Some(task),
            feeds: Arc::clone(&self.coord.feeds),
            logger: Arc::clone(&self.coord.logger),
        }
    }
}

#[cfg(feature = "blocking")]
impl<S, C, J> Scheduler<S, C, J>
where
    S: crate::ScheduleStore,
    C: Clock + 'static,
    J: JitterSource + 'static,
{
    /// Stores a new schedule synchronously, preserving the legacy store API.
    pub fn start(&self, spec: ScheduleSpec) -> Result<Schedule, CronError> {
        let (schedule, now) = self.core.new_schedule(spec)?;
        let created = self
            .store
            .create(&schedule, Timestamp::from_datetime(now))?;
        self.core.signal_reload();
        Ok(created)
    }

    /// Ends a schedule synchronously, preserving the legacy store API.
    pub fn stop(
        &self,
        id: ScheduleId,
        generation: Generation,
        reason: &str,
    ) -> Result<(), CronError> {
        self.core.controller.mark_started();
        let at = Timestamp::from_datetime(self.core.clock.now());
        if !self.store.stop(id, generation, at, reason)? {
            return Err(CronError::Fenced { id, generation });
        }
        self.core.signal_reload();
        Ok(())
    }

    /// Enables or disables one active schedule synchronously.
    pub fn set_enabled(&self, name: &ScheduleName, enabled: bool) -> Result<(), CronError> {
        self.core.controller.mark_started();
        if !self.store.set_enabled(name, enabled)? {
            return Err(CronError::NotFound(name.clone()));
        }
        self.core.signal_reload();
        Ok(())
    }

    /// Changes several active schedule flags atomically.
    pub fn set_enabled_many(&self, flags: &[(ScheduleName, bool)]) -> Result<(), CronError> {
        self.core.controller.mark_started();
        if !self.store.set_enabled_many(flags)? {
            return Err(first_missing_sync(
                self.store.as_ref(),
                flags.iter().map(|(name, _)| name),
            )?);
        }
        self.core.signal_reload();
        Ok(())
    }

    /// Replaces one schedule and updates the listed flags atomically.
    pub fn replace_and_set_enabled(
        &self,
        spec: ScheduleSpec,
        enabled: bool,
        flags: &[(ScheduleName, bool)],
    ) -> Result<Schedule, CronError> {
        let (schedule, now) = self.core.new_schedule(spec)?;
        let Some(written) = self.store.replace_and_set_enabled(
            &schedule,
            enabled,
            Timestamp::from_datetime(now),
            flags,
        )?
        else {
            return Err(first_missing_sync(
                self.store.as_ref(),
                flags.iter().map(|(name, _)| name),
            )?);
        };
        self.core.signal_reload();
        Ok(written)
    }
}

#[cfg(feature = "blocking")]
fn first_missing_sync<'a>(
    store: &dyn crate::ScheduleStore,
    mut names: impl Iterator<Item = &'a ScheduleName> + Clone,
) -> Result<CronError, CronError> {
    let active = store.list_active()?;
    let first = names.clone().next().cloned();
    let missing = names
        .find(|name| !active.iter().any(|schedule| schedule.spec.name == **name))
        .cloned()
        .or(first);
    Ok(match missing {
        Some(name) => CronError::NotFound(name),
        None => CronError::InvalidSpec("an empty list of schedules changed nothing".into()),
    })
}

/// One run started by [`Scheduler::run_due`] and how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueRun {
    /// The schedule that ran.
    pub name: ScheduleName,
    /// Its outcome; a stop check that disabled or ended the schedule is
    /// [`RunOutcome::Refused`] with its reason.
    pub outcome: RunOutcome,
}

impl<S, C, J> Scheduler<S, C, J>
where
    C: Clock + 'static,
    J: JitterSource + 'static,
{
    /// Runs every enabled schedule that is due now, once, and waits for them.
    ///
    /// A schedule is due when its stored next run is at or before the
    /// clock's now and that occurrence was not already recorded. Each due
    /// run uses the row's stored hook and `job` for a Rust row, stop-checked
    /// and run exactly as the worker does, under its own deadline (the
    /// timeout from its start, on the clock's monotonic timeline; a run past
    /// it is [`RunOutcome::TimedOut`]). The following occurrence is stored
    /// before the hook runs. A finished run is recorded with its generation,
    /// and a schedule with no further occurrence is ended after a run that
    /// was not a stop-check disable, as the worker does. A stop check that
    /// disables the row leaves it active and disabled and does not end it.
    /// A final run whose ending write did not commit is ended on a later
    /// call, without running the hook again; a re-enabled stop-check disable
    /// is left as it is. A schedule that is not due is left untouched. This
    /// is for a caller
    /// that drives the table from an outside scheduler instead of a worker:
    /// never run it beside a worker on the same rows. Dropping the returned
    /// future aborts Rust and Python runs it started; a Monty feed keeps
    /// running on the blocking pool until it returns and the spawned task
    /// records the outcome.
    ///
    /// # Errors
    ///
    /// Returns the initial read failure, or an indeterminate error if a
    /// refused launch's persisted cursor cannot be safely restored. Other
    /// store failures are logged and do not stop the other runs.
    pub async fn run_due(&self, job: Arc<dyn Job>) -> Result<Vec<DueRun>, CronError> {
        self.core.controller.mark_started();
        run_due::drive(self, job).await
    }
}

impl<S: crate::async_store::AsyncStore + 'static, C: Clock + 'static, J: JitterSource + 'static>
    Scheduler<S, C, J>
{
    /// Constructs a scheduler from an application-supplied store.
    #[must_use]
    pub fn new(store: Arc<S>, clock: Arc<C>, jitter: Arc<J>) -> Self {
        Self::new_with_logger(store, clock, jitter, crate::noop_logger())
    }
    /// Constructs a scheduler sharing a canonical logger.
    #[must_use]
    pub fn new_with_logger(
        store: Arc<S>,
        clock: Arc<C>,
        jitter: Arc<J>,
        logger: SharedCanonicalLog,
    ) -> Self {
        let erased: Arc<dyn crate::async_store::AsyncStore> = store.clone();
        let concrete: Arc<dyn std::any::Any + Send + Sync> = store.clone();
        let restore_store = concrete.downcast::<crate::CronStorage>().ok();
        Self::build(store, erased, restore_store, clock, jitter, logger)
    }
}
#[cfg(feature = "blocking")]
impl<C: Clock + 'static, J: JitterSource + 'static> Scheduler<SqliteScheduleStore, C, J> {
    /// Opens the legacy schedule database at `path` and builds a scheduler.
    pub fn open(
        path: impl AsRef<std::path::Path>,
        limits: ScheduleLimits,
        clock: Arc<C>,
        jitter: Arc<J>,
    ) -> Result<Self, CronError> {
        Ok(Self::new(
            Arc::new(SqliteScheduleStore::open(path, limits)?),
            clock,
            jitter,
        ))
    }
}

#[cfg(feature = "blocking")]
impl<C: Clock + 'static> Scheduler<SqliteScheduleStore, C, crate::SystemJitter> {
    /// Opens built-in SQLite components sharing one canonical logger.
    pub fn open_with_logger(
        path: impl AsRef<std::path::Path>,
        limits: ScheduleLimits,
        clock: Arc<C>,
        logger: SharedCanonicalLog,
    ) -> Result<Self, CronError> {
        let store = SqliteScheduleStore::open_with_logger(path, limits, Arc::clone(&logger))?;
        let jitter = crate::SystemJitter::with_logger(Arc::clone(&logger));
        Ok(Self::new_with_logger(
            Arc::new(store),
            clock,
            Arc::new(jitter),
            logger,
        ))
    }
}

impl<S, C: Clock, J: JitterSource> std::fmt::Debug for Scheduler<S, C, J> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut dbg = f.debug_struct("Scheduler");
        dbg.field("service", self.coord.logger.service_name())
            .field("policy", &self.policy)
            .field(
                "max_schedule_rows",
                &self.core.store.limits().max_schedule_rows,
            )
            .field("worker_live", &self.worker_live.load(Ordering::Acquire));
        #[cfg(feature = "monty")]
        dbg.field("monty_hosts", &*self.hosts);
        dbg.finish_non_exhaustive()
    }
}

/// Clears the scheduler's one-worker flag when the worker task ends or is dropped.
struct LiveGuard(Arc<AtomicBool>);

impl Drop for LiveGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Owner of a running worker; await [`WorkerHandle::shutdown`] to stop it.
///
/// Call [`WorkerHandle::shutdown`] before the handle is dropped. Dropping
/// the handle signals the worker to stop and does not wait. The worker then
/// drains its in-flight runs detached, and their outcomes are lost if the
/// process exits first.
pub struct WorkerHandle {
    shutdown: Option<oneshot::Sender<Option<tokio::time::Instant>>>,
    controller: Arc<crate::operation::Controller>,
    cooperative: bool,
    task: Option<JoinHandle<()>>,
    feeds: Arc<AtomicUsize>,
    logger: SharedCanonicalLog,
}

impl std::fmt::Debug for WorkerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkerHandle")
            .field("service", self.logger.service_name())
            .field("feeds", &self.feeds)
            .finish_non_exhaustive()
    }
}

impl WorkerHandle {
    /// Stops the worker, waiting for in-flight runs until `deadline`.
    ///
    /// The worker stops launching runs, then waits for each in-flight run
    /// until that run's own deadline, recording its outcome. If `deadline`
    /// passes while no Monty feed is outstanding, cooperative runs are aborted
    /// and joined without recording outcomes. While a Monty feed is outstanding,
    /// Rust and Python siblings are recorded `TimedOut`, and the Monty feed runs
    /// until it returns. The worker itself is never aborted: every running store
    /// operation and owned run must finish joining before this method returns.
    /// Returns whether the worker finished before `deadline`.
    ///
    /// The deadline bounds cooperative work, not arbitrary native code or a
    /// synchronous store operation. A started blocking store call cannot be
    /// preempted by Tokio; shutdown awaits its actual completion. SQLite lock
    /// waits use the configured busy timeout. Custom stores and native jobs must
    /// cooperate. Await shutdown to completion before consuming logger shutdown;
    /// dropping this future cannot finish an asynchronous join.
    pub async fn shutdown(mut self, deadline: tokio::time::Instant) -> bool {
        if self.cooperative {
            let cutoff = deadline.into_std();
            let _ = self.controller.stop(crate::ShutdownBudget {
                grace: cutoff,
                cleanup: cutoff,
            });
        }
        if let Some(shutdown) = self.shutdown.take() {
            // The worker may already have exited; nothing to signal then.
            let _ = shutdown.send(Some(deadline));
        }
        let Some(mut task) = self.task.take() else {
            return true;
        };
        if tokio::time::timeout_at(deadline, &mut task).await.is_ok() {
            self.controller.join().await;
            return true;
        }
        let feed_count = self.feeds.load(Ordering::Acquire);
        let no_feeds = feed_count == 0;
        let action = if no_feeds {
            "shutdown.worker_timeout"
        } else {
            "shutdown.deadline_exceeded"
        };
        let level = if no_feeds { Level::Error } else { Level::Warn };
        let code = if no_feeds {
            "WORKER_SHUTDOWN_TIMEOUT"
        } else {
            "SHUTDOWN_DEADLINE_EXCEEDED"
        };
        let mut fields = serde_json::json!({"deadline_remaining_ms": 0, "worker_count": 1});
        if feed_count != 0 {
            fields["feed_count"] = serde_json::json!(feed_count);
        }
        let event = crate::component_event(
            self.logger.service_name().clone(),
            "cron.scheduler",
            action,
            level,
            "timeout",
            Some(code),
            fields,
        );
        crate::events::emit(&self.logger, event, None);
        let _ = task.await;
        self.controller.join().await;
        false
    }

    /// Returns whether the worker task has ended.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.task.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

/// Cloneable lifecycle control without physical join ownership.
#[derive(Clone, Debug)]
pub struct WorkerStopControl {
    application_owned: bool,
    controller: Arc<crate::operation::Controller>,
}
impl Drop for WorkerHandle {
    fn drop(&mut self) {
        if self.cooperative && self.task.is_some() && !self.controller.stopping() {
            self.controller.cancel();
        }
        if let Some(shutdown) = self.shutdown.take() {
            // The worker may already have exited; nothing to signal then.
            let _ = shutdown.send(None);
        }
    }
}

#[cfg(test)]
mod shutdown_observability_tests {
    use super::*;
    use crate::test_observability::{recorder, row};
    use sc_command::observability::{CanonicalLog, RejectingCanonicalLog};
    use sc_observability_types::{Level, LogEvent, ServiceName};

    #[tokio::test(start_paused = true)]
    async fn completed_worker_shutdown_stays_successful_when_first_polled_after_deadline() {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(1);
        let local = tokio::task::LocalSet::new();
        let task = local.spawn_local(async {});
        // Draining the LocalSet proves physical completion without consuming
        // the JoinHandle that shutdown must observe later.
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, local)
            .await
            .unwrap();
        assert!(task.is_finished());
        assert!(tokio::time::Instant::now() < deadline);
        let worker = WorkerHandle {
            shutdown: None,
            controller: Arc::new(crate::operation::Controller::new()),
            cooperative: false,
            task: Some(task),
            feeds: Arc::new(AtomicUsize::new(0)),
            logger: recorder(),
        };
        tokio::time::advance(Duration::from_secs(2)).await;
        assert!(tokio::time::Instant::now() > deadline);
        assert!(
            tokio::time::timeout(crate::ManualClock::HANG_GUARD, worker.shutdown(deadline))
                .await
                .unwrap()
        );
    }
    struct ObservedLog {
        inner: SharedCanonicalLog,
        emitted: tokio::sync::Notify,
    }
    impl CanonicalLog for ObservedLog {
        fn service_name(&self) -> &ServiceName {
            self.inner.service_name()
        }
        fn emit(&self, event: LogEvent) -> Result<(), sc_observability_types::v2::EventError> {
            let result = self.inner.emit(event);
            self.emitted.notify_one();
            result
        }
    }

    async fn shutdown_branch(
        log: SharedCanonicalLog,
        feeds: usize,
        observed: &tokio::sync::Notify,
    ) -> bool {
        let (release, wait) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            let _ = wait.await;
        });
        let worker = WorkerHandle {
            shutdown: None,
            controller: Arc::new(crate::operation::Controller::new()),
            cooperative: false,
            task: Some(task),
            feeds: Arc::new(AtomicUsize::new(feeds)),
            logger: log,
        };
        let span = Duration::from_secs(5);
        let mut shutdown = Box::pin(worker.shutdown(tokio::time::Instant::now() + span));
        std::future::poll_fn(|context| {
            assert!(std::future::Future::poll(shutdown.as_mut(), context).is_pending());
            std::task::Poll::Ready(())
        })
        .await;
        tokio::time::advance(span + Duration::from_secs(1)).await;
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, async {
            tokio::select! {
                () = observed.notified() => {}
                result = &mut shutdown => panic!("shutdown returned before release: {result}"),
            }
            release.send(()).unwrap();
            shutdown.await
        })
        .await
        .expect("controlled shutdown hung")
    }

    #[tokio::test(start_paused = true)]
    async fn each_shutdown_branch_emits_once_and_returns_false() {
        for (feeds, action, level, code) in [
            (
                0,
                "shutdown.worker_timeout",
                Level::Error,
                "WORKER_SHUTDOWN_TIMEOUT",
            ),
            (
                1,
                "shutdown.deadline_exceeded",
                Level::Warn,
                "SHUTDOWN_DEADLINE_EXCEEDED",
            ),
        ] {
            let log = recorder();
            let observed = Arc::new(ObservedLog {
                inner: log.clone(),
                emitted: tokio::sync::Notify::new(),
            });
            assert!(!shutdown_branch(observed.clone(), feeds, &observed.emitted).await);
            let events = log.events();
            assert_eq!(events.len(), 1);
            row(&events[0], "cron.scheduler", action, level, "timeout", code);
            assert_eq!(events[0].fields["deadline_remaining_ms"], 0);
            assert_eq!(events[0].fields["worker_count"], 1);
            if feeds == 0 {
                assert!(!events[0].fields.contains_key("feed_count"));
            } else {
                assert_eq!(events[0].fields["feed_count"], feeds);
            }
            let rejecting = Arc::new(RejectingCanonicalLog::new(
                ServiceName::new("reject").unwrap(),
            ));
            let observed = Arc::new(ObservedLog {
                inner: rejecting.clone(),
                emitted: tokio::sync::Notify::new(),
            });
            assert!(!shutdown_branch(observed.clone(), feeds, &observed.emitted).await);
            assert_eq!(rejecting.attempts(), 1);
        }
    }
}
