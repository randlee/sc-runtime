#![cfg(test)]
//! Controlled tests for the storage port.
use crate::CronRow;
#[path = "../tests/common/test_adapter.rs"]
pub(crate) mod adapter_impl;
pub(crate) use adapter_impl::TestAdapter;

/// Failure-only OS backstop, independent of runtime progress and test clocks.
/// Every completion wait, native join and destructor in its scope is bounded.
struct HangGuard {
    cancel: Option<std::sync::mpsc::Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl HangGuard {
    fn new(test: &'static str) -> Self {
        let (cancel, cancelled) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            if matches!(
                cancelled.recv_timeout(crate::ManualClock::HANG_GUARD),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                eprintln!("sc-cron test hung: {test}");
                // A scoped-thread join or blocking destructor cannot be
                // unwound safely by a Tokio timeout. Fail the harness loudly.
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
            worker.join().expect("test watchdog thread");
        }
    }
}
use sc_storage::{
    AtomicStorage, Storage, StorageError, StorageErrorKind, StorageValue, TransactionMode,
    TransactionSpec,
};
use std::sync::Arc;

#[cfg(test)]
mod tests {
    use super::*;

    struct HeldJob {
        entered: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
        dropped: Arc<std::sync::atomic::AtomicBool>,
    }
    struct RunDrop(Arc<std::sync::atomic::AtomicBool>);
    impl Drop for RunDrop {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::Release);
        }
    }
    #[async_trait::async_trait]
    impl crate::Job for HeldJob {
        async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> crate::RunOutcome {
            let _drop = RunDrop(Arc::clone(&self.dropped));
            self.entered
                .lock()
                .unwrap()
                .take()
                .unwrap()
                .send(())
                .unwrap();
            std::future::pending().await
        }
        async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
            crate::StopDecision::Continue
        }
    }

    #[tokio::test]
    async fn shutdown_cutoff_joins_a_run_without_advancing_the_schedule_clock() {
        let _hang_guard =
            HangGuard::new("shutdown_cutoff_joins_a_run_without_advancing_the_schedule_clock");
        let adapter = TestAdapter::default();
        let mut initial = row();
        let at: crate::Timestamp = initial.created_at.parse().unwrap();
        initial.next_run_at = Some(initial.created_at.clone());
        initial.timeout_ms = 86_400_000;
        initial.hook_environment = crate::HookEnvironment::new().encode().unwrap();
        crate::store_core::schedule_from_row(initial.clone()).unwrap();
        adapter
            .rows
            .lock()
            .await
            .push(sc_storage::StorageRow::encode(&initial).unwrap());
        let clock = Arc::new(crate::ManualClock::new(at.as_datetime()));
        let wall = crate::Clock::now(clock.as_ref());
        let monotonic = crate::Clock::monotonic_now(clock.as_ref());
        let scheduler = crate::Scheduler::new(
            Arc::new(crate::CronStorage::new(
                adapter,
                crate::ScheduleLimits::default(),
            )),
            Arc::clone(&clock),
            Arc::new(crate::SeqJitter::default()),
        );
        let (entry, started) = tokio::sync::oneshot::channel();
        let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker = scheduler
            .spawn_worker_cooperative(Arc::new(HeldJob {
                entered: std::sync::Mutex::new(Some(entry)),
                dropped: Arc::clone(&dropped),
            }))
            .unwrap();
        entered(started).await;
        tokio::time::pause();
        let now = tokio::time::Instant::now();
        worker
            .stop_control()
            .request_stop(
                crate::ShutdownBudget::new(
                    (now + std::time::Duration::from_secs(10)).into_std(),
                    (now + std::time::Duration::from_secs(20)).into_std(),
                )
                .unwrap(),
            )
            .unwrap();
        tokio::time::advance(std::time::Duration::from_secs(10)).await;
        worker.join_owned().await.unwrap();
        assert!(dropped.load(std::sync::atomic::Ordering::Acquire));
        assert_eq!(crate::Clock::now(clock.as_ref()), wall);
        assert_eq!(crate::Clock::monotonic_now(clock.as_ref()), monotonic);
        tokio::time::resume();
    }

    struct Noop;
    #[async_trait::async_trait]
    impl crate::Job for Noop {
        async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> crate::RunOutcome {
            crate::RunOutcome::Ok
        }
        async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
            crate::StopDecision::Continue
        }
    }
    fn scheduler() -> crate::Scheduler<crate::CronStorage, crate::SystemClock, crate::SystemJitter>
    {
        crate::Scheduler::new(
            Arc::new(crate::CronStorage::new(
                TestAdapter::default(),
                crate::ScheduleLimits::default(),
            )),
            Arc::new(crate::SystemClock),
            Arc::new(crate::SystemJitter),
        )
        .with_command_capacity(1)
        .unwrap()
    }

    struct BeforeSubmission {
        inner: Arc<crate::CronStorage>,
        release: tokio::sync::watch::Sender<bool>,
    }
    impl crate::async_store::AsyncStore for BeforeSubmission {
        fn cooperative(&self) -> bool {
            true
        }
        fn limits(&self) -> crate::ScheduleLimits {
            self.inner.limits()
        }
        fn execute(
            self: Arc<Self>,
            request: crate::async_store::Request,
            context: Option<crate::StoreOperationContext>,
        ) -> crate::async_store::Reply {
            Box::pin(async move {
                let mut gate = self.release.subscribe();
                if let Some(context) = &context {
                    let mut status = context.state.subscribe();
                    loop {
                        context.check()?;
                        if *gate.borrow() {
                            break;
                        }
                        tokio::select! {
                            _ = gate.changed() => {},
                            _ = status.changed() => {},
                        }
                    }
                } else {
                    gate.wait_for(|released| *released)
                        .await
                        .expect("gate owner");
                }
                crate::async_store::AsyncStore::execute(self.inner.clone(), request, context).await
            })
        }
    }

    fn spawn_admitted<F: std::future::Future + Send + 'static>(
        future: F,
    ) -> (
        tokio::task::JoinHandle<F::Output>,
        tokio::sync::oneshot::Receiver<()>,
    )
    where
        F::Output: Send + 'static,
    {
        let (sender, ready) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            let mut future = Box::pin(future);
            std::future::poll_fn(|cx| match future.as_mut().poll(cx) {
                std::task::Poll::Pending => std::task::Poll::Ready(()),
                std::task::Poll::Ready(_) => panic!("command completed before admission"),
            })
            .await;
            let _ = sender.send(());
            future.await
        });
        (task, ready)
    }

    async fn entered(receiver: tokio::sync::oneshot::Receiver<()>) {
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, receiver)
            .await
            .unwrap()
            .unwrap();
    }

    fn row() -> CronRow {
        CronRow {
            id: 1,
            generation: 1,
            name: "job".into(),
            expr: "* * * * *".into(),
            timeout_ms: 1000,
            jitter_ms: 0,
            payload: "{}".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
            next_run_at: None,
            last_run_at: None,
            last_outcome: None,
            ended_at: None,
            stop_reason: None,
            enabled: 1,
            hook_kind: "rust".into(),
            hook_module: String::new(),
            hook_source: String::new(),
            hook_environment: "{}".into(),
        }
    }

    #[tokio::test]
    async fn producer_error_rolls_back_the_test_transaction() {
        let _hang_guard = HangGuard::new("producer_error_rolls_back_the_test_transaction");
        let store = TestAdapter::default();
        let error = store
            .transaction(
                &TransactionSpec::new("rollback", TransactionMode::ReadWrite),
                |tx| {
                    Box::pin(async move {
                        tx.insert(&row()).await?;
                        Err::<(), _>(StorageError::new(
                            StorageErrorKind::Other,
                            "TEST.REFUSAL",
                            "refused",
                            false,
                            "Retry.",
                        ))
                    })
                },
            )
            .await
            .unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Other);
        assert!(store.read_all().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn held_commit_and_lost_reply_are_distinct_controlled_events() {
        let _hang_guard =
            HangGuard::new("held_commit_and_lost_reply_are_distinct_controlled_events");
        let store = TestAdapter::default();
        let (held, release) = store.hold(1);
        let (lost, release_lost) = store.hold(2);
        let writer = store.clone();
        let task = tokio::spawn(async move { writer.write(&row()).await });
        entered(held).await;
        release.send(()).unwrap();
        entered(lost).await;
        assert_eq!(store.read_all().await.unwrap().len(), 1);
        release_lost.send(()).unwrap();
        assert_eq!(
            task.await.unwrap().unwrap_err().kind(),
            StorageErrorKind::Unavailable
        );
    }

    #[tokio::test]
    async fn injected_lost_result_reports_indeterminate_without_claiming_a_physical_fsync_failure()
    {
        let _hang_guard = HangGuard::new(
            "injected_lost_result_reports_indeterminate_without_claiming_a_physical_fsync_failure",
        );
        let adapter = TestAdapter::default();
        let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let observer = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let controller = Arc::new(crate::operation::Controller::new());
        let context = crate::StoreOperationContext::root(controller.clone()).terminal();
        let (committed, release) = adapter.hold(2);
        let writer = store.clone();
        let task = tokio::spawn(async move {
            let at = crate::Timestamp::from_datetime(chrono::Utc::now());
            writer
                .create_scoped(
                    &crate::NewSchedule {
                        spec: crate::ScheduleSpec::new(
                            "lost-result",
                            "* * * * *",
                            std::time::Duration::from_secs(1),
                            serde_json::json!({}),
                        )
                        .unwrap(),
                        jitter: std::time::Duration::ZERO,
                        next_run_at: at,
                    },
                    at,
                    Some(context),
                )
                .await
        });
        entered(committed).await;
        assert_eq!(observer.list_active().await.unwrap().len(), 1);
        release.send(()).unwrap();
        let crate::CronError::Store(error) = task.await.unwrap().unwrap_err() else {
            panic!("transaction evidence")
        };
        assert_eq!(error.kind(), crate::StoreErrorKind::Indeterminate);
        assert_eq!(
            error.transaction_outcome().unwrap().admission,
            crate::CommitAdmission::Admitted
        );
        assert_eq!(
            error.transaction_outcome().unwrap().persistence,
            crate::PersistenceOutcome::Indeterminate
        );
        assert_eq!(
            controller.cleanup_outcome(),
            error.transaction_outcome().copied()
        );
        assert!(
            store.list_active().await.is_err(),
            "uncertain store is quarantined"
        );
        assert_eq!(observer.list_active().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn confirmed_rollback_after_veto_keeps_the_store_usable() {
        let _hang_guard = HangGuard::new("confirmed_rollback_after_veto_keeps_the_store_usable");
        let mut adapter = TestAdapter::default();
        adapter.confirm_rollback = true;
        let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let controller = Arc::new(crate::operation::Controller::new());
        let context = crate::StoreOperationContext::root(Arc::clone(&controller));
        let (held, release) = adapter.hold(3);
        let writer = store.clone();
        let operation = tokio::spawn(async move {
            let at: crate::Timestamp = "2026-10-19T00:00:00Z".parse().unwrap();
            writer
                .create_scoped(
                    &crate::NewSchedule {
                        spec: crate::ScheduleSpec::new(
                            "vetoed",
                            "* * * * *",
                            std::time::Duration::from_secs(1),
                            serde_json::json!({}),
                        )
                        .unwrap(),
                        jitter: std::time::Duration::ZERO,
                        next_run_at: at,
                    },
                    at,
                    Some(context),
                )
                .await
        });
        entered(held).await;
        let now = std::time::Instant::now();
        controller
            .stop(crate::ShutdownBudget::new(now, now).unwrap())
            .unwrap();
        release.send(()).unwrap();
        let crate::CronError::Store(error) = operation.await.unwrap().unwrap_err() else {
            panic!("typed veto")
        };
        let outcome = error.transaction_outcome().unwrap();
        assert_eq!(outcome.admission, crate::CommitAdmission::Vetoed);
        assert_eq!(outcome.persistence, crate::PersistenceOutcome::RolledBack);
        assert!(store.list_active().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn commit_admission_stop_first_vetoes_and_admission_first_reports_committed_late() {
        let _hang_guard = HangGuard::new(
            "commit_admission_stop_first_vetoes_and_admission_first_reports_committed_late",
        );
        for cleanup in [false, true] {
            for after_admission in [false, true] {
                let adapter = TestAdapter::default();
                let store =
                    crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
                let observer =
                    crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
                let controller = Arc::new(crate::operation::Controller::new());
                let root = crate::StoreOperationContext::root(controller.clone());
                let context = if cleanup { root.terminal() } else { root };
                let (held, release) = adapter.hold(if after_admission { 1 } else { 3 });
                let writer = store.clone();
                let operation = tokio::spawn(async move {
                    let at = crate::Timestamp::from_datetime(chrono::Utc::now());
                    writer
                        .create_scoped(
                            &crate::NewSchedule {
                                spec: crate::ScheduleSpec::new(
                                    "commit-race",
                                    "* * * * *",
                                    std::time::Duration::from_secs(1),
                                    serde_json::json!({}),
                                )
                                .unwrap(),
                                jitter: std::time::Duration::ZERO,
                                next_run_at: at,
                            },
                            at,
                            Some(context),
                        )
                        .await
                });
                entered(held).await;
                let now = std::time::Instant::now();
                controller
                    .stop(crate::ShutdownBudget::new(now, now).unwrap())
                    .unwrap();
                controller
                    .stop(crate::ShutdownBudget::new(now, now).unwrap())
                    .unwrap();
                release.send(()).unwrap();
                let crate::CronError::Store(error) = operation.await.unwrap().unwrap_err() else {
                    panic!("typed transaction failure")
                };
                let outcome = error.transaction_outcome().unwrap();
                if cleanup {
                    assert_eq!(controller.cleanup_outcome(), Some(*outcome));
                }
                assert!(outcome.completed_after_cutoff);
                if after_admission {
                    assert_eq!(outcome.admission, crate::CommitAdmission::Admitted);
                    assert_eq!(outcome.persistence, crate::PersistenceOutcome::Committed);
                    assert_eq!(observer.list_active().await.unwrap().len(), 1);
                } else {
                    assert_eq!(outcome.admission, crate::CommitAdmission::Vetoed);
                    assert_eq!(
                        outcome.persistence,
                        crate::PersistenceOutcome::Indeterminate
                    );
                    assert!(observer.list_active().await.unwrap().is_empty());
                    assert!(
                        store.list_active().await.is_err(),
                        "unconfirmed rollback quarantines the store"
                    );
                }
                let at = crate::Timestamp::from_datetime(chrono::Utc::now());
                observer
                    .create(
                        &crate::NewSchedule {
                            spec: crate::ScheduleSpec::new(
                                "baseline-restored",
                                "* * * * *",
                                std::time::Duration::from_secs(1),
                                serde_json::json!({}),
                            )
                            .unwrap(),
                            jitter: std::time::Duration::ZERO,
                            next_run_at: at,
                        },
                        at,
                    )
                    .await
                    .unwrap();
            }
        }
    }

    #[tokio::test]
    async fn held_update_admission_preserves_generation_and_persistence_outcome() {
        let _hang_guard =
            HangGuard::new("held_update_admission_preserves_generation_and_persistence_outcome");
        for cleanup in [false, true] {
            for after_admission in [false, true] {
                let adapter = TestAdapter::default();
                let store =
                    crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
                let observer =
                    crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
                let at = crate::Timestamp::from_datetime(chrono::Utc::now());
                let row = store
                    .create(
                        &crate::NewSchedule {
                            spec: crate::ScheduleSpec::new(
                                "implicit",
                                "* * * * *",
                                std::time::Duration::from_secs(1),
                                serde_json::json!({}),
                            )
                            .unwrap(),
                            jitter: std::time::Duration::ZERO,
                            next_run_at: at,
                        },
                        at,
                    )
                    .await
                    .unwrap();
                let controller = Arc::new(crate::operation::Controller::new());
                let root = crate::StoreOperationContext::root(controller.clone());
                let context = if cleanup { root.terminal() } else { root };
                let (held, release) = adapter.hold(if after_admission { 1 } else { 3 });
                let writer = store.clone();
                let name = row.spec.name.clone();
                let operation = tokio::spawn(async move {
                    writer
                        .set_enabled_many_scoped(&[(name, false)], Some(context))
                        .await
                });
                entered(held).await;
                let now = std::time::Instant::now();
                controller
                    .stop(crate::ShutdownBudget::new(now, now).unwrap())
                    .unwrap();
                controller
                    .stop(crate::ShutdownBudget::new(now, now).unwrap())
                    .unwrap();
                release.send(()).unwrap();
                let crate::CronError::Store(error) = operation.await.unwrap().unwrap_err() else {
                    panic!("transaction evidence")
                };
                let outcome = error.transaction_outcome().unwrap();
                assert!(outcome.completed_after_cutoff);
                assert_eq!(
                    outcome.admission,
                    if after_admission {
                        crate::CommitAdmission::Admitted
                    } else {
                        crate::CommitAdmission::Vetoed
                    }
                );
                assert_eq!(
                    outcome.persistence,
                    if after_admission {
                        crate::PersistenceOutcome::Committed
                    } else {
                        crate::PersistenceOutcome::Indeterminate
                    }
                );
                let actual = observer.get(row.id).await.unwrap().unwrap();
                assert_eq!(actual.generation, row.generation);
                assert_eq!(actual.enabled, !after_admission);
            }
        }
    }

    #[tokio::test]
    async fn ordinary_thread_stop_notifies_while_adapter_commit_is_held() {
        let _hang_guard =
            HangGuard::new("ordinary_thread_stop_notifies_while_adapter_commit_is_held");
        let control = crate::WorkerStopControl::new().unwrap();
        let context = control.operation_context();
        let controller = context.state.clone();
        let timer = controller.clone();
        let adapter = TestAdapter::default();
        let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let (held, release) = adapter.hold(1);
        let guard = controller.register(false, None, true).unwrap();
        let operation = tokio::spawn(async move {
            let future = async move {
                let at = crate::Timestamp::from_datetime(chrono::Utc::now());
                store
                    .create_scoped(
                        &crate::NewSchedule {
                            spec: crate::ScheduleSpec::new(
                                "held-commit",
                                "* * * * *",
                                std::time::Duration::from_secs(1),
                                serde_json::json!({}),
                            )
                            .unwrap(),
                            jitter: std::time::Duration::ZERO,
                            next_run_at: at,
                        },
                        at,
                        Some(context),
                    )
                    .await
            };
            controller.run(guard, future).await
        });
        entered(held).await;
        let mut status = control.subscribe_status();
        let grace = std::time::Instant::now() + crate::ManualClock::HANG_GUARD;
        let cleanup = grace + crate::ManualClock::HANG_GUARD;
        let other = control.clone();
        std::thread::spawn(move || {
            other.request_stop(crate::ShutdownBudget::new(grace, cleanup).unwrap())
        })
        .join()
        .unwrap()
        .unwrap();
        let observed = tokio::time::timeout(crate::ManualClock::HANG_GUARD, async {
            timer.timer_armed.notified().await;
            assert_eq!(*status.borrow(), crate::ShutdownStatus::Draining);
            timer.expire_at(grace);
            status
                .wait_for(|s| *s == crate::ShutdownStatus::DeadlineExceeded)
                .await
                .map(|_| ())
        })
        .await;
        let other = control.clone();
        let shortened = std::thread::spawn(move || {
            other.request_stop(
                crate::ShutdownBudget::new(
                    std::time::Instant::now() + std::time::Duration::from_secs(2),
                    cleanup + std::time::Duration::from_secs(3),
                )
                .unwrap(),
            )
        })
        .join();
        let _ = release.send(());
        let result = operation.await.unwrap();
        observed.unwrap().unwrap();
        shortened.unwrap().unwrap();
        assert!(result.is_err());
        assert_eq!(
            control
                .operation_context()
                .state
                .budget()
                .unwrap()
                .cleanup(),
            cleanup
        );
    }

    #[tokio::test]
    async fn every_store_path_observes_shortening_before_adapter_call() {
        let _hang_guard =
            HangGuard::new("every_store_path_observes_shortening_before_adapter_call");
        for operation in 0..12 {
            let adapter = TestAdapter::default();
            let store = crate::CronStorage::new(adapter, crate::ScheduleLimits::default());
            let at = crate::Timestamp::from_datetime(chrono::Utc::now());
            let spec = |name| {
                crate::ScheduleSpec::new(
                    name,
                    "* * * * *",
                    std::time::Duration::from_secs(1),
                    serde_json::json!({}),
                )
                .unwrap()
            };
            let row = store
                .create(
                    &crate::NewSchedule {
                        spec: spec("existing"),
                        jitter: std::time::Duration::ZERO,
                        next_run_at: at,
                    },
                    at,
                )
                .await
                .unwrap();
            let controller = Arc::new(crate::operation::Controller::new());
            let context = crate::StoreOperationContext::root(controller.clone());
            let (reached, held) = tokio::sync::oneshot::channel();
            let (release, wait) = tokio::sync::oneshot::channel();
            let writer = store.clone();
            let original = row.clone();
            let task = tokio::spawn(async move {
                reached.send(()).unwrap();
                wait.await.unwrap();
                let flags = [(original.spec.name.clone(), false)];
                use crate::storage::Change;
                match operation {
                    0 => writer
                        .get_scoped(original.id, Some(&context))
                        .await
                        .map(|_| ()),
                    1 => writer.list_active_scoped(Some(&context)).await.map(|_| ()),
                    2 => writer
                        .query_scoped(&crate::ScheduleQuery::default(), Some(&context))
                        .await
                        .map(|_| ()),
                    3 => writer
                        .change(
                            original.id,
                            original.generation,
                            Change::Record(at, crate::RunOutcome::Ok),
                            Some(context),
                        )
                        .await
                        .map(|_| ()),
                    4 => writer
                        .change(
                            original.id,
                            original.generation,
                            Change::Next(at),
                            Some(context),
                        )
                        .await
                        .map(|_| ()),
                    5 => writer
                        .change(
                            original.id,
                            original.generation,
                            Change::Stop(at, "stop".into()),
                            Some(context),
                        )
                        .await
                        .map(|_| ()),
                    6 | 8 => writer
                        .set_enabled_many_scoped(&flags, Some(context))
                        .await
                        .map(|_| ()),
                    7 => writer
                        .change(
                            original.id,
                            original.generation,
                            Change::Disable(at, "disable".into()),
                            Some(context),
                        )
                        .await
                        .map(|_| ()),
                    9 => writer
                        .replace_scoped(
                            &crate::NewSchedule {
                                spec: spec("replacement"),
                                jitter: std::time::Duration::ZERO,
                                next_run_at: at,
                            },
                            true,
                            at,
                            &flags,
                            Some(context),
                        )
                        .await
                        .map(|_| ()),
                    10 | 11 => writer
                        .create_scoped(
                            &crate::NewSchedule {
                                spec: spec(if operation == 10 { "new" } else { "existing" }),
                                jitter: std::time::Duration::ZERO,
                                next_run_at: at,
                            },
                            at,
                            Some(context),
                        )
                        .await
                        .map(|_| ()),
                    _ => unreachable!(),
                }
            });
            entered(held).await;
            let now = std::time::Instant::now();
            controller
                .stop(crate::ShutdownBudget::new(now, now).unwrap())
                .unwrap();
            release.send(()).unwrap();
            let error = task.await.unwrap().unwrap_err();
            assert!(
                matches!(error, crate::CronError::Store(ref e) if e.kind() == crate::StoreErrorKind::DeadlineExceeded),
                "path {operation}: {error}"
            );
            assert_eq!(store.get(row.id).await.unwrap().unwrap().last_outcome, None);
            assert_eq!(store.list_active().await.unwrap().len(), 1);
        }
    }

    #[tokio::test]
    async fn cooperative_errors_preserve_private_causes_and_reasoned_recovery() {
        let _hang_guard =
            HangGuard::new("cooperative_errors_preserve_private_causes_and_reasoned_recovery");
        use std::error::Error;
        let adapter = TestAdapter::default();
        let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let (held, release) = adapter.hold(5);
        let read = tokio::spawn(async move { store.list_active().await });
        entered(held).await;
        release.send(()).unwrap();
        let error = read.await.unwrap().unwrap_err();
        assert!(!format!("{error:?} {error}").contains("PRIVATE_CAUSE_CANARY"));
        let mut cause = error.source().unwrap();
        while let Some(next) = cause.source() {
            cause = next;
        }
        assert_eq!(cause.to_string(), "PRIVATE_CAUSE_CANARY");

        for lost_reply in [false, true] {
            let adapter = TestAdapter::default();
            let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
            let control = crate::WorkerStopControl::new().unwrap();
            let context = control.operation_context();
            let (committed, release) = adapter.hold(if lost_reply { 2 } else { 4 });
            let task = tokio::spawn(async move {
                let at = crate::Timestamp::from_datetime(chrono::Utc::now());
                store
                    .create_scoped(
                        &crate::NewSchedule {
                            spec: crate::ScheduleSpec::new(
                                "source",
                                "* * * * *",
                                std::time::Duration::from_secs(1),
                                serde_json::json!({}),
                            )
                            .unwrap(),
                            jitter: std::time::Duration::ZERO,
                            next_run_at: at,
                        },
                        at,
                        Some(context),
                    )
                    .await
            });
            entered(committed).await;
            let now = std::time::Instant::now();
            control
                .request_stop(crate::ShutdownBudget::new(now, now).unwrap())
                .unwrap();
            control.cancel_now();
            release.send(()).unwrap();
            let error = task.await.unwrap().unwrap_err();
            let crate::CronError::Store(store_error) = &error else {
                panic!("expected store error")
            };
            let outcome = store_error.transaction_outcome().unwrap();
            if lost_reply {
                assert_eq!(store_error.kind(), crate::StoreErrorKind::Indeterminate);
                assert_eq!(
                    outcome.persistence,
                    crate::PersistenceOutcome::Indeterminate
                );
                assert!(!format!("{error:?} {error}").contains("CANCELLED_PROVIDER_CAUSE_CANARY"));
                let mut cause = error.source().unwrap();
                while let Some(next) = cause.source() {
                    cause = next;
                }
                assert_eq!(cause.to_string(), "CANCELLED_PROVIDER_CAUSE_CANARY");
            } else {
                assert_eq!(store_error.kind(), crate::StoreErrorKind::DeadlineExceeded);
                assert_eq!(outcome.persistence, crate::PersistenceOutcome::Committed);
                assert!(outcome.completed_after_cutoff);
            }
        }

        use crate::error::StoreErrorReason;
        for (reason, kind, context, recovery) in [
            (
                StoreErrorReason::CommandCapacityExhausted,
                crate::StoreErrorKind::CapacityExhausted,
                "command_capacity_exhausted",
                "wait for owned work to finish before submitting a new command; do not replay admitted mutations",
            ),
            (
                StoreErrorReason::Stopping,
                crate::StoreErrorKind::Unavailable,
                "operation_stopping",
                "use a new lifecycle after the current owner physically joins; do not replay admitted mutations",
            ),
            (
                StoreErrorReason::ContextUnsupported,
                crate::StoreErrorKind::Unavailable,
                "operation_context_unsupported",
                "use the caller-owned legacy path or a provider implementing the cooperative contract",
            ),
        ] {
            let error = crate::StoreError::for_reason(kind, reason);
            assert_eq!(error.kind(), kind);
            assert_eq!(error.context(), context);
            assert_eq!(error.recovery(), recovery);
        }
    }

    async fn assert_cancelled_read_preserves_provider_failure(operation: u8, expired: bool) {
        use std::error::Error;
        let adapter = TestAdapter::default();
        let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let control = crate::WorkerStopControl::new().unwrap();
        let context = control.operation_context();
        let (held, release) = adapter.hold(5);
        let task = tokio::spawn(async move {
            match operation {
                0 => store
                    .get_scoped(crate::ScheduleId::new(1), Some(&context))
                    .await
                    .map(|_| ()),
                1 => store.list_active_scoped(Some(&context)).await.map(|_| ()),
                2 => store
                    .query_scoped(&crate::ScheduleQuery::default(), Some(&context))
                    .await
                    .map(|_| ()),
                _ => unreachable!(),
            }
        });
        entered(held).await;
        if expired {
            let now = std::time::Instant::now();
            control
                .request_stop(crate::ShutdownBudget::new(now, now).unwrap())
                .unwrap();
        } else {
            control.cancel_now();
        }
        release.send(()).unwrap();
        let error = task.await.unwrap().unwrap_err();
        let crate::CronError::Store(ref store_error) = error else {
            panic!("expected store error")
        };
        let expected = if expired {
            crate::StoreErrorKind::DeadlineExceeded
        } else {
            crate::StoreErrorKind::Cancelled
        };
        assert_eq!(store_error.kind(), expected);
        let mut source = error.source();
        let mut found = false;
        while let Some(error) = source {
            found |= error
                .downcast_ref::<StorageError>()
                .is_some_and(|e| e.code() == "TEST.READ");
            source = error.source();
        }
        assert!(found, "original storage failure must survive cancellation");
    }

    #[tokio::test]
    async fn cancelled_get_preserves_the_provider_failure() {
        let _hang_guard = HangGuard::new("cancelled_get_preserves_the_provider_failure");
        assert_cancelled_read_preserves_provider_failure(0, false).await;
    }
    #[tokio::test]
    async fn cancelled_list_preserves_the_provider_failure() {
        let _hang_guard = HangGuard::new("cancelled_list_preserves_the_provider_failure");
        assert_cancelled_read_preserves_provider_failure(1, false).await;
    }
    #[tokio::test]
    async fn cancelled_query_preserves_the_provider_failure() {
        let _hang_guard = HangGuard::new("cancelled_query_preserves_the_provider_failure");
        assert_cancelled_read_preserves_provider_failure(2, false).await;
    }
    #[tokio::test]
    async fn expired_get_preserves_the_provider_failure() {
        let _hang_guard = HangGuard::new("expired_get_preserves_the_provider_failure");
        assert_cancelled_read_preserves_provider_failure(0, true).await;
    }
    #[tokio::test]
    async fn expired_list_preserves_the_provider_failure() {
        let _hang_guard = HangGuard::new("expired_list_preserves_the_provider_failure");
        assert_cancelled_read_preserves_provider_failure(1, true).await;
    }
    #[tokio::test]
    async fn expired_query_preserves_the_provider_failure() {
        let _hang_guard = HangGuard::new("expired_query_preserves_the_provider_failure");
        assert_cancelled_read_preserves_provider_failure(2, true).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn generation_fenced_terminal_cleanup_has_independent_admission_while_command_intake_is_full()
     {
        let _hang_guard = HangGuard::new(
            "generation_fenced_terminal_cleanup_has_independent_admission_while_command_intake_is_full",
        );
        struct GateJob {
            entered: tokio::sync::Notify,
            release: tokio::sync::Notify,
        }
        #[async_trait::async_trait]
        impl crate::Job for GateJob {
            async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> crate::RunOutcome {
                self.entered.notify_one();
                self.release.notified().await;
                crate::RunOutcome::Ok
            }
            async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
                crate::StopDecision::Continue
            }
        }
        let adapter = TestAdapter::default();
        let clock = Arc::new(crate::ManualClock::new(
            "2026-10-19T00:00:00Z".parse().unwrap(),
        ));
        let scheduler = Arc::new(
            crate::Scheduler::new(
                Arc::new(crate::CronStorage::new(
                    adapter.clone(),
                    crate::ScheduleLimits::default(),
                )),
                clock.clone(),
                Arc::new(crate::SeqJitter::default()),
            )
            .with_command_capacity(1)
            .unwrap(),
        );
        let row = scheduler
            .start_async(
                crate::ScheduleSpec::new(
                    "cleanup",
                    "* * * * *",
                    std::time::Duration::from_secs(1),
                    serde_json::json!({}),
                )
                .unwrap(),
            )
            .await
            .unwrap();
        let job = Arc::new(GateJob {
            entered: tokio::sync::Notify::new(),
            release: tokio::sync::Notify::new(),
        });
        let worker = scheduler.spawn_worker_cooperative(job.clone()).unwrap();
        let control = worker.stop_control();
        let context = control.operation_context();
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, clock.wait_parks_above(0))
            .await
            .unwrap();
        tokio::time::timeout(
            crate::ManualClock::HANG_GUARD,
            clock.advance_settled(chrono::Duration::seconds(60)),
        )
        .await
        .unwrap();
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, job.entered.notified())
            .await
            .unwrap();
        let (held, release) = adapter.hold(1);
        let command = {
            let scheduler = scheduler.clone();
            let context = context.clone();
            tokio::spawn(async move {
                scheduler
                    .query_with_context(crate::ScheduleQuery::default(), context)
                    .await
            })
        };
        entered(held).await;
        let now = std::time::Instant::now();
        control
            .request_stop(
                crate::ShutdownBudget::new(
                    now + crate::ManualClock::HANG_GUARD,
                    now + crate::ManualClock::HANG_GUARD * 2,
                )
                .unwrap(),
            )
            .unwrap();
        job.release.notify_one();
        tokio::time::timeout(
            crate::ManualClock::HANG_GUARD,
            context.state.cleanup_admitted.notified(),
        )
        .await
        .unwrap();
        assert_eq!(
            context.state.counts().1,
            1,
            "cleanup neither consumes nor bypasses public command capacity"
        );
        release.send(()).unwrap();
        command.await.unwrap().unwrap();
        let report = worker.join_owned().await.unwrap();
        assert!(!report.grace_exceeded);
        assert!(!report.cleanup_exceeded);
        assert_eq!(
            report.cleanup.persistence,
            crate::PersistenceOutcome::Committed
        );
        let actual = scheduler.store().get(row.id).await.unwrap().unwrap();
        assert_eq!(actual.generation, row.generation);
        assert_eq!(actual.last_outcome, Some(crate::RunOutcome::Ok));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn uncertain_worker_end_is_reported_once_without_automatic_mutation_replay() {
        let _hang_guard = HangGuard::new(
            "uncertain_worker_end_is_reported_once_without_automatic_mutation_replay",
        );
        type Pair = (
            tokio::sync::oneshot::Receiver<()>,
            tokio::sync::oneshot::Sender<()>,
        );
        struct DeleteJob(
            TestAdapter,
            std::sync::Mutex<Option<tokio::sync::oneshot::Sender<Pair>>>,
        );
        #[async_trait::async_trait]
        impl crate::Job for DeleteJob {
            async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> crate::RunOutcome {
                panic!("delete stop check must prevent tick")
            }
            async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
                if let Some(send) = self.1.lock().unwrap().take() {
                    let _ = send.send(self.0.hold(2));
                }
                crate::StopDecision::Delete("terminal".into())
            }
        }
        struct FailureLog {
            service: sc_observability_types::ServiceName,
            clock: Arc<crate::ManualClock>,
            observed: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<u64>>>,
        }
        impl sc_command::observability::CanonicalLog for FailureLog {
            fn service_name(&self) -> &sc_observability_types::ServiceName {
                &self.service
            }
            fn emit(
                &self,
                event: sc_observability_types::LogEvent,
            ) -> Result<(), sc_observability_types::v2::EventError> {
                if event.action.as_str() == "schedule.stop_failed"
                    && let Some(send) = self.observed.lock().unwrap().take()
                {
                    let _ = send.send(self.clock.parks());
                }
                Ok(())
            }
        }
        let adapter = TestAdapter::default();
        let store = Arc::new(crate::CronStorage::new(
            adapter.clone(),
            crate::ScheduleLimits::default(),
        ));
        let observer = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let clock = Arc::new(crate::ManualClock::new(
            "2026-10-19T00:00:00Z".parse().unwrap(),
        ));
        let (observed, failure) = tokio::sync::oneshot::channel();
        let logger = Arc::new(FailureLog {
            service: sc_observability_types::ServiceName::new("cron-test").unwrap(),
            clock: clock.clone(),
            observed: std::sync::Mutex::new(Some(observed)),
        });
        let scheduler = crate::Scheduler::new_with_logger(
            store.clone(),
            clock.clone(),
            Arc::new(crate::SeqJitter::default()),
            logger,
        );
        let row = scheduler
            .start_async(
                crate::ScheduleSpec::new(
                    "uncertain-end",
                    "* * * * *",
                    std::time::Duration::from_secs(1),
                    serde_json::json!({}),
                )
                .unwrap(),
            )
            .await
            .unwrap();
        let (pair, received) = tokio::sync::oneshot::channel();
        let worker = scheduler
            .spawn_worker_cooperative(Arc::new(DeleteJob(
                adapter.clone(),
                std::sync::Mutex::new(Some(pair)),
            )))
            .unwrap();
        let control = worker.stop_control();
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, clock.wait_parks_above(0))
            .await
            .unwrap();
        tokio::time::timeout(
            crate::ManualClock::HANG_GUARD,
            clock.advance_settled(chrono::Duration::seconds(60)),
        )
        .await
        .unwrap();
        let (committed, release) = tokio::time::timeout(crate::ManualClock::HANG_GUARD, received)
            .await
            .unwrap()
            .unwrap();
        entered(committed).await;
        release.send(()).unwrap();
        let failure_park = tokio::time::timeout(crate::ManualClock::HANG_GUARD, failure)
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(
            crate::ManualClock::HANG_GUARD,
            clock.wait_parks_above(failure_park),
        )
        .await
        .unwrap();
        assert!(store.quarantined.load(std::sync::atomic::Ordering::Acquire));
        tokio::time::timeout(
            crate::ManualClock::HANG_GUARD,
            clock.advance_settled(chrono::Duration::seconds(60)),
        )
        .await
        .unwrap();
        assert_eq!(
            adapter
                .stop_attempts
                .load(std::sync::atomic::Ordering::Acquire),
            1,
            "uncertain end must not be replayed by retry bookkeeping"
        );
        control.cancel_now();
        worker.join_owned().await.unwrap();
        let actual = observer.get(row.id).await.unwrap().unwrap();
        assert_eq!(actual.generation, row.generation);
        assert!(!actual.is_active());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn held_initial_load_and_cancelled_waiters_retain_capacity_until_physical_completion() {
        let _hang_guard = HangGuard::new(
            "held_initial_load_and_cancelled_waiters_retain_capacity_until_physical_completion",
        );
        struct Noop;
        #[async_trait::async_trait]
        impl crate::Job for Noop {
            async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> crate::RunOutcome {
                crate::RunOutcome::Ok
            }
            async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
                crate::StopDecision::Continue
            }
        }
        let adapter = TestAdapter::default();
        let inner = Arc::new(crate::CronStorage::new(
            adapter,
            crate::ScheduleLimits::default(),
        ));
        let (release, _) = tokio::sync::watch::channel(false);
        let fake = Arc::new(BeforeSubmission {
            inner: inner.clone(),
            release: release.clone(),
        });
        let scheduler = Arc::new(
            crate::Scheduler::new(
                fake,
                Arc::new(crate::SystemClock),
                Arc::new(crate::SystemJitter),
            )
            .with_command_capacity(1)
            .unwrap(),
        );
        let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
        let control = worker.stop_control();
        let context = control.operation_context();
        let (admitted, ready) = {
            let scheduler = scheduler.clone();
            let context = context.clone();
            spawn_admitted(async move {
                scheduler
                    .start_with_context(
                        crate::ScheduleSpec::new(
                            "held",
                            "* * * * *",
                            std::time::Duration::from_secs(1),
                            serde_json::json!({}),
                        )
                        .unwrap(),
                        context,
                    )
                    .await
            })
        };
        entered(ready).await;
        let error = scheduler
            .query_with_context(crate::ScheduleQuery::default(), context.clone())
            .await
            .unwrap_err();
        assert!(
            matches!(error, crate::CronError::Store(ref error) if error.context() == "command_capacity_exhausted")
        );
        admitted.abort();
        let _ = admitted.await;
        assert_eq!(
            context.state.counts().1,
            1,
            "dropping transport must retain the root permit"
        );
        let now = std::time::Instant::now();
        control
            .request_stop(
                crate::ShutdownBudget::new(
                    now + crate::ManualClock::HANG_GUARD,
                    now + crate::ManualClock::HANG_GUARD * 2,
                )
                .unwrap(),
            )
            .unwrap();
        control
            .request_stop(
                crate::ShutdownBudget::new(
                    now + crate::ManualClock::HANG_GUARD * 3,
                    now + crate::ManualClock::HANG_GUARD * 4,
                )
                .unwrap(),
            )
            .unwrap();
        let budget = context.state.budget().unwrap();
        assert!(budget.grace() <= std::time::Instant::now());
        assert_eq!(budget.cleanup(), now + crate::ManualClock::HANG_GUARD * 2);
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, context.state.join())
            .await
            .unwrap();
        assert_eq!(context.state.counts(), (0, 0));
        let report = tokio::time::timeout(crate::ManualClock::HANG_GUARD, worker.join_owned())
            .await
            .unwrap()
            .unwrap();
        assert!(report.grace_exceeded);
        release.send_replace(true);
        assert!(inner.list_active().await.unwrap().is_empty());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn full_default64_is_shared_by_handles_and_configuration_latches() {
        let _hang_guard =
            HangGuard::new("full_default64_is_shared_by_handles_and_configuration_latches");
        struct Noop;
        #[async_trait::async_trait]
        impl crate::Job for Noop {
            async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> crate::RunOutcome {
                crate::RunOutcome::Ok
            }
            async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
                crate::StopDecision::Continue
            }
        }
        let inner = Arc::new(crate::CronStorage::new(
            TestAdapter::default(),
            crate::ScheduleLimits::default(),
        ));
        let (release, _) = tokio::sync::watch::channel(false);
        let fake = Arc::new(BeforeSubmission {
            inner: inner.clone(),
            release: release.clone(),
        });
        let scheduler = Arc::new(crate::Scheduler::new(
            fake,
            Arc::new(crate::SystemClock),
            Arc::new(crate::SystemJitter),
        ));
        let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
        let control = worker.stop_control();
        let context = control.operation_context();
        assert!(scheduler.share().with_command_capacity(2).is_err());
        let mut waiters = Vec::new();
        let mut admissions = Vec::new();
        for n in 0..64 {
            let shared = scheduler.share();
            let context = context.clone();
            let (waiter, ready) = spawn_admitted(async move {
                shared
                    .start_with_context(
                        crate::ScheduleSpec::new(
                            &format!("queued-{n}"),
                            "* * * * *",
                            std::time::Duration::from_secs(1),
                            serde_json::json!({}),
                        )
                        .unwrap(),
                        context,
                    )
                    .await
            });
            waiters.push(waiter);
            admissions.push(ready);
        }
        for ready in admissions {
            entered(ready).await;
        }
        let error = scheduler
            .share()
            .query_with_context(crate::ScheduleQuery::default(), context)
            .await
            .unwrap_err();
        assert!(
            matches!(error, crate::CronError::Store(ref error) if error.context() == "command_capacity_exhausted")
        );
        control.cancel_now();
        for waiter in waiters {
            assert!(
                tokio::time::timeout(crate::ManualClock::HANG_GUARD, waiter)
                    .await
                    .unwrap()
                    .unwrap()
                    .is_err()
            );
        }
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, worker.join_owned())
            .await
            .unwrap()
            .unwrap();
        release.send_replace(true);
        assert!(inner.list_active().await.unwrap().is_empty());
        for capacity in [0, 65537] {
            let fake = Arc::new(BeforeSubmission {
                inner: inner.clone(),
                release: release.clone(),
            });
            assert!(
                crate::Scheduler::new(
                    fake,
                    Arc::new(crate::SystemClock),
                    Arc::new(crate::SystemJitter)
                )
                .with_command_capacity(capacity)
                .is_err()
            );
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_grace_expiry_is_published_without_join_or_releasing_adapter() {
        let _hang_guard =
            HangGuard::new("real_grace_expiry_is_published_without_join_or_releasing_adapter");
        struct Noop;
        #[async_trait::async_trait]
        impl crate::Job for Noop {
            async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> crate::RunOutcome {
                crate::RunOutcome::Ok
            }
            async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
                crate::StopDecision::Continue
            }
        }
        let inner = Arc::new(crate::CronStorage::new(
            TestAdapter::default(),
            crate::ScheduleLimits::default(),
        ));
        let (release, _) = tokio::sync::watch::channel(false);
        let fake = Arc::new(BeforeSubmission { inner, release });
        let scheduler = crate::Scheduler::new(
            fake,
            Arc::new(crate::SystemClock),
            Arc::new(crate::SystemJitter),
        )
        .with_command_capacity(2)
        .unwrap();
        let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
        let control = worker.stop_control();
        let mut status = control.subscribe_status();
        let context = control.operation_context();
        tokio::time::timeout(
            crate::ManualClock::HANG_GUARD,
            context.state.ordinary_admitted.notified(),
        )
        .await
        .unwrap();
        let now = std::time::Instant::now();
        control
            .request_stop(crate::ShutdownBudget::new(now, now).unwrap())
            .unwrap();
        tokio::time::timeout(
            crate::ManualClock::HANG_GUARD,
            status.wait_for(|status| *status == crate::ShutdownStatus::DeadlineExceeded),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(*status.borrow(), crate::ShutdownStatus::DeadlineExceeded);
        assert!(control.operation_context().check().is_err());
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, worker.join_owned())
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn corrupt_row_callbacks_can_reenter_after_query_guards_drop() {
        let _hang_guard =
            HangGuard::new("corrupt_row_callbacks_can_reenter_after_query_guards_drop");
        struct ReentrantReceiver {
            service: sc_observability_types::ServiceName,
            store: std::sync::Mutex<std::sync::Weak<crate::CronStorage>>,
            callbacks: std::sync::atomic::AtomicUsize,
        }
        impl ReentrantReceiver {
            fn reenter(&self) {
                let store = self.store.lock().unwrap().upgrade().unwrap();
                let (send, receive) = std::sync::mpsc::channel();
                let task = std::thread::spawn(move || {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap();
                    let listed = runtime.block_on(store.list_active()).unwrap();
                    send.send(listed).unwrap();
                });
                let listed = receive
                    .recv_timeout(crate::ManualClock::HANG_GUARD)
                    .expect("callback must be able to reenter");
                task.join().unwrap();
                assert_eq!(listed.len(), 1);
                assert_eq!(listed[0].spec.name.as_str(), "good");
                self.callbacks
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
        impl sc_command::observability::CanonicalLog for ReentrantReceiver {
            fn service_name(&self) -> &sc_observability_types::ServiceName {
                self.reenter();
                &self.service
            }
            fn emit(
                &self,
                _: sc_observability_types::LogEvent,
            ) -> Result<(), sc_observability_types::v2::EventError> {
                self.reenter();
                Ok(())
            }
        }
        let adapter = TestAdapter::default();
        let receiver = Arc::new(ReentrantReceiver {
            service: sc_observability_types::ServiceName::new("reentrant-test").unwrap(),
            store: std::sync::Mutex::new(std::sync::Weak::new()),
            callbacks: std::sync::atomic::AtomicUsize::new(0),
        });
        let store = Arc::new(crate::CronStorage::new(
            adapter.clone(),
            crate::ScheduleLimits::default(),
        ));
        store.attach_logger(receiver.clone());
        let at = crate::Timestamp::from_datetime(chrono::Utc::now());
        for name in ["bad", "good"] {
            store
                .create(
                    &crate::NewSchedule {
                        spec: crate::ScheduleSpec::new(
                            name,
                            "* * * * *",
                            std::time::Duration::from_secs(1),
                            serde_json::json!({}),
                        )
                        .unwrap(),
                        jitter: std::time::Duration::ZERO,
                        next_run_at: at,
                    },
                    at,
                )
                .await
                .unwrap();
        }
        {
            let mut rows = adapter.rows.lock().await;
            let bad = rows
                .iter_mut()
                .find(|row| row[2] == StorageValue::Text("bad".into()))
                .unwrap();
            bad[6] = StorageValue::Text("not json".into());
        }
        *receiver.store.lock().unwrap() = Arc::downgrade(&store);
        for _ in 0..2 {
            let listed = store.list_active().await.unwrap();
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].spec.name.as_str(), "good");
        }
        assert_eq!(
            receiver
                .callbacks
                .load(std::sync::atomic::Ordering::Relaxed),
            2
        );
    }

    #[tokio::test]
    async fn assertion_unwind_releases_and_joins_ignored_cancellation_fixture() {
        let _hang_guard =
            HangGuard::new("assertion_unwind_releases_and_joins_ignored_cancellation_fixture");
        struct Physical {
            release: Option<tokio::sync::oneshot::Sender<()>>,
            thread: Option<std::thread::JoinHandle<()>>,
        }
        impl Drop for Physical {
            fn drop(&mut self) {
                if let Some(release) = self.release.take() {
                    let _ = release.send(());
                }
                if let Some(thread) = self.thread.take() {
                    thread.join().unwrap();
                }
            }
        }
        let adapter = TestAdapter::default();
        let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let (held, release) = adapter.hold(0);
        let (done, finished) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(store.list_active()).unwrap();
            done.send(()).unwrap();
        });
        let physical = Physical {
            release: Some(release),
            thread: Some(thread),
        };
        entered(held).await;
        let control = crate::WorkerStopControl::new().unwrap();
        control.cancel_now();
        assert!(matches!(
            finished.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
        let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _physical = physical;
            panic!("injected assertion after adapter readiness");
        }));
        assert!(failure.is_err());
        finished
            .recv_timeout(crate::ManualClock::HANG_GUARD)
            .unwrap();
    }

    #[tokio::test]
    async fn held_adapter_read_observes_cutoff_and_store_recovers() {
        let _hang_guard = HangGuard::new("held_adapter_read_observes_cutoff_and_store_recovers");
        let adapter = TestAdapter::default();
        let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let at = crate::Timestamp::from_datetime(chrono::Utc::now());
        store
            .create(
                &crate::NewSchedule {
                    spec: crate::ScheduleSpec::new(
                        "existing",
                        "* * * * *",
                        std::time::Duration::from_secs(1),
                        serde_json::json!({}),
                    )
                    .unwrap(),
                    jitter: std::time::Duration::ZERO,
                    next_run_at: at,
                },
                at,
            )
            .await
            .unwrap();
        let controller = Arc::new(crate::operation::Controller::new());
        let context = crate::StoreOperationContext::root(controller.clone());
        let (held, release) = adapter.hold(6);
        let reader = store.clone();
        let task = tokio::spawn(async move { reader.list_active_scoped(Some(&context)).await });
        entered(held).await;
        let now = std::time::Instant::now();
        controller
            .stop(crate::ShutdownBudget::new(now, now).unwrap())
            .unwrap();
        release.send(()).unwrap();
        let error = task.await.unwrap().unwrap_err();
        assert!(
            matches!(error, crate::CronError::Store(ref error) if error.kind() == crate::StoreErrorKind::DeadlineExceeded)
        );
        assert!(
            store
                .set_enabled(&crate::ScheduleName::new("existing").unwrap(), true)
                .await
                .unwrap()
        );
        assert_eq!(store.list_active().await.unwrap().len(), 1);
    }

    #[test]
    fn queued_closures_keep_permits_and_recheck_scope_before_first_physical_store_call() {
        let _hang_guard = HangGuard::new(
            "queued_closures_keep_permits_and_recheck_scope_before_first_physical_store_call",
        );
        struct QueuedStore(std::sync::atomic::AtomicUsize);
        impl crate::ScheduleStore for QueuedStore {
            fn operation_support(&self) -> crate::StoreOperationSupport {
                crate::StoreOperationSupport::Cooperative
            }
            fn with_operation_context<T>(
                &self,
                context: &crate::StoreOperationContext,
                operation: impl FnOnce(&Self) -> Result<T, crate::CronError>,
            ) -> Result<T, crate::CronError> {
                context.check()?;
                operation(self)
            }
            fn create(
                &self,
                _: &crate::NewSchedule,
                _: crate::Timestamp,
            ) -> Result<crate::Schedule, crate::CronError> {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Err(crate::CronError::InvalidSpec("unexpected create".into()))
            }
            fn get(
                &self,
                _: crate::ScheduleId,
            ) -> Result<Option<crate::Schedule>, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn list_active(&self) -> Result<Vec<crate::Schedule>, crate::CronError> {
                Ok(vec![])
            }
            fn record_run(
                &self,
                _: crate::ScheduleId,
                _: crate::Generation,
                _: crate::Timestamp,
                _: &crate::RunOutcome,
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn set_next(
                &self,
                _: crate::ScheduleId,
                _: crate::Generation,
                _: crate::Timestamp,
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn stop(
                &self,
                _: crate::ScheduleId,
                _: crate::Generation,
                _: crate::Timestamp,
                _: &str,
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn set_enabled(
                &self,
                _: &crate::ScheduleName,
                _: bool,
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn disable(
                &self,
                _: crate::ScheduleId,
                _: crate::Generation,
                _: crate::Timestamp,
                _: &str,
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn set_enabled_many(
                &self,
                _: &[(crate::ScheduleName, bool)],
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn replace_and_set_enabled(
                &self,
                _: &crate::NewSchedule,
                _: bool,
                _: crate::Timestamp,
                _: &[(crate::ScheduleName, bool)],
            ) -> Result<Option<crate::Schedule>, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
        }
        use crate::ScheduleStore;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(1)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let scheduler = Arc::new(crate::Scheduler::new(Arc::new(QueuedStore(std::sync::atomic::AtomicUsize::new(0))), Arc::new(crate::SystemClock), Arc::new(crate::SystemJitter)).with_command_capacity(1).unwrap());
            let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
            let control = worker.stop_control();
            let context = control.operation_context();
            let release = context.state.hold_executor();
            let (command, admitted) = { let scheduler = scheduler.clone(); let context = context.clone(); spawn_admitted(async move {
                let spec = crate::ScheduleSpec::new("never-submitted", "* * * * *", std::time::Duration::from_secs(1), serde_json::json!({})).unwrap();
                scheduler.start_with_context(spec, context).await
            }) };
            entered(admitted).await;
            let error = scheduler.query_with_context(crate::ScheduleQuery::default(), context.clone()).await.unwrap_err();
            assert!(matches!(error, crate::CronError::Store(ref error) if error.context() == "command_capacity_exhausted"));
            command.abort(); let _ = command.await;
            control.cancel_now();
            assert_eq!(context.state.counts().1, 1, "queued physical work still owns its permit after waiter cancellation");
            release.send(true).unwrap();
            worker.join_owned().await.unwrap();
            assert_eq!(context.state.counts(), (0, 0));
            assert!(scheduler.store().list_active().unwrap().is_empty());
            assert_eq!(scheduler.store().0.load(std::sync::atomic::Ordering::SeqCst), 0, "cancelled scope never called create");
        });
    }

    #[test]
    fn physical_permit_survives_shutdown_of_its_async_runtime() {
        let _hang_guard = HangGuard::new("physical_permit_survives_shutdown_of_its_async_runtime");
        struct Release(Option<std::sync::mpsc::Sender<()>>);
        impl Drop for Release {
            fn drop(&mut self) {
                if let Some(send) = self.0.take() {
                    let _ = send.send(());
                }
            }
        }
        struct BlockingStore {
            entered: std::sync::mpsc::Sender<()>,
            wait: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
        }
        impl crate::ScheduleStore for BlockingStore {
            fn create(
                &self,
                _: &crate::NewSchedule,
                _: crate::Timestamp,
            ) -> Result<crate::Schedule, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn get(
                &self,
                _: crate::ScheduleId,
            ) -> Result<Option<crate::Schedule>, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn list_active(&self) -> Result<Vec<crate::Schedule>, crate::CronError> {
                self.entered.send(()).unwrap();
                let _ = self.wait.lock().unwrap().recv();
                Ok(vec![])
            }
            fn record_run(
                &self,
                _: crate::ScheduleId,
                _: crate::Generation,
                _: crate::Timestamp,
                _: &crate::RunOutcome,
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn set_next(
                &self,
                _: crate::ScheduleId,
                _: crate::Generation,
                _: crate::Timestamp,
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn stop(
                &self,
                _: crate::ScheduleId,
                _: crate::Generation,
                _: crate::Timestamp,
                _: &str,
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn set_enabled(
                &self,
                _: &crate::ScheduleName,
                _: bool,
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn disable(
                &self,
                _: crate::ScheduleId,
                _: crate::Generation,
                _: crate::Timestamp,
                _: &str,
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn set_enabled_many(
                &self,
                _: &[(crate::ScheduleName, bool)],
            ) -> Result<bool, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
            fn replace_and_set_enabled(
                &self,
                _: &crate::NewSchedule,
                _: bool,
                _: crate::Timestamp,
                _: &[(crate::ScheduleName, bool)],
            ) -> Result<Option<crate::Schedule>, crate::CronError> {
                Err(crate::CronError::InvalidSpec("unused".into()))
            }
        }
        let (stopped, worker_stopped) = std::sync::mpsc::channel();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .on_thread_stop(move || {
                let _ = stopped.send(());
            })
            .enable_all()
            .build()
            .unwrap();
        let controller = Arc::new(crate::operation::Controller::new());
        let guard = controller.register(false, None, true).unwrap();
        let (entered, ready) = std::sync::mpsc::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let mut release = Release(Some(release));
        let owner = controller.clone();
        let store = Arc::new(BlockingStore {
            entered,
            wait: std::sync::Mutex::new(wait),
        });
        let _task = runtime.spawn(async move {
            owner
                .run(guard, async move {
                    crate::async_store::AsyncStore::execute(
                        store,
                        crate::async_store::Request::List,
                        None,
                    )
                    .await
                    .map(|_| ())
                })
                .await
        });
        ready.recv_timeout(crate::ManualClock::HANG_GUARD).unwrap();
        runtime.shutdown_background();
        worker_stopped
            .recv_timeout(crate::ManualClock::HANG_GUARD)
            .unwrap();
        assert_eq!(controller.counts(), (1, 1));
        let next = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        next.block_on(async {
            assert!(
                tokio::time::timeout(std::time::Duration::ZERO, controller.join())
                    .await
                    .is_err()
            );
            release.0.take().unwrap().send(()).unwrap();
            tokio::time::timeout(crate::ManualClock::HANG_GUARD, controller.join())
                .await
                .unwrap();
            assert_eq!(controller.counts(), (0, 0));
        });
    }

    #[tokio::test]
    async fn dropped_waiter_keeps_async_transaction_owned_until_completion() {
        let _hang_guard =
            HangGuard::new("dropped_waiter_keeps_async_transaction_owned_until_completion");
        let adapter = TestAdapter::default();
        let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let observer = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let controller = Arc::new(crate::operation::Controller::new());
        let context = crate::StoreOperationContext::root(controller.clone());
        let guard = controller.register(false, None, true).unwrap();
        let (held, release) = adapter.hold(1);
        let owner = controller.clone();
        let waiter = tokio::spawn(async move {
            owner
                .run(guard, async move {
                    let at = crate::Timestamp::from_datetime(chrono::Utc::now());
                    store
                        .create_scoped(
                            &crate::NewSchedule {
                                spec: crate::ScheduleSpec::new(
                                    "owned",
                                    "* * * * *",
                                    std::time::Duration::from_secs(1),
                                    serde_json::json!({}),
                                )
                                .unwrap(),
                                jitter: std::time::Duration::ZERO,
                                next_run_at: at,
                            },
                            at,
                            Some(context),
                        )
                        .await
                })
                .await
        });
        entered(held).await;
        waiter.abort();
        let _ = waiter.await;
        assert_eq!(controller.counts(), (1, 1));
        assert!(
            tokio::time::timeout(std::time::Duration::ZERO, controller.join())
                .await
                .is_err()
        );
        release.send(()).unwrap();
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, controller.join())
            .await
            .unwrap();
        assert_eq!(controller.counts(), (0, 0));
        assert_eq!(observer.list_active().await.unwrap().len(), 1);
    }

    #[test]
    fn destroyed_runtime_keeps_async_owner_until_persistence_completes() {
        let _hang_guard =
            HangGuard::new("destroyed_runtime_keeps_async_owner_until_persistence_completes");
        let (stopped, worker_stopped) = std::sync::mpsc::channel();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .on_thread_stop(move || {
                let _ = stopped.send(());
            })
            .enable_all()
            .build()
            .unwrap();
        let adapter = TestAdapter::default();
        let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let controller = Arc::new(crate::operation::Controller::new());
        let context = crate::StoreOperationContext::root(controller.clone());
        let guard = controller.register(false, None, true).unwrap();
        let (held, release) = adapter.hold(1);
        let writer = store.clone();
        let mut waiter = Box::pin(controller.run(guard, async move {
            let at = crate::Timestamp::from_datetime(chrono::Utc::now());
            writer
                .create_scoped(
                    &crate::NewSchedule {
                        spec: crate::ScheduleSpec::new(
                            "runtime-gone",
                            "* * * * *",
                            std::time::Duration::from_secs(1),
                            serde_json::json!({}),
                        )
                        .unwrap(),
                        jitter: std::time::Duration::ZERO,
                        next_run_at: at,
                    },
                    at,
                    Some(context),
                )
                .await
        }));
        {
            let _entered = runtime.enter();
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            assert!(std::future::Future::poll(waiter.as_mut(), &mut cx).is_pending());
        }
        runtime.block_on(async { entered(held).await });
        assert_eq!(controller.counts(), (1, 1));
        let writes = adapter.writes.load(std::sync::atomic::Ordering::Acquire);
        runtime.shutdown_background();
        worker_stopped
            .recv_timeout(crate::ManualClock::HANG_GUARD)
            .unwrap();
        assert_eq!(controller.counts(), (1, 1));
        release.send(()).unwrap();
        let next = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        next.block_on(async {
            let row = tokio::time::timeout(crate::ManualClock::HANG_GUARD, waiter)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(row.spec.name.as_str(), "runtime-gone");
            tokio::time::timeout(crate::ManualClock::HANG_GUARD, controller.join())
                .await
                .unwrap();
            assert_eq!(controller.counts(), (0, 0));
            assert_eq!(store.list_active().await.unwrap().len(), 1);
        });
        assert_eq!(
            adapter.writes.load(std::sync::atomic::Ordering::Acquire),
            writes
        );
    }

    #[tokio::test]
    async fn cancellation_before_submission_does_not_quarantine_the_store() {
        let _hang_guard =
            HangGuard::new("cancellation_before_submission_does_not_quarantine_the_store");
        let adapter = TestAdapter::default();
        let store = crate::CronStorage::new(adapter.clone(), crate::ScheduleLimits::default());
        let controller = Arc::new(crate::operation::Controller::new());
        let context = crate::StoreOperationContext::root(controller.clone());
        let at = crate::Timestamp::from_datetime(chrono::Utc::now());
        let pending = crate::NewSchedule {
            spec: crate::ScheduleSpec::new(
                "dropped",
                "* * * * *",
                std::time::Duration::from_secs(1),
                serde_json::json!({}),
            )
            .unwrap(),
            jitter: std::time::Duration::ZERO,
            next_run_at: at,
        };
        drop(store.create_scoped(&pending, at, Some(context.clone())));
        assert!(!store.quarantined.load(std::sync::atomic::Ordering::Acquire));
        controller.cancel();
        assert!(
            store
                .create_scoped(
                    &crate::NewSchedule {
                        spec: crate::ScheduleSpec::new(
                            "refused",
                            "* * * * *",
                            std::time::Duration::from_secs(1),
                            serde_json::json!({})
                        )
                        .unwrap(),
                        jitter: std::time::Duration::ZERO,
                        next_run_at: at,
                    },
                    at,
                    Some(context)
                )
                .await
                .is_err()
        );
        assert!(!store.quarantined.load(std::sync::atomic::Ordering::Acquire));
        assert_eq!(adapter.writes.load(std::sync::atomic::Ordering::Acquire), 0);
    }

    #[tokio::test]
    async fn cooperative_duplicate_start_is_typed_and_original_worker_still_joins() {
        let _hang_guard =
            HangGuard::new("cooperative_duplicate_start_is_typed_and_original_worker_still_joins");
        let scheduler = scheduler();
        let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
        let refused = scheduler.spawn_worker_cooperative(Arc::new(Noop));
        assert!(
            matches!(refused, Err(crate::CronError::Store(ref e)) if e.context() == "worker_already_running")
        );
        worker.stop_control().cancel_now();
        worker.join_owned().await.unwrap();
    }

    #[test]
    fn cooperative_start_without_runtime_returns_error_without_claiming_worker() {
        let _hang_guard = HangGuard::new(
            "cooperative_start_without_runtime_returns_error_without_claiming_worker",
        );
        let scheduler = scheduler();
        assert!(
            matches!(scheduler.spawn_worker_cooperative(Arc::new(Noop)), Err(crate::CronError::Store(ref e)) if e.context() == "worker_runtime_unavailable")
        );
        assert!(crate::WorkerStopControl::new().is_err());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
            worker.stop_control().cancel_now();
            worker.join_owned().await.unwrap();
        });
    }

    #[tokio::test]
    async fn completed_work_retains_missed_deadline_status_before_timer_is_polled() {
        let _hang_guard =
            HangGuard::new("completed_work_retains_missed_deadline_status_before_timer_is_polled");
        for cleanup in [false, true] {
            let controller = Arc::new(crate::operation::Controller::new());
            let cutoff = std::time::Instant::now();
            let guard = controller.register(cleanup, None, false).unwrap();
            drop(guard);
            controller.worker_finished();
            let mut status = controller.subscribe();
            controller
                .stop(crate::ShutdownBudget::new(cutoff, cutoff).unwrap())
                .unwrap();
            assert_eq!(
                *status.borrow_and_update(),
                crate::ShutdownStatus::DeadlineExceeded
            );
            controller.join().await;
        }
    }

    #[tokio::test]
    async fn application_completion_refuses_pending_adapter_work_and_framework_join_bypass() {
        let _hang_guard = HangGuard::new(
            "application_completion_refuses_pending_adapter_work_and_framework_join_bypass",
        );
        let app = crate::WorkerStopControl::new().unwrap();
        assert!(app.finish_application_shutdown().is_err());
        let context = app.operation_context();
        let guard = context.state.register(false, None, true).unwrap();
        app.cancel_now();
        assert!(app.finish_application_shutdown().is_err());
        drop(guard);
        app.finish_application_shutdown().unwrap();
        assert_eq!(
            *app.subscribe_status().borrow(),
            crate::ShutdownStatus::Joined
        );
        assert!(context.check().is_err());
        assert!(context.state.register(false, None, true).is_err());
        let early = crate::WorkerStopControl::new().unwrap();
        let early_context = early.operation_context();
        let future = std::time::Instant::now() + crate::ManualClock::HANG_GUARD;
        early
            .request_stop(crate::ShutdownBudget::new(future, future).unwrap())
            .unwrap();
        early.finish_application_shutdown().unwrap();
        assert!(
            early_context.check().is_err(),
            "completion must close the future-grace scope"
        );
        let scheduler = scheduler();
        let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
        let framework = worker.stop_control();
        framework.cancel_now();
        assert!(framework.finish_application_shutdown().is_err());
        worker.join_owned().await.unwrap();
    }

    #[test]
    fn outcomes_round_trip_through_their_stored_text() {
        let _hang_guard = HangGuard::new("outcomes_round_trip_through_their_stored_text");
        for outcome in [
            crate::RunOutcome::Ok,
            crate::RunOutcome::TimedOut,
            crate::RunOutcome::Refused("quota: full".into()),
            crate::RunOutcome::Failed {
                code: None,
                message: String::new(),
                recovery: None,
            },
        ] {
            assert_eq!(
                crate::RunOutcome::from_stored(&outcome.to_string()),
                Some(outcome)
            );
        }
        assert_eq!(crate::RunOutcome::from_stored("exit"), None);
    }

    #[tokio::test]
    async fn delayed_join_poll_reports_physical_completion_before_shortened_cutoffs() {
        let _hang_guard = HangGuard::new(
            "delayed_join_poll_reports_physical_completion_before_shortened_cutoffs",
        );
        let scheduler = scheduler();
        let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
        let control = worker.stop_control();
        let now = std::time::Instant::now();
        control
            .request_stop(
                crate::ShutdownBudget::new(
                    now + crate::ManualClock::HANG_GUARD,
                    now + crate::ManualClock::HANG_GUARD * 2,
                )
                .unwrap(),
            )
            .unwrap();
        tokio::time::timeout(
            crate::ManualClock::HANG_GUARD,
            control
                .operation_context()
                .state
                .worker_completed
                .notified(),
        )
        .await
        .unwrap();
        let cutoff = std::time::Instant::now();
        control
            .request_stop(crate::ShutdownBudget::new(cutoff, cutoff).unwrap())
            .unwrap();
        let report = worker.join_owned().await.unwrap();
        assert!(!report.grace_exceeded);
        assert!(!report.cleanup_exceeded);
        assert_eq!(
            report.cleanup.persistence,
            crate::PersistenceOutcome::NoMutationAttempted
        );
        assert!(!report.cleanup.completed_after_cutoff);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn query_is_bounded_includes_ended_and_end_fences_replacement() {
        let _hang_guard =
            HangGuard::new("query_is_bounded_includes_ended_and_end_fences_replacement");
        let scheduler = scheduler();
        let worker = scheduler.spawn_worker_cooperative(Arc::new(Noop)).unwrap();
        let control = worker.stop_control();
        let context = control.operation_context();
        let spec = |name| {
            crate::ScheduleSpec::new(
                name,
                "* * * * *",
                std::time::Duration::from_secs(1),
                serde_json::json!({}),
            )
            .unwrap()
        };
        let a = scheduler
            .start_with_context(spec("a"), context.clone())
            .await
            .unwrap();
        let b = scheduler
            .start_with_context(spec("b"), context.clone())
            .await
            .unwrap();
        scheduler
            .stop_with_context(a.id, a.generation, "ended".into(), context.clone())
            .await
            .unwrap();
        let page = scheduler
            .query_with_context(
                crate::ScheduleQuery {
                    selection: crate::ScheduleSelection::All,
                    limit: 1,
                    ..Default::default()
                },
                context.clone(),
            )
            .await
            .unwrap();
        assert_eq!(page.items[0].id, a.id);
        assert_eq!(page.next_after_id, Some(a.id));
        let next = scheduler
            .query_with_context(
                crate::ScheduleQuery {
                    selection: crate::ScheduleSelection::All,
                    limit: 1,
                    after_id: page.next_after_id,
                    ..Default::default()
                },
                context.clone(),
            )
            .await
            .unwrap();
        assert_eq!(next.items[0].id, b.id);
        assert!(next.next_after_id.is_none());
        assert_eq!(
            scheduler
                .query_with_context(
                    crate::ScheduleQuery {
                        selection: crate::ScheduleSelection::Ended,
                        ..Default::default()
                    },
                    context.clone()
                )
                .await
                .unwrap()
                .items
                .len(),
            1
        );
        let replacement = scheduler
            .start_with_context(spec("a"), context.clone())
            .await
            .unwrap();
        assert!(matches!(
            crate::CronOperations::end(
                &scheduler,
                context.clone(),
                crate::EndSchedule {
                    name: a.spec.name,
                    generation: a.generation,
                    reason: "stale".into()
                }
            )
            .await,
            Err(crate::CronError::Fenced { .. })
        ));
        assert_eq!(
            scheduler
                .store()
                .get(a.id)
                .await
                .unwrap()
                .unwrap()
                .generation,
            replacement.generation
        );
        for limit in [0, 1001] {
            assert!(
                scheduler
                    .query_with_context(
                        crate::ScheduleQuery {
                            limit,
                            ..Default::default()
                        },
                        context.clone()
                    )
                    .await
                    .is_err()
            );
        }
        assert!(
            scheduler
                .query_with_context(
                    crate::ScheduleQuery {
                        after_id: Some(crate::ScheduleId::new(0)),
                        ..Default::default()
                    },
                    context
                )
                .await
                .is_err()
        );
        control.cancel_now();
        worker.join_owned().await.unwrap();
    }
}
