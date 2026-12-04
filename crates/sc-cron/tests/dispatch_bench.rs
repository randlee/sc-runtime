//! Dispatch benchmark and store-call counts for [`Scheduler::run_due`].
//!
//! Two tests share one in-memory store double:
//!
//! - `run_due_store_call_counts` runs in default CI. It asserts how many
//!   store calls one `run_due` makes for N due rows. It reads no clock and
//!   asserts on no duration.
//! - `bench_dispatch_run_due` is `#[ignore]`d and returns at once unless
//!   `SC_CRON_BENCH=1`. It times `run_due` for 1, 100 and 1000 due rows and
//!   writes `dispatch.report.json` under `target/sc-cron-dispatch-bench/`
//!   (or `$CARGO_TARGET_DIR/sc-cron-dispatch-bench`). It asserts on run
//!   counts only, never on a duration. Timings are authoritative only from
//!   the controlled host (ADR-RUN-0015).
//!
//! Inputs are controlled: a `ManualClock` moved one minute per iteration, a
//! `SeqJitter` that returns zero, a fixed number of rows that are all due,
//! and a job that returns at once. Nothing sleeps and no real timer is armed.
//! The Monty and Python hook paths are measured by `sc_compose_bench.rs`
//! (cases `production_bridge` and `py_hook`) and are not repeated here.
//!
//! Run (see `docs/sc-cron/benchmark-dispatch.md`):
//! ```text
//! SC_CRON_BENCH=1 rustup run 1.98.1 cargo test -p sc-cron --release \
//!   --test dispatch_bench -- --ignored --nocapture bench_dispatch_run_due
//! ```

use std::error::Error;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sc_cron::{
    CronError, Generation, Job, ManualClock, NewSchedule, RunOutcome, Schedule, ScheduleId,
    ScheduleName, ScheduleSpec, ScheduleStore, Scheduler, SeqJitter, StopDecision, StoreError,
    StoreErrorKind, Timestamp,
};

type TestResult = Result<(), Box<dyn Error>>;

/// Due-row counts measured and counted, in order.
const DUE_ROWS: [usize; 3] = [1, 100, 1000];
/// Timed `run_due` calls per case. Odd, so the median is one sample.
const TIMED_ITERS: usize = 101;
/// Untimed `run_due` calls per case before the timed ones.
const WARMUP_ITERS: usize = 5;
/// Every row runs at second 0 of every minute.
const EVERY_MINUTE: &str = "0 * * * * *";
const START: &str = "2026-10-19T00:00:00Z";
const HARNESS_SCHEMA: &str = "sc-runtime/benchmark-cron-harness/v1";
const REPORT_DIR: &str = "sc-cron-dispatch-bench";
const REPORT_JSON: &str = "dispatch.report.json";

fn store_error(detail: &str) -> CronError {
    CronError::Store(StoreError::new(StoreErrorKind::Other, detail.to_owned()))
}

/// Store calls made since the last [`MemoryStore::take_counts`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    list_active: u64,
    get: u64,
    set_next: u64,
    record_run: u64,
    stop: u64,
    disable: u64,
}

#[derive(Default)]
struct Counters {
    list_active: AtomicU64,
    get: AtomicU64,
    set_next: AtomicU64,
    record_run: AtomicU64,
    stop: AtomicU64,
    disable: AtomicU64,
}

/// An in-memory schedule store with no I/O.
///
/// Rows live in one `Vec`; a row's id is its index plus one. Every run-state
/// call takes the one lock, indexes one row and writes its fields, so each
/// call does the same fixed work whatever the table size. `list_active`
/// clones every active row, which is the answer it must return. The store's
/// cost is therefore the same before and after a storage change, and the
/// benchmark compares the dispatch path and not the store.
#[derive(Default)]
struct MemoryStore {
    rows: Mutex<Vec<Schedule>>,
    counters: Counters,
}

