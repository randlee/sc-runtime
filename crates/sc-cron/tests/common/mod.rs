#![cfg(all(feature = "async", feature = "blocking"))]

//! Shared support for the enabled-flag, stop-hook and Python-hook tests.
//!
//! Time is a `ManualClock`, so a test moves time and never waits on it. A
//! test waits only on a signal: the manual clock's park, a write to the
//! recording store, a job's counters, or, for a Python hook, a named pipe the
//! stub interpreter writes to. The longest real wait, [`WAIT`], bounds only a
//! failing run; a passing run never reaches it.

#![allow(
    dead_code,
    unused_imports,
    reason = "each test crate uses a subset of these helpers"
)]
#![expect(
    clippy::clone_on_ref_ptr,
    clippy::unused_self,
    reason = "test code: a failed expectation is the test failure"
)]

pub(crate) mod child_env;
mod transaction_proxy;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sc_cron::{
    BlockingCronStorage, CronError, Generation, HookTarget, Job, ManualClock, NewSchedule,
    RunOutcome, Schedule, ScheduleId, ScheduleLimits, ScheduleName, ScheduleSpec, ScheduleStore,
    Scheduler, SeqJitter, StopDecision, Timestamp, WorkerHandle,
};
use serde_json::{Value, json};
use tokio::sync::watch;

/// Failure-only backstop for test-owned processes and causal handshakes.
pub(crate) const FAILURE_GUARD: Duration = sc_cron::ManualClock::HANG_GUARD;

/// Longest a failing test waits for a signal.
pub(crate) const WAIT: Duration = FAILURE_GUARD;

pub(crate) fn at(text: &str) -> DateTime<Utc> {
    text.parse().expect("timestamp")
}

pub(crate) fn ts(text: &str) -> Timestamp {
    text.parse().expect("timestamp")
}

pub(crate) fn name(text: &str) -> ScheduleName {
    ScheduleName::new(text).expect("name")
}

/// Waits until `condition` holds for the value in `sender`.
pub(crate) async fn wait_on<T>(
    sender: &watch::Sender<T>,
    what: &str,
    condition: impl FnMut(&T) -> bool,
) {
    let mut receiver = sender.subscribe();
    let reached = tokio::time::timeout(WAIT, receiver.wait_for(condition)).await;
    assert!(matches!(reached, Ok(Ok(_))), "timed out waiting for {what}");
}

/// One store write, and whether the store applied it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Write {
    Run {
        id: ScheduleId,
        outcome: RunOutcome,
        changed: bool,
    },
    Next {
        id: ScheduleId,
        changed: bool,
    },
    Stop {
        id: ScheduleId,
        reason: String,
        changed: bool,
    },
    Disable {
        id: ScheduleId,
        reason: String,
        changed: bool,
    },
}

/// A store that logs every run-state write after it completes, counts its
/// `list_active` calls, and can fail one `stop` or `disable` call on demand.
pub(crate) struct RecordingStore {
    inner: Arc<BlockingCronStorage>,
    _reader: Arc<BlockingCronStorage>,
    memory: sc_storage::blocking::conformance::BlockingMemoryStorage,
    controls: Arc<RecordingControls>,
}

type WriteHook = dyn Fn(&sc_cron::CronRow, Option<&sc_cron::CronRow>) -> Result<(), sc_storage::StorageError>
    + Send
    + Sync;
type TransactionHook = dyn Fn(&str) -> Result<(), sc_storage::StorageError> + Send + Sync;

struct RecordingControls {
    store: Mutex<std::sync::Weak<BlockingCronStorage>>,
    write_hook: Mutex<Option<Arc<WriteHook>>>,
    transaction_hook: Mutex<Option<Arc<TransactionHook>>>,
    writes: watch::Sender<Vec<Write>>,
    unchanged: watch::Sender<Vec<i64>>,
    lists: watch::Sender<usize>,
    list_gate: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    failures: watch::Sender<usize>,
    fail_stop: AtomicBool,
    fail_disable: AtomicBool,
    fail_every_stop: AtomicBool,
}

