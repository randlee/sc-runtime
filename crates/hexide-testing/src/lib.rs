//! Test tools for patterns the Hexide architecture documents. Each item
//! implements a pattern a Hexide document endorses; the first set comes from the
//! deterministic-tests guideline (`docs/guidelines/deterministic-tests.md` in the
//! hexide repository).
//!
//! A test's result depends only on the code under test and the inputs the test
//! declares. This crate holds the pieces every such test needs: the one hang
//! guard, a virtual clock, guarded waits that report what they captured, and a
//! child process command with a declared environment. Use it only as a
//! dev-dependency.
//!
//! For async code, use tokio's own paused clock (`#[tokio::test(start_paused = true)]`)
//! in core tests; this crate does not build another. A paused clock must never
//! be used over real I/O (a subprocess, pipe or socket): the runtime advances
//! past an idle task waiting on it and the guard fires at once.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::process::Command;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Ends a hung test. Far above any expected duration; never a pass/fail decision
/// on a slow host. The one definition for every crate that uses this crate.
pub const HANG_GUARD: Duration = Duration::from_secs(1800);

/// Reads the injected clock.
pub type Now = Arc<dyn Fn() -> Instant + Send + Sync>;

/// Waits for a duration on the injected clock, or reports cancellation.
pub type Wait = Arc<dyn Fn(Duration) -> Result<(), Cancelled> + Send + Sync>;

/// The wait was cancelled before its duration passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

/// A clock that advances only when its `Wait` is called. Both halves are
/// virtual: a wait never blocks on a real timer.
#[must_use]
pub fn virtual_time() -> (Now, Wait) {
    let base = Instant::now(); // an origin only; never compared with real time
    let elapsed = Arc::new(Mutex::new(Duration::ZERO));
    let read = Arc::clone(&elapsed);
    let now: Now = Arc::new(move || base + *read.lock().unwrap_or_else(PoisonError::into_inner));
    let wait: Wait = Arc::new(move |duration| {
        *elapsed.lock().unwrap_or_else(PoisonError::into_inner) += duration;
        Ok(())
    });
    (now, wait)
}

/// Receives the next value, with the hang guard as the only deadline. A hang or
/// a dropped sender fails the test and reports `captured`, the state seen so far.
///
/// # Panics
///
/// When nothing arrives within [`HANG_GUARD`] or every sender is dropped.
pub fn recv_guarded<T>(receiver: &Receiver<T>, captured: &dyn Debug) -> T {
    match receiver.recv_timeout(HANG_GUARD) {
        Ok(value) => value,
        Err(RecvTimeoutError::Timeout) => {
            panic!("hang guard: nothing received after {HANG_GUARD:?}; captured {captured:?}")
        }
        Err(RecvTimeoutError::Disconnected) => {
            panic!("every sender dropped before a value arrived; captured {captured:?}")
        }
    }
}

/// Awaits `future`, with the hang guard as the only deadline. Under a paused
/// clock the guard is virtual and costs nothing; never use a paused clock when
/// `future` waits on real I/O.
///
/// # Panics
///
/// When `future` is still pending after [`HANG_GUARD`].
#[cfg(feature = "tokio")]
pub async fn await_guarded<F: Future>(future: F, captured: &dyn Debug) -> F::Output {
    match tokio::time::timeout(HANG_GUARD, future).await {
        Ok(output) => output,
        Err(_) => panic!("hang guard: still pending after {HANG_GUARD:?}; captured {captured:?}"),
    }
}

/// A command for `program` with exactly `environment`: nothing is inherited
/// from the test process, so a host change cannot leak into the child.
#[must_use]
pub fn child(program: &str, environment: &BTreeMap<String, String>) -> Command {
    let mut command = Command::new(program);
    command.env_clear().envs(environment);
    command
}

/// An OS-clock scope guard for tests that advance Tokio time or block native threads.
/// Expiry aborts the test process; it never determines a normal test outcome.
pub struct HangGuard {
    cancel: Option<std::sync::mpsc::Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl HangGuard {
    /// Starts the failure-only OS watchdog.
    ///
    /// # Panics
    /// Panics if the watchdog thread cannot be started.
    #[must_use]
    pub fn new() -> Self {
        let (cancel, cancelled) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            // A paused-clock regression may keep yielding forever; only a hang aborts, never a normal test outcome.
            if matches!(
                cancelled.recv_timeout(HANG_GUARD),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                eprintln!("test scope hung for 1800 seconds");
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
            worker.join().expect("hang guard thread");
        }
    }
}

impl Default for HangGuard {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::sync::mpsc;

    #[test]
    fn virtual_time_advances_only_by_the_waits() {
        let (now, wait) = virtual_time();
        let start = now();
        assert_eq!(wait(Duration::from_secs(3600)), Ok(()));
        assert_eq!(wait(Duration::from_secs(60)), Ok(()));
        assert_eq!(now() - start, Duration::from_secs(3660));
    }

    #[test]
    fn recv_guarded_returns_the_value_sent() {
        let (sender, receiver) = mpsc::channel();
        let worker = std::thread::spawn(move || sender.send(7_u32));
        assert_eq!(recv_guarded(&receiver, &"waiting for the worker"), 7);
        assert_eq!(worker.join().ok(), Some(Ok(())));
    }

    #[test]
    #[should_panic(expected = "every sender dropped before a value arrived; captured \"lines: 2\"")]
    fn recv_guarded_reports_the_captured_state_when_the_sender_drops() {
        let (sender, receiver) = mpsc::channel::<u32>();
        drop(sender);
        recv_guarded(&receiver, &"lines: 2");
    }

    #[test]
    fn child_sees_only_the_declared_environment() {
        let environment = BTreeMap::from([("PATH".to_string(), "/usr/bin".to_string())]);
        let command = child("tool", &environment);
        let envs: Vec<_> = command.get_envs().collect();
        assert_eq!(envs, [(OsStr::new("PATH"), Some(OsStr::new("/usr/bin")))]);
    }

    #[cfg(feature = "tokio")]
    #[tokio::test(start_paused = true)]
    async fn await_guarded_returns_the_output() {
        let output = await_guarded(async { 5_u8 }, &"nothing").await;
        assert_eq!(output, 5);
    }

    #[cfg(feature = "tokio")]
    #[tokio::test(start_paused = true)]
    #[should_panic(expected = "hang guard: still pending after 1800s; captured \"state: idle\"")]
    async fn await_guarded_fails_a_hung_future_at_the_virtual_guard() {
        await_guarded(std::future::pending::<()>(), &"state: idle").await;
    }
}