impl MemoryStore {
    fn rows(&self) -> Result<MutexGuard<'_, Vec<Schedule>>, CronError> {
        self.rows
            .lock()
            .map_err(|_| store_error("dispatch store double: lock poisoned"))
    }

    /// Returns the calls counted so far and resets every counter to zero.
    fn take_counts(&self) -> Counts {
        let take = |counter: &AtomicU64| counter.swap(0, Ordering::SeqCst);
        Counts {
            list_active: take(&self.counters.list_active),
            get: take(&self.counters.get),
            set_next: take(&self.counters.set_next),
            record_run: take(&self.counters.record_run),
            stop: take(&self.counters.stop),
            disable: take(&self.counters.disable),
        }
    }

    /// Applies `write` to the active row `(id, generation)`; `Ok(false)` when fenced.
    fn write_active(
        &self,
        id: ScheduleId,
        generation: Generation,
        write: impl FnOnce(&mut Schedule) -> bool,
    ) -> Result<bool, CronError> {
        let mut rows = self.rows()?;
        let index = usize::try_from(id.get())
            .ok()
            .and_then(|value| value.checked_sub(1));
        let Some(row) = index.and_then(|index| rows.get_mut(index)) else {
            return Ok(false);
        };
        if row.generation != generation || row.ended_at.is_some() {
            return Ok(false);
        }
        Ok(write(row))
    }
}

fn bump(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::SeqCst);
}

impl ScheduleStore for MemoryStore {
    fn create(&self, schedule: &NewSchedule, created_at: Timestamp) -> Result<Schedule, CronError> {
        let mut rows = self.rows()?;
        if rows
            .iter()
            .any(|row| row.spec.name == schedule.spec.name && row.ended_at.is_none())
        {
            return Err(CronError::AlreadyActive(schedule.spec.name.clone()));
        }
        let id = u64::try_from(rows.len())
            .ok()
            .and_then(|count| count.checked_add(1))
            .ok_or_else(|| store_error("dispatch store double: id overflow"))?;
        let row = Schedule {
            id: ScheduleId::new(id),
            generation: Generation::FIRST,
            spec: schedule.spec.clone(),
            jitter: schedule.jitter,
            created_at,
            next_run_at: Some(schedule.next_run_at),
            last_run_at: None,
            last_outcome: None,
            ended_at: None,
            stop_reason: None,
            enabled: true,
        };
        rows.push(row.clone());
        Ok(row)
    }

    fn get(&self, id: ScheduleId) -> Result<Option<Schedule>, CronError> {
        bump(&self.counters.get);
        let rows = self.rows()?;
        let index = usize::try_from(id.get())
            .ok()
            .and_then(|value| value.checked_sub(1));
        Ok(index.and_then(|index| rows.get(index)).cloned())
    }

    fn list_active(&self) -> Result<Vec<Schedule>, CronError> {
        bump(&self.counters.list_active);
        let rows = self.rows()?;
        Ok(rows
            .iter()
            .filter(|row| row.ended_at.is_none())
            .cloned()
            .collect())
    }

    fn record_run(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        outcome: &RunOutcome,
    ) -> Result<bool, CronError> {
        bump(&self.counters.record_run);
        self.write_active(id, generation, |row| {
            row.last_run_at = Some(at);
            row.last_outcome = Some(outcome.clone());
            true
        })
    }

    fn set_next(
        &self,
        id: ScheduleId,
        generation: Generation,
        next_run_at: Timestamp,
    ) -> Result<bool, CronError> {
        bump(&self.counters.set_next);
        self.write_active(id, generation, |row| {
            if !row.enabled {
                return false;
            }
            row.next_run_at = Some(next_run_at);
            true
        })
    }

    fn stop(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        bump(&self.counters.stop);
        self.write_active(id, generation, |row| {
            row.ended_at = Some(at);
            row.stop_reason = Some(reason.to_owned());
            row.next_run_at = None;
            true
        })
    }

    fn set_enabled(&self, name: &ScheduleName, enabled: bool) -> Result<bool, CronError> {
        let mut rows = self.rows()?;
        let row = rows
            .iter_mut()
            .find(|row| row.spec.name == *name && row.ended_at.is_none());
        Ok(row.map(|row| row.enabled = enabled).is_some())
    }

    fn disable(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        bump(&self.counters.disable);
        self.write_active(id, generation, |row| {
            row.enabled = false;
            row.last_run_at = Some(at);
            row.last_outcome = Some(RunOutcome::Refused(reason.to_owned()));
            true
        })
    }

