//! Dev-only budgets: expiry means a hung test, never an expected operation outcome.
use std::time::Duration;
pub(crate) const HANG_GUARD: Duration = Duration::from_secs(1800);

#[cfg(feature = "test-util")]
pub(crate) fn readers(mut config: crate::SharedReadPoolConfig) -> crate::SharedReadPoolConfig {
    config.pool.request_deadline = HANG_GUARD;
    config.pool.shutdown_join_deadline = HANG_GUARD;
    config
}

#[cfg(feature = "test-util")]
pub(crate) fn assert_join_not_hung(deadline: Duration) {
    assert_ne!(deadline, HANG_GUARD, "SQLite test hung during shutdown");
}

#[cfg(test)]
pub(crate) fn observability() -> std::sync::Arc<dyn crate::SqliteObservability> {
    std::sync::Arc::new(crate::observability::NullSqliteObservability)
}

#[cfg(test)]
pub(crate) use guard::HangGuard;
#[cfg(test)]
mod guard {
    pub(crate) struct HangGuard {
        cancel: Option<std::sync::mpsc::Sender<()>>,
        worker: Option<std::thread::JoinHandle<()>>,
    }
    impl HangGuard {
        pub(crate) fn new() -> Self {
            let (cancel, cancelled) = std::sync::mpsc::channel();
            let worker = std::thread::spawn(move || {
                // A paused-clock regression may keep yielding forever; only a hang aborts, never a normal test outcome.
                if matches!(
                    cancelled.recv_timeout(crate::test_util::HANG_GUARD),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                ) {
                    eprintln!("SQLite operation test hung for 1800 seconds");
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
}