impl RecordingControls {
    fn before_write(
        &self,
        row: &sc_cron::CronRow,
        previous: Option<&sc_cron::CronRow>,
    ) -> Result<(), sc_storage::StorageError> {
        if let Some(hook) = self.write_hook.lock().expect("write hook").clone() {
            hook(row, previous)?;
        }
        let Some(old) = previous else {
            return Ok(());
        };
        if old.generation != row.generation {
            return Ok(());
        }
        let stop = old.ended_at != row.ended_at;
        let disable = old.enabled != row.enabled
            && row.enabled == 0
            && (old.last_outcome != row.last_outcome || old.last_run_at != row.last_run_at);
        let fail = (stop
            && (self.fail_stop.swap(false, Ordering::SeqCst)
                || self.fail_every_stop.load(Ordering::SeqCst)))
            || (disable && self.fail_disable.swap(false, Ordering::SeqCst));
        if fail {
            self.failures.send_modify(|count| *count += 1);
            return Err(sc_storage::StorageError::new(
                sc_storage::StorageErrorKind::Other,
                "TEST.PLANTED",
                "planted store failure",
                false,
                "Retry after the controlled failure.",
            ));
        }
        Ok(())
    }

    fn committed(
        &self,
        name: &str,
        writes: &[(sc_cron::CronRow, Option<sc_cron::CronRow>)],
        reads: &[i64],
    ) {
        if name == "cron fenced update" && writes.is_empty() {
            self.unchanged
                .send_modify(|seen| seen.extend_from_slice(reads));
        }
        for (row, previous) in writes {
            let Some(old) = previous else {
                continue;
            };
            if old.generation != row.generation {
                continue;
            }
            let id = ScheduleId::new(u64::try_from(row.id).expect("positive id"));
            let write = if old.ended_at != row.ended_at {
                Some(Write::Stop {
                    id,
                    reason: row.stop_reason.clone().expect("stopped row reason"),
                    changed: true,
                })
            } else if old.enabled != row.enabled
                && row.enabled == 0
                && (old.last_outcome != row.last_outcome || old.last_run_at != row.last_run_at)
            {
                Some(Write::Disable {
                    id,
                    reason: row
                        .last_outcome
                        .as_deref()
                        .and_then(|value| value.strip_prefix("refused: "))
                        .expect("disabled row refusal")
                        .to_owned(),
                    changed: true,
                })
            } else if old.last_run_at != row.last_run_at || old.last_outcome != row.last_outcome {
                Some(Write::Run {
                    id,
                    outcome: self
                        .store
                        .lock()
                        .expect("store")
                        .upgrade()
                        .expect("live store")
                        .get(id)
                        .expect("read recorded row")
                        .expect("recorded row")
                        .last_outcome
                        .expect("recorded outcome"),
                    changed: true,
                })
            } else if old.next_run_at != row.next_run_at {
                Some(Write::Next { id, changed: true })
            } else {
                None
            };
            if let Some(write) = write {
                self.writes.send_modify(|events| events.push(write));
            }
        }
    }
    fn after_transaction(&self, name: &str) {
        if name == "cron list active" {
            let gate = self.list_gate.lock().expect("gate").take();
            self.lists.send_modify(|count| *count += 1);
            if let Some(gate) = gate {
                gate.recv_timeout(FAILURE_GUARD).expect("list gate");
            }
        }
    }
}