    fn set_enabled_many(&self, flags: &[(ScheduleName, bool)]) -> Result<bool, CronError> {
        let mut rows = self.rows()?;
        let active = |rows: &[Schedule], name: &ScheduleName| {
            rows.iter()
                .position(|row| row.spec.name == *name && row.ended_at.is_none())
        };
        let mut found = Vec::with_capacity(flags.len());
        for (name, enabled) in flags {
            let Some(index) = active(&rows, name) else {
                return Ok(false);
            };
            found.push((index, *enabled));
        }
        for (index, enabled) in found {
            if let Some(row) = rows.get_mut(index) {
                row.enabled = enabled;
            }
        }
        Ok(true)
    }

    fn replace_and_set_enabled(
        &self,
        _schedule: &NewSchedule,
        _enabled: bool,
        _created_at: Timestamp,
        _flags: &[(ScheduleName, bool)],
    ) -> Result<Option<Schedule>, CronError> {
        // Not on the dispatch path; the double refuses it with a store error.
        Err(store_error(
            "dispatch store double: replace_and_set_enabled is not supported",
        ))
    }
}

/// A job whose stop check continues and whose run returns at once.
struct ReturnAtOnce;

#[async_trait]
impl Job for ReturnAtOnce {
    async fn run(&self, _payload: &serde_json::Value, _deadline: Instant) -> RunOutcome {
        RunOutcome::Ok
    }

    async fn should_stop(&self, _payload: &serde_json::Value) -> StopDecision {
        StopDecision::Continue
    }
}

struct Fixture {
    store: Arc<MemoryStore>,
    clock: Arc<ManualClock>,
    scheduler: Scheduler<MemoryStore, ManualClock, SeqJitter>,
    job: Arc<dyn Job>,
}

impl Fixture {
    /// A scheduler over the store double with `rows` schedules, none due yet.
    fn with_rows(rows: usize) -> Result<Self, Box<dyn Error>> {
        let start: DateTime<Utc> = START.parse()?;
        let store = Arc::new(MemoryStore::default());
        let clock = Arc::new(ManualClock::new(start));
        let scheduler = Scheduler::new(
            Arc::clone(&store),
            Arc::clone(&clock),
            Arc::new(SeqJitter::default()),
        );
        for index in 0..rows {
            let spec = ScheduleSpec::new(
                &format!("row-{index}"),
                EVERY_MINUTE,
                Duration::from_secs(20),
                serde_json::json!({"n": index}),
            )?;
            scheduler.start(spec)?;
        }
        store.take_counts();
        Ok(Self {
            store,
            clock,
            scheduler,
            job: Arc::new(ReturnAtOnce),
        })
    }

    /// Moves the clock to the next minute, which makes every row due.
    fn make_all_due(&self) {
        self.clock.advance(chrono::Duration::seconds(60));
    }
}

/// The store calls one `run_due` must make when `rows` rows are due.
///
/// One read of the table; per due row, the next run stored before the launch,
/// the outcome recorded, and the next run stored again with the record. A
/// recurring row is never ended, disabled or read back.
fn expected_counts(rows: usize) -> Result<Counts, Box<dyn Error>> {
    let rows = u64::try_from(rows)?;
    Ok(Counts {
        list_active: 1,
        get: 0,
        set_next: 2 * rows,
        record_run: rows,
        stop: 0,
        disable: 0,
    })
}

#[tokio::test]
async fn run_due_store_call_counts() -> TestResult {
    for rows in DUE_ROWS {
        let fixture = Fixture::with_rows(rows)?;

        // Nothing is due yet: one read of the table and no write.
        let runs = fixture.scheduler.run_due(Arc::clone(&fixture.job)).await?;
        assert!(runs.is_empty(), "{rows} rows: nothing is due at the start");
        assert_eq!(
            fixture.store.take_counts(),
            Counts {
                list_active: 1,
                ..Counts::default()
            },
            "{rows} rows, none due"
        );

        // Two due passes: the counts repeat on every pass.
        for pass in 1..=2 {
            fixture.make_all_due();
            let runs = fixture.scheduler.run_due(Arc::clone(&fixture.job)).await?;
            assert_eq!(runs.len(), rows, "{rows} rows, pass {pass}: every row ran");
            assert!(
                runs.iter().all(|run| run.outcome == RunOutcome::Ok),
                "{rows} rows, pass {pass}: every run is Ok"
            );
            assert_eq!(
                fixture.store.take_counts(),
                expected_counts(rows)?,
                "{rows} rows, pass {pass}"
            );
        }
    }
    Ok(())
}

