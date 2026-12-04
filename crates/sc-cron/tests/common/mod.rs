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

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sc_cron::{
    Clock, CronError, CronStorage, Generation, HookTarget, Job, ManualClock, NewSchedule,
    RunOutcome, Schedule, ScheduleId, ScheduleLimits, ScheduleName, ScheduleSpec, Scheduler,
    SeqJitter, StopDecision, StoreError, StoreErrorKind, TestStorageOperation, TestStorageOutcome,
    Timestamp, WorkerHandle,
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
    pub(crate) inner: Arc<CronStorage>,
    writer: sc_runtime_db_sqlite::blocking::SqliteWriter,
    _dir: tempfile::TempDir,
    writes: watch::Sender<Vec<Write>>,
    lists: watch::Sender<usize>,
    failures: watch::Sender<usize>,
    fail_stop: AtomicBool,
    fail_disable: AtomicBool,
    fail_every_stop: AtomicBool,
}

impl RecordingStore {
    pub(crate) async fn new() -> Arc<Self> {
        use sc_runtime_db_sqlite::{SqliteOpenOptions, async_impl::SqliteDatabase};
        let dir = tempfile::tempdir().expect("store directory");
        let db = SqliteDatabase::open(dir.path().join("cron.db"), SqliteOpenOptions::default())
            .await
            .expect("store");
        sc_storage::register_schema(&db, &sc_cron::schema_spec())
            .await
            .expect("schema");
        let writer = db.writer();
        let inner = Arc::new(CronStorage::new(db, ScheduleLimits::default()));
        let mut receiver = inner.subscribe_observations();
        let store = Arc::new(Self {
            inner,
            writer,
            _dir: dir,
            writes: watch::Sender::new(Vec::new()),
            lists: watch::Sender::new(0),
            failures: watch::Sender::new(0),
            fail_stop: AtomicBool::new(false),
            fail_disable: AtomicBool::new(false),
            fail_every_stop: AtomicBool::new(false),
        });
        let weak = Arc::downgrade(&store);
        tokio::spawn(async move {
            let mut processed = 0;
            while receiver.changed().await.is_ok() {
                let events = receiver.borrow_and_update().clone();
                let Some(store) = weak.upgrade() else { return };
                for event in &events[processed..] {
                    store.received(event);
                }
                processed = events.len();
            }
        });
        store
    }
    fn trigger(&self, operation: &str, enabled: bool) {
        let sql = match (operation, enabled) {
            ("stop", true) => {
                "CREATE TRIGGER IF NOT EXISTS test_fault_stop BEFORE UPDATE ON sc_cron_schedule WHEN OLD.ended_at IS NULL AND NEW.ended_at IS NOT NULL BEGIN SELECT RAISE(ABORT, 'test stop failure'); END"
            }
            ("disable", true) => {
                "CREATE TRIGGER IF NOT EXISTS test_fault_disable BEFORE UPDATE ON sc_cron_schedule WHEN OLD.enabled = 1 AND NEW.enabled = 0 AND NEW.last_run_at IS NOT NULL BEGIN SELECT RAISE(ABORT, 'test disable failure'); END"
            }
            ("stop", false) => "DROP TRIGGER IF EXISTS test_fault_stop",
            ("disable", false) => "DROP TRIGGER IF EXISTS test_fault_disable",
            _ => panic!("unknown test fault"),
        };
        self.writer.execute(sql, &[]).expect("set test trigger");
    }
    fn received(&self, event: &sc_cron::TestStorageEvent) {
        let changed = match event.outcome {
            TestStorageOutcome::Applied(changed) => changed,
            TestStorageOutcome::Failed => {
                if matches!(event.operation, TestStorageOperation::List) {
                    self.lists.send_modify(|count| *count += 1);
                }
                match &event.operation {
                    TestStorageOperation::Stop(_)
                        if self.fail_stop.swap(false, Ordering::SeqCst)
                            && !self.fail_every_stop.load(Ordering::SeqCst) =>
                    {
                        self.trigger("stop", false)
                    }
                    TestStorageOperation::Disable(_)
                        if self.fail_disable.swap(false, Ordering::SeqCst) =>
                    {
                        self.trigger("disable", false)
                    }
                    _ => {}
                }
                self.failures.send_modify(|count| *count += 1);
                return;
            }
        };
        match (&event.operation, event.id) {
            (TestStorageOperation::List, _) => self.lists.send_modify(|count| *count += 1),
            (TestStorageOperation::Run(outcome), Some(id)) => self.log(Write::Run {
                id,
                outcome: outcome.clone(),
                changed,
            }),
            (TestStorageOperation::Next, Some(id)) => self.log(Write::Next { id, changed }),
            (TestStorageOperation::Stop(reason), Some(id)) => self.log(Write::Stop {
                id,
                reason: reason.clone(),
                changed,
            }),
            (TestStorageOperation::Disable(reason), Some(id)) => self.log(Write::Disable {
                id,
                reason: reason.clone(),
                changed,
            }),
            _ => {}
        }
    }
    pub(crate) fn fail_next_stop(&self) {
        self.fail_stop.store(true, Ordering::SeqCst);
        self.trigger("stop", true);
    }
    pub(crate) fn fail_every_stop(&self, on: bool) {
        self.fail_every_stop.store(on, Ordering::SeqCst);
        self.trigger("stop", on);
    }
    pub(crate) fn failure_count(&self) -> usize {
        *self.failures.borrow()
    }
    pub(crate) fn fail_next_disable(&self) {
        self.fail_disable.store(true, Ordering::SeqCst);
        self.trigger("disable", true);
    }
    pub(crate) fn lists(&self) -> usize {
        *self.lists.borrow()
    }
    pub(crate) async fn wait_failures(&self, count: usize) {
        wait_on(
            &self.failures,
            &format!("{count} planted failures"),
            |seen| *seen >= count,
        )
        .await;
    }
    fn log(&self, write: Write) {
        self.writes.send_modify(|writes| writes.push(write));
    }
    pub(crate) fn writes(&self) -> Vec<Write> {
        self.writes.borrow().clone()
    }
    pub(crate) fn subscribe_writes(&self) -> watch::Receiver<Vec<Write>> {
        self.writes.subscribe()
    }
    pub(crate) async fn get(&self, id: ScheduleId) -> Result<Option<Schedule>, CronError> {
        self.inner.get(id).await
    }
    pub(crate) async fn list_active(&self) -> Result<Vec<Schedule>, CronError> {
        self.inner.list_active().await
    }
    pub(crate) async fn record_run(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        outcome: &RunOutcome,
    ) -> Result<bool, CronError> {
        self.inner.record_run(id, generation, at, outcome).await
    }
    pub(crate) async fn set_next(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
    ) -> Result<bool, CronError> {
        self.inner.set_next(id, generation, at).await
    }
    pub(crate) async fn set_enabled(
        &self,
        name: &ScheduleName,
        enabled: bool,
    ) -> Result<bool, CronError> {
        self.inner.set_enabled(name, enabled).await
    }
    pub(crate) async fn stop(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        self.inner.stop(id, generation, at, reason).await
    }
    pub(crate) async fn disable(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        self.inner.disable(id, generation, at, reason).await
    }
    pub(crate) async fn wait_write(&self, what: &str, condition: impl Fn(&Write) -> bool) {
        wait_on(&self.writes, what, |writes| writes.iter().any(&condition)).await;
    }
    pub(crate) async fn wait_writes(&self, what: &str, condition: impl FnMut(&Vec<Write>) -> bool) {
        wait_on(&self.writes, what, condition).await;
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
        self.wait_write("schedule stopped", |write| matches!(write, Write::Stop { id: stopped, reason: why, changed: true } if *stopped == id && why == reason)).await;
    }
    pub(crate) async fn wait_disabled(&self, schedule: &Schedule, reason: &str) {
        let id = schedule.id;
        self.wait_write("schedule disabled", |write| matches!(write, Write::Disable { id: disabled, reason: why, changed: true } if *disabled == id && why == reason)).await;
    }
    pub(crate) async fn wait_next_refused(&self, schedule: &Schedule) {
        let id = schedule.id;
        self.wait_write(
            "set_next refused",
            |write| matches!(write, Write::Next { id: refused, changed: false } if *refused == id),
        )
        .await;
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

pub(crate) type TestScheduler = Scheduler<ManualClock, SeqJitter>;

/// A scheduler on a manual clock over a recording in-memory store.
pub(crate) struct Fixture {
    pub(crate) store: Arc<RecordingStore>,
    pub(crate) clock: Arc<ManualClock>,
    pub(crate) scheduler: TestScheduler,
}

impl Fixture {
    pub(crate) async fn new() -> Self {
        Self::build(|scheduler| scheduler).await
    }

    /// A fixture whose worker reloads every `interval` while a disabled
    /// schedule exists.
    pub(crate) async fn with_reload_poll(interval: Duration) -> Self {
        Self::build(|scheduler| scheduler.with_reload_poll(interval)).await
    }

    async fn build(configure: impl FnOnce(TestScheduler) -> TestScheduler) -> Self {
        let store = RecordingStore::new().await;
        let clock = Arc::new(ManualClock::new(at("2026-10-19T00:00:00Z")));
        let scheduler = configure(Scheduler::new(
            store.inner.clone(),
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

    pub(crate) async fn start(&self, spec: ScheduleSpec) -> Schedule {
        self.scheduler.start(spec).await.expect("start")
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

    pub(crate) async fn row(&self, schedule: &Schedule) -> Schedule {
        self.store
            .get(schedule.id)
            .await
            .expect("get")
            .expect("row exists")
    }
}

/// A job that continues and records a successful run. Python rows do not call it.
pub(crate) fn idle_job() -> Arc<dyn Job> {
    Arc::new(ScriptedJob::new())
}

pub(crate) async fn shutdown(handle: WorkerHandle, clock: &ManualClock) {
    let deadline = clock.monotonic_now() + WAIT;
    let stopped = tokio::time::timeout(WAIT, handle.shutdown(deadline.into()))
        .await
        .expect("worker shutdown did not complete");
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
    ///   and sleep for an hour;
    /// - mode `fork`: open the named pipe `life` for writing on fd 3 and start
    ///   a background process that inherits it, signals `ready` and sleeps. The
    ///   signal comes last and nothing forks after it, so every process of the
    ///   hook exists when the test hears it, and `life` reaches end of file
    ///   exactly when all of them are dead;
    /// - mode `flood`: write 200000 bytes to stdout and to stderr;
    /// - otherwise print `<event>.out` and exit with `<event>.exit` (default 0).
    const SCRIPT: &str = r#"import json, os, sys, time, pathlib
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
    time.sleep(3600)
    raise SystemExit(0)
if mode == "fork":
    life = open(root / "life", "w")
    os.set_inheritable(life.fileno(), True)
    pid = os.fork()
    if pid == 0:
        signal()
        time.sleep(3600)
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