impl RecordingStore {
    pub(crate) fn new() -> Self {
        let controls = Arc::new(RecordingControls {
            store: Mutex::new(std::sync::Weak::new()),
            write_hook: Mutex::new(None),
            transaction_hook: Mutex::new(None),
            writes: watch::Sender::new(Vec::new()),
            unchanged: watch::Sender::new(Vec::new()),
            lists: watch::Sender::new(0),
            list_gate: Mutex::new(None),
            failures: watch::Sender::new(0),
            fail_stop: AtomicBool::new(false),
            fail_disable: AtomicBool::new(false),
            fail_every_stop: AtomicBool::new(false),
        });
        let before = Arc::clone(&controls);
        let before_transaction = Arc::clone(&controls);
        let committed = Arc::clone(&controls);
        let after = Arc::clone(&controls);
        let memory = sc_storage::blocking::conformance::BlockingMemoryStorage::new();
        let reader = Arc::new(BlockingCronStorage::new(
            memory.clone(),
            ScheduleLimits::default(),
        ));
        *controls.store.lock().expect("store") = Arc::downgrade(&reader);
        let storage = transaction_proxy::ControlledStorage {
            inner: memory.clone(),
            serial: Arc::new(Mutex::new(())),
            before_write: Arc::new(move |row, previous| before.before_write(row, previous)),
            before_transaction: Arc::new(move |name| {
                if let Some(hook) = before_transaction
                    .transaction_hook
                    .lock()
                    .expect("transaction hook")
                    .clone()
                {
                    hook(name)?;
                }
                Ok(())
            }),
            committed: Arc::new(move |name, writes, reads| {
                committed.committed(name, writes, reads)
            }),
            after_transaction: Arc::new(move |name| after.after_transaction(name)),
        };
        let inner = Arc::new(BlockingCronStorage::new(storage, ScheduleLimits::default()));
        Self {
            inner,
            _reader: reader,
            memory,
            controls,
        }
    }

    pub(crate) fn install_hooks(&self, transaction: Arc<TransactionHook>, write: Arc<WriteHook>) {
        *self
            .controls
            .transaction_hook
            .lock()
            .expect("transaction hook") = Some(transaction);
        *self.controls.write_hook.lock().expect("write hook") = Some(write);
    }

    pub(crate) fn memory(&self) -> sc_storage::blocking::conformance::BlockingMemoryStorage {
        self.memory.clone()
    }

    pub(crate) fn scheduler_store(&self) -> Arc<BlockingCronStorage> {
        Arc::clone(&self.inner)
    }

    /// Makes the next `stop` call fail with a store error, once.
    pub(crate) fn fail_next_stop(&self) {
        self.controls.fail_stop.store(true, Ordering::SeqCst);
    }

    /// Makes every `stop` call fail with a store error until turned off.
    pub(crate) fn fail_every_stop(&self, on: bool) {
        self.controls.fail_every_stop.store(on, Ordering::SeqCst);
    }

    /// How many planted failures the store has returned.
    pub(crate) fn failure_count(&self) -> usize {
        *self.controls.failures.borrow()
    }

    /// Makes the next `disable` call fail with a store error, once.
    pub(crate) fn fail_next_disable(&self) {
        self.controls.fail_disable.store(true, Ordering::SeqCst);
    }

    /// How many `list_active` calls the store has answered.
    pub(crate) fn lists(&self) -> usize {
        *self.controls.lists.borrow()
    }

    pub(crate) fn gate_next_list(&self) -> std::sync::mpsc::Sender<()> {
        let (open, gate) = std::sync::mpsc::channel();
        *self.controls.list_gate.lock().expect("gate") = Some(gate);
        open
    }

    pub(crate) async fn wait_listing(&self, count: usize) {
        wait_on(&self.controls.lists, "list_active entered", |value| {
            *value >= count
        })
        .await;
    }

    pub(crate) async fn wait_failures(&self, count: usize) {
        wait_on(
            &self.controls.failures,
            &format!("{count} planted failures"),
            |seen| *seen >= count,
        )
        .await;
    }

    pub(crate) fn writes(&self) -> Vec<Write> {
        self.controls.writes.borrow().clone()
    }

    /// Subscribe to completed writes; the caller owns its wait and failure guard.
    pub(crate) fn subscribe_writes(&self) -> watch::Receiver<Vec<Write>> {
        self.controls.writes.subscribe()
    }

    pub(crate) async fn wait_write(&self, what: &str, condition: impl Fn(&Write) -> bool) {
        wait_on(&self.controls.writes, what, |writes| {
            writes.iter().any(&condition)
        })
        .await;
    }

    /// Waits until `condition` holds for the whole write log.
    pub(crate) async fn wait_writes(&self, what: &str, condition: impl FnMut(&Vec<Write>) -> bool) {
        wait_on(&self.controls.writes, what, condition).await;
    }

