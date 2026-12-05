#![cfg(all(feature = "async", feature = "blocking"))]

use sc_cron::{
    AsyncStore, BlockingCronStorage, CommitAdmission, CronError, CronStorage, NewSchedule,
    PersistenceOutcome, ScheduleLimits, ScheduleSpec, ScheduleStore, Timestamp, WorkerStopControl,
};
use sc_storage::{blocking::conformance::BlockingMemoryStorage, conformance::MemoryStorage};
use std::{sync::Arc, time::Duration};

fn schedule() -> NewSchedule {
    NewSchedule {
        spec: ScheduleSpec::new(
            "commit",
            "* * * * *",
            Duration::from_secs(10),
            serde_json::json!({}),
        )
        .unwrap(),
        jitter: Duration::ZERO,
        next_run_at: timestamp(),
    }
}
fn timestamp() -> Timestamp {
    "2026-10-19T00:00:00Z".parse().unwrap()
}
fn assert_committed(error: CronError) {
    let CronError::Store(error) = error else {
        panic!("expected typed store error")
    };
    let outcome = error.transaction_outcome().expect("transaction outcome");
    assert_eq!(outcome.admission, CommitAdmission::Admitted);
    assert_eq!(outcome.persistence, PersistenceOutcome::Committed);
}

#[tokio::test]
async fn blocking_cancel_while_parked_reports_the_committed_row() {
    let memory = BlockingMemoryStorage::new();
    let store = Arc::new(BlockingCronStorage::new(
        memory.clone(),
        ScheduleLimits::default(),
    ));
    let control = WorkerStopControl::new().unwrap();
    let context = control.operation_context();
    let gate = memory.hold_commit();
    let writer = Arc::clone(&store);
    let thread = std::thread::spawn(move || {
        writer.with_operation_context(&context, |store| store.create(&schedule(), timestamp()))
    });
    gate.wait_parked();
    control.cancel_now();
    gate.release();
    assert_committed(thread.join().unwrap().unwrap_err());
    assert_eq!(store.list_active().unwrap().len(), 1);
}

#[tokio::test]
async fn blocking_cancel_after_join_does_not_undo_commit() {
    let memory = BlockingMemoryStorage::new();
    let store = Arc::new(BlockingCronStorage::new(
        memory.clone(),
        ScheduleLimits::default(),
    ));
    let control = WorkerStopControl::new().unwrap();
    let context = control.operation_context();
    let gate = memory.hold_commit();
    let writer = Arc::clone(&store);
    let thread = std::thread::spawn(move || {
        writer.with_operation_context(&context, |store| store.create(&schedule(), timestamp()))
    });
    gate.wait_parked();
    gate.release();
    let created = thread.join().unwrap().unwrap();
    control.cancel_now();
    assert_eq!(store.get(created.id).unwrap(), Some(created));
}

#[tokio::test]
async fn cutoff_after_callback_commit_reports_known_committed() {
    let memory = BlockingMemoryStorage::new();
    let store = BlockingCronStorage::new(memory, ScheduleLimits::default());
    let control = WorkerStopControl::new().unwrap();
    let context = control.operation_context();
    let error = store
        .with_operation_context(&context, |scoped| {
            scoped.create(&schedule(), timestamp())?;
            let cutoff = std::time::Instant::now();
            control.request_stop(sc_cron::ShutdownBudget::new(cutoff, cutoff).unwrap())?;
            Ok(())
        })
        .unwrap_err();
    let CronError::Store(error) = error else {
        panic!("expected typed store error")
    };
    assert_eq!(error.kind(), sc_cron::StoreErrorKind::DeadlineExceeded);
    let outcome = error.transaction_outcome().unwrap();
    assert_eq!(outcome.admission, CommitAdmission::Admitted);
    assert_eq!(outcome.persistence, PersistenceOutcome::Committed);
    assert!(outcome.completed_after_cutoff);
    assert_eq!(store.list_active().unwrap().len(), 1);
}

#[tokio::test]
async fn cancellation_after_read_only_callback_does_not_claim_a_commit() {
    let store = BlockingCronStorage::new(BlockingMemoryStorage::new(), ScheduleLimits::default());
    let control = WorkerStopControl::new().unwrap();
    let context = control.operation_context();
    let error = store
        .with_operation_context(&context, |scoped| {
            assert!(scoped.list_active()?.is_empty());
            control.cancel_now();
            Ok(())
        })
        .unwrap_err();
    let CronError::Store(error) = error else {
        panic!("expected typed store error")
    };
    assert_eq!(error.kind(), sc_cron::StoreErrorKind::Cancelled);
    let outcome = error.transaction_outcome().unwrap();
    assert_eq!(outcome.admission, CommitAdmission::NotAttempted);
    assert_eq!(outcome.persistence, PersistenceOutcome::NoMutationAttempted);
    assert!(outcome.completed_after_cutoff);
}