fn bench_enabled() -> bool {
    std::env::var("SC_CRON_BENCH").ok().as_deref() == Some("1")
}

fn report_path() -> PathBuf {
    let dir = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
    };
    dir.join(REPORT_DIR).join(REPORT_JSON)
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Times `TIMED_ITERS` calls of `run_due` with `rows` due rows each.
async fn measure_case(rows: usize) -> Result<serde_json::Value, Box<dyn Error>> {
    let fixture = Fixture::with_rows(rows)?;
    let mut samples = Vec::with_capacity(TIMED_ITERS);
    let mut counts = Counts::default();
    for iteration in 0..WARMUP_ITERS + TIMED_ITERS {
        fixture.make_all_due();
        fixture.store.take_counts();
        let started = Instant::now();
        let runs = fixture.scheduler.run_due(Arc::clone(&fixture.job)).await?;
        let elapsed = started.elapsed();
        assert_eq!(runs.len(), rows, "{rows} rows: every row ran");
        counts = fixture.store.take_counts();
        if iteration >= WARMUP_ITERS {
            samples.push(elapsed);
        }
    }
    let total: Duration = samples.iter().sum();
    samples.sort_unstable();
    let median = samples
        .get(samples.len() / 2)
        .copied()
        .ok_or("no timed samples")?;
    let min = samples.first().copied().ok_or("no timed samples")?;
    let max = samples.last().copied().ok_or("no timed samples")?;
    let timed = u32::try_from(TIMED_ITERS)?;
    let per_row = u32::try_from(rows)?;
    eprintln!(
        "dispatch_due_{rows}: median {median:?}, min {min:?}, max {max:?} over {TIMED_ITERS} runs (+{WARMUP_ITERS} warmup)"
    );
    Ok(serde_json::json!({
        "id": format!("dispatch_due_{rows}"),
        "label": format!("Scheduler::run_due, {rows} due Rust rows"),
        "due_rows": rows,
        "timed_iters": TIMED_ITERS,
        "warmup_iters": WARMUP_ITERS,
        "median_ms_per_run": millis(median),
        "ms_per_run": millis(total / timed),
        "min_ms_per_run": millis(min),
        "max_ms_per_run_observed": millis(max),
        "total_ms": millis(total),
        "median_us_per_due_row": millis(median / per_row) * 1000.0,
        "store_calls_per_run": {
            "list_active": counts.list_active,
            "get": counts.get,
            "set_next": counts.set_next,
            "record_run": counts.record_run,
            "stop": counts.stop,
            "disable": counts.disable,
        },
    }))
}

#[tokio::test]
#[ignore = "set SC_CRON_BENCH=1 to run; timings are authoritative only on the controlled host"]
async fn bench_dispatch_run_due() -> TestResult {
    if !bench_enabled() {
        return Ok(());
    }
    let mut cases = Vec::with_capacity(DUE_ROWS.len());
    for rows in DUE_ROWS {
        cases.push(measure_case(rows).await?);
    }
    let doc = serde_json::json!({
        "schema": HARNESS_SCHEMA,
        "cargo_profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "runtime": "tokio current_thread; store calls on the blocking pool",
        "inputs": {
            "clock": "ManualClock, advanced 60 s before each run_due",
            "jitter": "SeqJitter::default() (zero)",
            "expression": EVERY_MINUTE,
            "job": "returns RunOutcome::Ok at once; stop check continues",
            "store": "in-memory double, no I/O",
        },
        "cases": cases,
    });
    let path = report_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&doc)? + "\n")?;
    eprintln!("Wrote {}", path.display());
    Ok(())
}