    pub(crate) async fn wait_recorded(&self, schedule: &Schedule, outcome: RunOutcome) {
        let id = schedule.id;
        self.wait_write(&format!("{outcome} recorded"), |write| {
            *write
                == Write::Run {
                    id,
                    outcome: outcome.clone(),
                    changed: true,
                }
        })
        .await;
    }

    pub(crate) async fn wait_stopped(&self, schedule: &Schedule, reason: &str) {
        let id = schedule.id;
        self.wait_write("schedule stopped", |write| {
            matches!(write, Write::Stop { id: stopped, reason: why, changed: true }
                if *stopped == id && why == reason)
        })
        .await;
    }

    pub(crate) async fn wait_any_stop(&self, schedule: &Schedule) {
        let id = schedule.id;
        self.wait_write("schedule stopped", |write| {
            matches!(write, Write::Stop { id: stopped, changed: true, .. } if *stopped == id)
        })
        .await;
    }

    pub(crate) async fn wait_disabled(&self, schedule: &Schedule, reason: &str) {
        let id = schedule.id;
        self.wait_write("schedule disabled", |write| {
            matches!(write, Write::Disable { id: disabled, reason: why, changed: true }
                if *disabled == id && why == reason)
        })
        .await;
    }

    pub(crate) async fn wait_unchanged_after(&self, id: ScheduleId, after: usize) {
        let id = i64::try_from(id.get()).expect("schedule id");
        wait_on(&self.controls.unchanged, "fenced transaction", |seen| {
            seen[after..].contains(&id)
        })
        .await;
    }

    pub(crate) fn unchanged_transactions(&self) -> Vec<i64> {
        self.controls.unchanged.borrow().clone()
    }
}

impl RecordingStore {
    pub(crate) fn limits(&self) -> ScheduleLimits {
        self.inner.limits()
    }

    pub(crate) fn create(
        &self,
        schedule: &NewSchedule,
        created_at: Timestamp,
    ) -> Result<Schedule, CronError> {
        self.inner.create(schedule, created_at)
    }

    pub(crate) fn get(&self, id: ScheduleId) -> Result<Option<Schedule>, CronError> {
        self.inner.get(id)
    }

    pub(crate) fn list_active(&self) -> Result<Vec<Schedule>, CronError> {
        self.inner.list_active()
    }

    pub(crate) fn record_run(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        outcome: &RunOutcome,
    ) -> Result<bool, CronError> {
        self.inner.record_run(id, generation, at, at, outcome)
    }

    pub(crate) fn set_next(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
    ) -> Result<bool, CronError> {
        self.inner.set_next(id, generation, at)
    }

    pub(crate) fn stop(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        self.inner.stop(id, generation, at, reason)
    }

    pub(crate) fn set_enabled(
        &self,
        name: &ScheduleName,
        enabled: bool,
    ) -> Result<bool, CronError> {
        self.inner.set_enabled(name, enabled)
    }

    pub(crate) fn set_enabled_many(
        &self,
        flags: &[(ScheduleName, bool)],
    ) -> Result<bool, CronError> {
        self.inner.set_enabled_many(flags)
    }

    pub(crate) fn replace_and_set_enabled(
        &self,
        schedule: &NewSchedule,
        enabled: bool,
        created_at: Timestamp,
        flags: &[(ScheduleName, bool)],
    ) -> Result<Option<Schedule>, CronError> {
        self.inner
            .replace_and_set_enabled(schedule, enabled, created_at, flags)
    }

    pub(crate) fn disable(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        self.inner.disable(id, generation, at, reason)
    }
}

/// What the stop check of a [`ScriptedJob`] does on one call.
pub(crate) enum StopScript {
    Decide(StopDecision),
    /// Never answer.
    Hang,
}

/// A Rust job with a scripted stop check, that counts its calls.
pub(crate) struct ScriptedJob {
    stops: Mutex<VecDeque<StopScript>>,
    stop_checks: watch::Sender<usize>,
    runs: watch::Sender<usize>,
    run_deadlines: Mutex<Vec<Instant>>,
}