#[tokio::test]
async fn provider_error_after_callback_commit_preserves_outcome() {
    let store = BlockingCronStorage::new(BlockingMemoryStorage::new(), ScheduleLimits::default());
    let control = WorkerStopControl::new().unwrap();
    let context = control.operation_context();
    let error = store
        .with_operation_context(&context, |scoped| {
            scoped.create(&schedule(), timestamp())?;
            Err::<(), _>(
                sc_cron::StoreError::new(sc_cron::StoreErrorKind::Other, "provider failed").into(),
            )
        })
        .unwrap_err();
    let CronError::Store(error) = error else {
        panic!("expected typed store error")
    };
    let outcome = error.transaction_outcome().unwrap();
    assert_eq!(outcome.admission, CommitAdmission::Admitted);
    assert_eq!(outcome.persistence, PersistenceOutcome::Committed);
    assert_eq!(store.list_active().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn async_cancel_while_parked_reports_the_committed_row() {
    let memory = MemoryStorage::new();
    let store = Arc::new(CronStorage::new(memory.clone(), ScheduleLimits::default()));
    let control = WorkerStopControl::new().unwrap();
    let context = control.operation_context();
    let gate = memory.hold_commit();
    let writer = Arc::clone(&store);
    let task = tokio::spawn(async move {
        writer
            .execute(
                sc_cron::store::Request::Create(schedule(), timestamp()),
                Some(context),
            )
            .await
    });
    gate.wait_parked();
    control.cancel_now();
    gate.release();
    match task.await.unwrap() {
        Err(error) => assert_committed(error),
        Ok(_) => panic!("expected cancellation"),
    }
    assert_eq!(store.list_active().await.unwrap().len(), 1);
}

struct BeforeProducer {
    memory: BlockingMemoryStorage,
    entered: std::sync::mpsc::Sender<()>,
    release: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
}
impl sc_storage::blocking::BlockingStorage<sc_cron::CronRow> for BeforeProducer {
    fn read(
        &self,
        key: &[sc_storage::StorageValue],
    ) -> Result<Option<sc_cron::CronRow>, sc_storage::StorageError> {
        sc_storage::blocking::BlockingStorage::read(&self.memory, key)
    }
    fn read_all(&self) -> Result<Vec<sc_cron::CronRow>, sc_storage::StorageError> {
        sc_storage::blocking::BlockingStorage::read_all(&self.memory)
    }
    fn write(&self, row: &sc_cron::CronRow) -> Result<(), sc_storage::StorageError> {
        sc_storage::blocking::BlockingStorage::write(&self.memory, row)
    }
}
impl sc_storage::blocking::BlockingStorageQuery<sc_cron::CronRow> for BeforeProducer {
    fn read_where(
        &self,
        filter: &sc_storage::Filter,
        order: &sc_storage::Order,
        limit: std::num::NonZeroU32,
    ) -> Result<Vec<sc_cron::CronRow>, sc_storage::StorageError> {
        sc_storage::blocking::BlockingStorageQuery::read_where(&self.memory, filter, order, limit)
    }
    fn count(&self, filter: &sc_storage::Filter) -> Result<u64, sc_storage::StorageError> {
        <BlockingMemoryStorage as sc_storage::blocking::BlockingStorageQuery<sc_cron::CronRow>>::count(&self.memory, filter)
    }
    fn delete(&self, key: &[sc_storage::StorageValue]) -> Result<bool, sc_storage::StorageError> {
        <BlockingMemoryStorage as sc_storage::blocking::BlockingStorageQuery<sc_cron::CronRow>>::delete(&self.memory, key)
    }
}
impl sc_storage::blocking::BlockingAtomicStorage for BeforeProducer {
    fn transaction<R, F>(
        &self,
        spec: sc_storage::TransactionSpec,
        mut producer: F,
    ) -> Result<R, sc_storage::StorageError>
    where
        F: FnMut(
            &mut sc_storage::blocking::BlockingTransaction<'_>,
        ) -> Result<R, sc_storage::StorageError>,
    {
        let result =
            sc_storage::blocking::BlockingAtomicStorage::transaction(&self.memory, spec, |tx| {
                self.entered.send(()).unwrap();
                self.release
                    .lock()
                    .unwrap()
                    .recv_timeout(sc_cron::ManualClock::HANG_GUARD)
                    .unwrap();
                producer(tx)
            });
        // Fault injection: the provider loses its terminal rollback reply.
        result.map_err(|_| {
            sc_storage::StorageError::new(
                sc_storage::StorageErrorKind::Unavailable,
                "TEST.ROLLBACK_FAILED",
                "rollback reply lost",
                false,
                "reconcile",
            )
        })
    }
}

#[tokio::test]
async fn blocking_cancel_before_admission_does_not_claim_unconfirmed_rollback() {
    let memory = BlockingMemoryStorage::new();
    let (entered, parked) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    let store = Arc::new(BlockingCronStorage::new(
        BeforeProducer {
            memory: memory.clone(),
            entered,
            release: std::sync::Mutex::new(released),
        },
        ScheduleLimits::default(),
    ));
    let control = WorkerStopControl::new().unwrap();
    let context = control.operation_context();
    let worker_store = Arc::clone(&store);
    let thread = std::thread::spawn(move || {
        worker_store
            .with_operation_context(&context, |store| store.create(&schedule(), timestamp()))
    });
    parked
        .recv_timeout(sc_cron::ManualClock::HANG_GUARD)
        .unwrap();
    control.cancel_now();
    release.send(()).unwrap();
    let CronError::Store(error) = thread.join().unwrap().unwrap_err() else {
        panic!("typed cancellation")
    };
    let outcome = error.transaction_outcome().unwrap();
    assert_eq!(outcome.admission, CommitAdmission::Vetoed);
    assert_eq!(outcome.persistence, PersistenceOutcome::Indeterminate);
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .to_string()
            .contains("TEST.ROLLBACK_FAILED")
    );
    assert!(
        matches!(store.list_active(), Err(CronError::Store(error)) if error.kind() == sc_cron::StoreErrorKind::Indeterminate)
    );
    let rows: Vec<sc_cron::CronRow> =
        sc_storage::blocking::BlockingStorage::read_all(&memory).unwrap();
    assert!(rows.is_empty());
}
