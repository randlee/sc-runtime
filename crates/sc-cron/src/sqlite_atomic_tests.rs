#![cfg(test)]
//! Atomic flag transitions observed across the actual native commit boundary.
use super::*;
use crate::ScheduleSpec;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
use std::thread::{self, JoinHandle};

// Bounds every native receive/join in a held write, including panic cleanup.
// It only fails a hung test, reporting the actual commit boundary reached.
struct HangGuard {
    cancel: Option<mpsc::Sender<()>>,
    worker: Option<JoinHandle<()>>,
}
impl HangGuard {
    fn new(commits: Arc<AtomicUsize>) -> Self {
        let (cancel, cancelled) = mpsc::channel();
        let worker = thread::spawn(move || {
            if matches!(
                cancelled.recv_timeout(crate::ManualClock::HANG_GUARD),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                eprintln!(
                    "native atomic-write test hung; commits observed={}",
                    commits.load(Ordering::SeqCst)
                );
                std::process::abort();
            }
        });
        Self {
            cancel: Some(cancel),
            worker: Some(worker),
        }
    }
}
impl Drop for HangGuard {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
        if let Some(worker) = self.worker.take() {
            worker.join().expect("hang guard joined");
        }
    }
}

struct HeldWrite<R> {
    entered: mpsc::Receiver<()>,
    release: Option<mpsc::Sender<()>>,
    worker: Option<JoinHandle<R>>,
    commits: Arc<AtomicUsize>,
    _hang_guard: HangGuard,
}
impl<R> HeldWrite<R> {
    fn finish(mut self) -> R {
        self.release.take().unwrap().send(()).unwrap();
        self.worker.take().unwrap().join().expect("writer joined")
    }
}
impl<R> Drop for HeldWrite<R> {
    fn drop(&mut self) {
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn hold_commit<R: Send + 'static>(
    store: Arc<SqliteScheduleStore>,
    write: impl FnOnce(&SqliteScheduleStore) -> R + Send + 'static,
) -> HeldWrite<R> {
    let (arrived, entered) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let commits = Arc::new(AtomicUsize::new(0));
    let count = commits.clone();
    let hang_guard = HangGuard::new(commits.clone());
    store
        .connection
        .lock()
        .unwrap()
        .commit_hook(Some(move || {
            if count.fetch_add(1, Ordering::SeqCst) == 0 {
                arrived.send(()).unwrap();
                wait.recv_timeout(crate::ManualClock::HANG_GUARD)
                    .expect("test releases commit");
            }
            false
        }))
        .expect("install native commit hook");
    let worker = thread::spawn(move || write(&store));
    HeldWrite {
        entered,
        release: Some(release),
        worker: Some(worker),
        commits,
        _hang_guard: hang_guard,
    }
}
fn snapshot(connection: &Connection) -> Vec<(String, bool, i64, String)> {
    connection.prepare("SELECT name, enabled, generation, next_run_at FROM sc_cron_schedule WHERE ended_at IS NULL ORDER BY name").unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))).unwrap()
        .collect::<Result<_, _>>().unwrap()
}
fn schedule(name: &str) -> NewSchedule {
    NewSchedule {
        spec: ScheduleSpec::new(
            name,
            "*/5 * * * * *",
            Duration::from_secs(30),
            serde_json::json!({"goal": "atomic"}),
        )
        .unwrap(),
        jitter: Duration::from_millis(17),
        next_run_at: "2026-10-02T12:00:00Z".parse().unwrap(),
    }
}
fn at() -> Timestamp {
    "2026-10-01T12:00:00Z".parse().unwrap()
}
fn name(text: &str) -> ScheduleName {
    ScheduleName::new(text).unwrap()
}

#[test]
fn set_enabled_many_commits_both_flags_together() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("atomic.db");
    let store = Arc::new(SqliteScheduleStore::open(&path, ScheduleLimits::default()).unwrap());
    let a = store.create(&schedule("a"), at()).unwrap();
    let b = store.create(&schedule("b"), at()).unwrap();
    let peer = Connection::open(&path).unwrap();
    let before = snapshot(&peer);
    let write = hold_commit(store.clone(), |store| {
        store.set_enabled_many(&[(name("a"), false), (name("b"), false)])
    });
    write
        .entered
        .recv_timeout(crate::ManualClock::HANG_GUARD)
        .expect("native commit hook reached (failure guard only)");
    assert_eq!(snapshot(&peer), before, "old snapshot while commit is held");
    assert_eq!(write.commits.load(Ordering::SeqCst), 1);
    let commits = write.commits.clone();
    assert!(write.finish().unwrap());
    assert_eq!(
        commits.load(Ordering::SeqCst),
        1,
        "one transaction for both flags"
    );
    let mut expected = before;
    for row in &mut expected {
        row.1 = false;
    }
    assert_eq!(
        snapshot(&peer),
        expected,
        "both flags change without generation/next-run changes"
    );
    for original in [a, b] {
        let mut expected = original.clone();
        expected.enabled = false;
        assert_eq!(store.get(original.id).unwrap(), Some(expected));
    }
    assert!(store.set_enabled_many(&[]).unwrap());
}

#[test]
fn replace_and_set_enabled_commits_the_row_and_other_flag_together() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("atomic.db");
    let store = Arc::new(SqliteScheduleStore::open(&path, ScheduleLimits::default()).unwrap());
    store.create(&schedule("builtin"), at()).unwrap();
    let peer = Connection::open(&path).unwrap();
    for python_on in [true, false] {
        let before = snapshot(&peer);
        let write = hold_commit(store.clone(), move |store| {
            store.replace_and_set_enabled(
                &schedule("python"),
                python_on,
                at(),
                &[(name("builtin"), !python_on)],
            )
        });
        write
            .entered
            .recv_timeout(crate::ManualClock::HANG_GUARD)
            .expect("native commit hook reached (failure guard only)");
        assert_eq!(
            snapshot(&peer),
            before,
            "complete old snapshot before commit"
        );
        let commits = write.commits.clone();
        let row = write.finish().unwrap().unwrap();
        assert_eq!(row.enabled, python_on);
        assert_eq!(
            commits.load(Ordering::SeqCst),
            1,
            "row and flag share one commit"
        );
        let after = snapshot(&peer);
        assert_eq!(after.len(), 2);
        assert_eq!((after[0].0.as_str(), after[0].1), ("builtin", !python_on));
        assert_eq!((after[1].0.as_str(), after[1].1), ("python", python_on));
        assert_eq!(after[0].2, before[0].2);
        assert_eq!(after[0].3, before[0].3);
        assert_eq!(after[1].2, i64::from(row.generation.get()));
        assert_eq!(after[1].3, row.next_run_at.unwrap().to_string());
    }
}