impl ScriptedJob {
    pub(crate) fn new() -> Self {
        Self {
            stops: Mutex::new(VecDeque::new()),
            stop_checks: watch::Sender::new(0),
            runs: watch::Sender::new(0),
            run_deadlines: Mutex::new(Vec::new()),
        }
    }

    /// Queues the answer of the next stop check; later checks continue.
    pub(crate) fn then_stop(&self, script: StopScript) {
        self.stops.lock().expect("stops").push_back(script);
    }

    pub(crate) fn stop_checks(&self) -> usize {
        *self.stop_checks.borrow()
    }

    pub(crate) async fn wait_stop_checks(&self, count: usize) {
        wait_on(
            &self.stop_checks,
            &format!("{count} stop checks"),
            |checks| *checks >= count,
        )
        .await;
    }

    pub(crate) fn runs(&self) -> usize {
        *self.runs.borrow()
    }

    pub(crate) fn deadlines(&self) -> Vec<Instant> {
        self.run_deadlines.lock().expect("deadlines").clone()
    }

    pub(crate) async fn wait_runs(&self, count: usize) {
        wait_on(&self.runs, &format!("{count} runs"), |runs| *runs >= count).await;
    }
}

#[async_trait]
impl Job for ScriptedJob {
    async fn run(&self, _payload: &Value, deadline: Instant) -> RunOutcome {
        self.run_deadlines.lock().expect("deadlines").push(deadline);
        self.runs.send_modify(|runs| *runs += 1);
        RunOutcome::Ok
    }

    async fn should_stop(&self, _payload: &Value) -> StopDecision {
        self.stop_checks.send_modify(|checks| *checks += 1);
        let script = self.stops.lock().expect("stops").pop_front();
        match script {
            None => StopDecision::Continue,
            Some(StopScript::Decide(decision)) => decision,
            Some(StopScript::Hang) => std::future::pending().await,
        }
    }
}

pub(crate) type TestScheduler = Scheduler<BlockingCronStorage, ManualClock, SeqJitter>;

/// A scheduler on a manual clock over a recording in-memory store.
pub(crate) struct Fixture {
    pub(crate) store: Arc<RecordingStore>,
    pub(crate) clock: Arc<ManualClock>,
    pub(crate) scheduler: TestScheduler,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        Self::build(|scheduler| scheduler)
    }

    /// A fixture whose worker reloads every `interval` while a disabled
    /// schedule exists.
    pub(crate) fn with_reload_poll(interval: Duration) -> Self {
        Self::build(|scheduler| scheduler.with_reload_poll(interval))
    }

    fn build(configure: impl FnOnce(TestScheduler) -> TestScheduler) -> Self {
        let store = Arc::new(RecordingStore::new());
        let clock = Arc::new(ManualClock::new(at("2026-10-19T00:00:00Z")));
        let scheduler = configure(Scheduler::new(
            store.scheduler_store(),
            clock.clone(),
            Arc::new(SeqJitter::default()),
        ));
        Self {
            store,
            clock,
            scheduler,
        }
    }

    /// A spec that runs every minute at :00 with a 20 s timeout and a Rust hook.
    pub(crate) fn spec(&self, name: &str) -> ScheduleSpec {
        ScheduleSpec::new(
            name,
            "0 * * * * *",
            Duration::from_secs(20),
            json!({"name": name, "n": 1}),
        )
        .expect("spec")
    }

    /// As [`Fixture::spec`], running `python3 <module>`.
    pub(crate) fn python_spec(&self, name: &str, module: &std::path::Path) -> ScheduleSpec {
        ScheduleSpec::with_hook(
            name,
            "0 * * * * *",
            Duration::from_secs(20),
            json!({"name": name, "n": 1}),
            HookTarget::python(module).expect("module"),
        )
        .expect("spec")
    }

    pub(crate) fn start(&self, spec: ScheduleSpec) -> Schedule {
        self.scheduler.start(spec).expect("start")
    }

    /// Spawns the worker for `job` and waits until it has settled.
    ///
    /// Rust rows call `job`. Python rows run the module stored on the row.
    pub(crate) async fn worker(&self, job: Arc<dyn Job>) -> WorkerHandle {
        let parks = self.clock.parks();
        let handle = self.scheduler.spawn_worker(job);
        self.clock.wait_parks_above(parks).await;
        handle
    }

    /// Moves the clock `seconds` and waits until the worker has seen it.
    pub(crate) async fn step(&self, seconds: i64) {
        self.clock
            .advance_settled(chrono::Duration::seconds(seconds))
            .await;
    }

    pub(crate) fn row(&self, schedule: &Schedule) -> Schedule {
        self.store
            .get(schedule.id)
            .expect("get")
            .expect("row exists")
    }
}

/// A job that continues and records a successful run. Python rows do not call it.
pub(crate) fn idle_job() -> Arc<dyn Job> {
    Arc::new(ScriptedJob::new())
}

pub(crate) async fn shutdown(handle: WorkerHandle) {
    let stopped = handle.shutdown(tokio::time::Instant::now() + WAIT).await;
    assert!(stopped, "worker stopped before the deadline");
}

#[cfg(unix)]
pub(crate) use stub::{Call, Stub, read_pipe, wait_pipe};

/// A stub Python interpreter: a shell script that records how it was called
/// and behaves as the test says, so no test needs Python.
#[cfg(unix)]
mod stub {
    use std::fs;
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;

    use sc_cron::PythonHook;
    use tempfile::TempDir;

    use super::{WAIT, child_env};

    /// The script. `argv`, `cwd` and `stdin` of call N land in `calls/N/`.
    /// What it does next is read from `<event>.mode`, `<event>.out` and
    /// `<event>.exit`, where `<event>` is `stop` or `tick`:
    ///
    /// - mode `hang`: signal `ready` (a named pipe, if the test made one)
    ///   and wait until terminated;
    /// - mode `fork`: open the named pipe `life` for writing on fd 3 and start
    ///   a background process that inherits it, signals `ready` and waits. The
    ///   signal comes last and nothing forks after it, so every process of the
    ///   hook exists when the test hears it, and `life` reaches end of file
    ///   exactly when all of them are dead;
    /// - mode `flood`: write 200000 bytes to stdout and to stderr;
    /// - otherwise print `<event>.out` and exit with `<event>.exit` (default 0).
    const SCRIPT: &str = r#"import json, os, sys, threading, pathlib
root = pathlib.Path(@PATH@)
n = 1
while (root / "calls" / str(n)).is_dir():
    n += 1
call = root / "calls" / str(n)
call.mkdir(parents=True)
(call / "argv").write_text("\n".join(sys.argv) + "\n")
(call / "cwd").write_text(os.getcwd() + "\n")
stdin = sys.stdin.read()
(call / "stdin").write_text(stdin)
event = "tick"
if len(sys.argv) >= 2 and str(sys.argv[1]).endswith("stop"):
    event = "stop"
elif len(sys.argv) >= 2 and str(sys.argv[1]).endswith("tick"):
    event = "tick"
else:
    try:
        name = str(json.loads(stdin).get("event", ""))
        if name.endswith("stop"):
            event = "stop"
        elif name.endswith("tick"):
            event = "tick"
    except Exception:
        event = "tick"

def signal():
    ready = root / "ready"
    if ready.exists():
        ready.write_text("up\n")

mode_path = root / f"{event}.mode"
mode = mode_path.read_text().strip() if mode_path.exists() else ""
if mode == "hang":
    signal()
    threading.Event().wait()
    raise SystemExit(0)
if mode == "fork":
    life = open(root / "life", "w")
    os.set_inheritable(life.fileno(), True)
    pid = os.fork()
    if pid == 0:
        signal()
        threading.Event().wait()
        os._exit(0)
    os.waitpid(pid, 0)
    raise SystemExit(0)
if mode == "flood":
    sys.stdout.write("x" * 200000)
    sys.stderr.write("y" * 200000)
    raise SystemExit(0)
out = root / f"{event}.out"
if out.exists():
    sys.stdout.write(out.read_text())
code = root / f"{event}.exit"
if code.exists():
    raise SystemExit(int(code.read_text().strip() or "0"))
raise SystemExit(0)
"#;

    /// One recorded call of the stub.
    #[derive(Debug)]
    pub(crate) struct Call {
        pub(crate) argv: Vec<String>,
        pub(crate) cwd: PathBuf,
        pub(crate) stdin: String,
    }

    pub(crate) struct Stub {
        dir: TempDir,
        script: PathBuf,
    }

    impl Stub {
        pub(crate) fn new() -> Self {
            let dir = tempfile::Builder::new()
                .prefix("sc-cron-stub-")
                .tempdir()
                .expect("stub dir");
            let script_path = dir.path().join("hook.py");
            let path = serde_json::to_string(&dir.path().display().to_string()).expect("path");
            let script = SCRIPT.replace("@PATH@", &path);
            fs::write(&script_path, script).expect("write stub");
            Self {
                dir,
                script: script_path,
            }
        }

        pub(crate) fn dir(&self) -> &Path {
            self.dir.path()
        }

        /// The Python file `python3` runs for this stub.
        pub(crate) fn module(&self) -> &Path {
            &self.script
        }

        pub(crate) fn hook(&self, _module: &str) -> PythonHook {
            PythonHook::new(&self.script).expect("hook")
        }

        fn put(&self, file: &str, content: &str) {
            fs::write(self.dir.path().join(file), content).expect("write stub file");
        }

        /// What the hook prints for `event` (`stop` or `tick`).
        pub(crate) fn reply(&self, event: &str, stdout: &str) {
            self.put(&format!("{event}.out"), stdout);
        }

        /// The exit code of the hook for `event`.
        pub(crate) fn exit(&self, event: &str, code: i32) {
            self.put(&format!("{event}.exit"), &code.to_string());
        }

        /// The special behaviour for `event`: `hang`, `fork` or `flood`.
        pub(crate) fn mode(&self, event: &str, mode: &str) {
            self.put(&format!("{event}.mode"), mode);
        }

        /// Makes the named pipe `name` in the stub directory.
        pub(crate) fn fifo(&self, name: &str) -> PathBuf {
            let path = self.dir.path().join(name);
            let status = child_env::command("mkfifo")
                .arg(&path)
                .status()
                .expect("mkfifo");
            assert!(status.success(), "mkfifo {}", path.display());
            path
        }

        /// The calls so far, oldest first.
        pub(crate) fn calls(&self) -> Vec<Call> {
            let mut calls = Vec::new();
            for n in 1.. {
                let call = self.dir.path().join("calls").join(n.to_string());
                if !call.is_dir() {
                    break;
                }
                let read = |file: &str| fs::read_to_string(call.join(file)).expect("call file");
                calls.push(Call {
                    argv: read("argv").lines().map(str::to_owned).collect(),
                    cwd: PathBuf::from(read("cwd").trim_end()),
                    stdin: read("stdin"),
                });
            }
            calls
        }
    }

    /// Reads the named pipe `path` to its end on a thread of its own.
    ///
    /// Opening blocks until a writer opens the pipe, and the read ends when
    /// every writer has closed it, so the receiver's value arrives exactly
    /// when the stub has written (`ready`) or every process holding the pipe
    /// has died (`life`). The thread is detached, so a pipe nobody ever
    /// writes cannot hang the test process.
    pub(crate) fn read_pipe(path: PathBuf) -> mpsc::Receiver<Vec<u8>> {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Ok(mut pipe) = fs::File::open(path) {
                // A read error leaves what was read; the end of file is the signal.
                let _ = pipe.read_to_end(&mut bytes);
            }
            // The test may have given up; nobody to tell then.
            let _ = sender.send(bytes);
        });
        receiver
    }

    /// Waits for the end of the data of a pipe read by [`read_pipe`], failing
    /// after [`WAIT`].
    pub(crate) async fn wait_pipe(receiver: mpsc::Receiver<Vec<u8>>, what: &str) -> Vec<u8> {
        let heard = tokio::task::spawn_blocking(move || receiver.recv_timeout(WAIT))
            .await
            .expect("join");
        assert!(heard.is_ok(), "timed out waiting for {what}");
        heard.unwrap_or_default()
    }
}
