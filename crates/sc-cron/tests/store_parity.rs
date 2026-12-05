#![cfg(all(feature = "async", feature = "blocking"))]

//! The scenario table is the shared behavior contract for each CronStore.
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sc_cron::{
    AsyncStore, CronError, CronRow, CronStorage, Generation, ManualClock, NewSchedule, RunOutcome,
    ScheduleLimits, ScheduleQuery, ScheduleSelection, ScheduleSpec, Scheduler, SeqJitter,
    Timestamp,
};
#[cfg(feature = "blocking")]
use sc_cron::{BlockingCronStorage, ScheduleStore, SqliteScheduleStore};
use sc_storage::blocking::conformance::BlockingMemoryStorage;
use sc_storage::conformance::MemoryStorage;
use sc_storage::{
    AtomicStorage, Storage, StorageError, StorageErrorKind, StorageQuery, StorageValue,
    Transaction, TransactionFuture, TransactionMode, TransactionSpec,
};

struct FailBeforeBegin {
    inner: MemoryStorage,
    fail: AtomicBool,
}

impl Storage<CronRow> for FailBeforeBegin {
    async fn read(&self, key: &[StorageValue]) -> Result<Option<CronRow>, StorageError> {
        self.inner.read(key).await
    }

    async fn read_all(&self) -> Result<Vec<CronRow>, StorageError> {
        self.inner.read_all().await
    }

    async fn write(&self, row: &CronRow) -> Result<(), StorageError> {
        self.inner.write(row).await
    }
}

impl AtomicStorage for FailBeforeBegin {
    async fn transaction<R, F>(
        &self,
        spec: &TransactionSpec,
        producer: F,
    ) -> Result<R, StorageError>
    where
        R: Send,
        F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
    {
        if self.fail.swap(false, Ordering::SeqCst) {
            return Err(StorageError::new(
                StorageErrorKind::Timeout,
                "TEST.BEGIN_TIMEOUT",
                "injected transaction begin timeout",
                true,
                "retry the operation",
            ));
        }
        self.inner.transaction(spec, producer).await
    }
}

fn at() -> Timestamp {
    "2026-10-19T00:00:00Z".parse().expect("timestamp")
}

fn new_schedule(name: &str) -> NewSchedule {
    NewSchedule {
        spec: ScheduleSpec::new(
            name,
            "* * * * *",
            Duration::from_secs(10),
            serde_json::json!({"name": name}),
        )
        .expect("spec"),
        jitter: Duration::ZERO,
        next_run_at: at(),
    }
}

#[tokio::test]
async fn invalid_public_hook_never_commits_or_consumes_an_id() {
    let mut invalid = new_schedule("invalid");
    invalid.spec.hook = sc_cron::HookTarget::Python {
        module: std::path::PathBuf::new(),
    };
    let async_store = CronStorage::new(MemoryStorage::new(), ScheduleLimits::default());
    assert!(matches!(
        async_store.create(&invalid, at()).await,
        Err(CronError::InvalidSpec(_))
    ));
    assert!(async_store.list_active().await.unwrap().is_empty());
    assert_eq!(
        async_store
            .create(&new_schedule("valid"), at())
            .await
            .unwrap()
            .id
            .get(),
        1
    );

    let blocking_store =
        BlockingCronStorage::new(BlockingMemoryStorage::new(), ScheduleLimits::default());
    assert!(matches!(
        blocking_store.create(&invalid, at()),
        Err(CronError::InvalidSpec(_))
    ));
    assert!(blocking_store.list_active().unwrap().is_empty());
    assert_eq!(
        blocking_store
            .create(&new_schedule("valid"), at())
            .unwrap()
            .id
            .get(),
        1
    );
}

#[cfg(unix)]
#[tokio::test]
async fn non_utf8_public_hook_is_refused_before_create_or_replace() {
    use std::os::unix::ffi::OsStringExt;
    let store = CronStorage::new(MemoryStorage::new(), ScheduleLimits::default());
    let mut invalid = new_schedule("invalid");
    invalid.spec.hook = sc_cron::HookTarget::Python {
        module: std::ffi::OsString::from_vec(vec![0xff]).into(),
    };
    assert!(matches!(
        store.create(&invalid, at()).await,
        Err(CronError::InvalidSpec(_))
    ));
    assert!(matches!(
        store
            .replace_and_set_enabled(&invalid, true, at(), &[])
            .await,
        Err(CronError::InvalidSpec(_))
    ));
    assert!(store.list_active().await.unwrap().is_empty());
    assert_eq!(
        store
            .create(&new_schedule("valid"), at())
            .await
            .unwrap()
            .id
            .get(),
        1
    );
}

#[tokio::test]
async fn deleted_highest_id_is_not_reused_after_reopen() {
    let memory = MemoryStorage::new();
    let store = CronStorage::new(memory.clone(), ScheduleLimits::default());
    let first = store.create(&new_schedule("first"), at()).await.unwrap();
    let highest = store.create(&new_schedule("highest"), at()).await.unwrap();
    assert!(
        <MemoryStorage as StorageQuery<CronRow>>::delete(
            &memory,
            &[StorageValue::Integer(highest.id.get() as i64)]
        )
        .await
        .unwrap()
    );
    drop(store);
    let reopened = CronStorage::new(memory, ScheduleLimits::default());
    let next = reopened.create(&new_schedule("next"), at()).await.unwrap();
    assert!(next.id > highest.id && highest.id > first.id);

    let memory = BlockingMemoryStorage::new();
    let store = BlockingCronStorage::new(memory.clone(), ScheduleLimits::default());
    let first = store.create(&new_schedule("first"), at()).unwrap();
    let highest = store.create(&new_schedule("highest"), at()).unwrap();
    assert!(
        <BlockingMemoryStorage as sc_storage::blocking::BlockingStorageQuery<CronRow>>::delete(
            &memory,
            &[StorageValue::Integer(highest.id.get() as i64)]
        )
        .unwrap()
    );
    drop(store);
    let reopened = BlockingCronStorage::new(memory, ScheduleLimits::default());
    let next = reopened.create(&new_schedule("next"), at()).unwrap();
    assert!(next.id > highest.id && highest.id > first.id);

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("legacy.db");
    let legacy = SqliteScheduleStore::open(&path, ScheduleLimits::default()).unwrap();
    let first = legacy.create(&new_schedule("first"), at()).unwrap();
    let highest = legacy.create(&new_schedule("highest"), at()).unwrap();
    drop(legacy);
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute(
            "DELETE FROM sc_cron_schedule WHERE id = ?1",
            [highest.id.get() as i64],
        )
        .unwrap();
    drop(connection);
    let reopened = SqliteScheduleStore::open(&path, ScheduleLimits::default()).unwrap();
    let next = reopened.create(&new_schedule("next"), at()).unwrap();
    assert!(next.id > highest.id && highest.id > first.id);
}

async fn assert_self_flag_is_rejected<S: AsyncStore + 'static>(
    scheduler: &Scheduler<S, ManualClock, SeqJitter>,
) -> sc_cron::Schedule {
    let spec = new_schedule("self-flag").spec;
    let before = scheduler.start_async(spec.clone()).await.unwrap();
    let result = scheduler
        .replace_and_set_enabled_async(spec.clone(), false, vec![(spec.name.clone(), true)])
        .await;
    assert!(matches!(result, Err(CronError::InvalidSpec(_))));
    before
}

#[derive(Clone, Copy)]
enum StoreKind {
    CronStorage,
    #[cfg(feature = "blocking")]
    LegacySqlite,
    Blocking,
}

enum StoreUnderTest {
    CronStorage(Arc<CronStorage>, MemoryStorage),
    #[cfg(feature = "blocking")]
    LegacySqlite(Arc<SqliteScheduleStore>),
    Blocking(Arc<BlockingCronStorage>),
}

impl StoreUnderTest {
    fn open(kind: StoreKind, limits: ScheduleLimits) -> Self {
        match kind {
            StoreKind::Blocking => Self::Blocking(Arc::new(BlockingCronStorage::new(
                BlockingMemoryStorage::new(),
                limits,
            ))),
            StoreKind::CronStorage => {
                let memory = MemoryStorage::new();
                Self::CronStorage(Arc::new(CronStorage::new(memory.clone(), limits)), memory)
            }
            #[cfg(feature = "blocking")]
            StoreKind::LegacySqlite => Self::LegacySqlite(Arc::new(
                SqliteScheduleStore::open_in_memory(limits).unwrap(),
            )),
        }
    }

    async fn create(&self, name: &str) -> Result<sc_cron::Schedule, CronError> {
        let schedule = new_schedule(name);
        match self {
            Self::CronStorage(store, _) => store.create(&schedule, at()).await,
            #[cfg(feature = "blocking")]
            Self::LegacySqlite(store) => store.create(&schedule, at()),
            Self::Blocking(store) => store.create(&schedule, at()),
        }
    }

    async fn get(&self, id: sc_cron::ScheduleId) -> Result<Option<sc_cron::Schedule>, CronError> {
        match self {
            Self::CronStorage(store, _) => store.get(id).await,
            #[cfg(feature = "blocking")]
            Self::LegacySqlite(store) => store.get(id),
            Self::Blocking(store) => store.get(id),
        }
    }

    async fn stop(
        &self,
        id: sc_cron::ScheduleId,
        generation: Generation,
        reason: &str,
    ) -> Result<bool, CronError> {
        match self {
            Self::CronStorage(store, _) => store.stop(id, generation, at(), reason).await,
            #[cfg(feature = "blocking")]
            Self::LegacySqlite(store) => store.stop(id, generation, at(), reason),
            Self::Blocking(store) => store.stop(id, generation, at(), reason),
        }
    }

    async fn query(&self, query: &ScheduleQuery) -> Result<sc_cron::SchedulePage, CronError> {
        match self {
            Self::CronStorage(store, _) => store.query(query).await,
            #[cfg(feature = "blocking")]
            Self::LegacySqlite(store) => store.query(query),
            Self::Blocking(store) => store.query(query),
        }
    }

    async fn set_enabled(&self, name: &sc_cron::ScheduleName) -> Result<bool, CronError> {
        match self {
            Self::CronStorage(store, _) => store.set_enabled(name, false).await,
            #[cfg(feature = "blocking")]
            Self::LegacySqlite(store) => store.set_enabled(name, false),
            Self::Blocking(store) => store.set_enabled(name, false),
        }
    }

    async fn replace(&self, name: &str) -> Result<Option<sc_cron::Schedule>, CronError> {
        let schedule = new_schedule(name);
        match self {
            Self::CronStorage(store, _) => {
                store
                    .replace_and_set_enabled(&schedule, true, at(), &[])
                    .await
            }
            #[cfg(feature = "blocking")]
            Self::LegacySqlite(store) => store.replace_and_set_enabled(&schedule, true, at(), &[]),
            Self::Blocking(store) => store.replace_and_set_enabled(&schedule, true, at(), &[]),
        }
    }

    async fn record_run(
        &self,
        id: sc_cron::ScheduleId,
        generation: Generation,
    ) -> Result<bool, CronError> {
        match self {
            Self::CronStorage(store, _) => {
                store
                    .record_run(id, generation, at(), &RunOutcome::Ok)
                    .await
            }
            #[cfg(feature = "blocking")]
            Self::LegacySqlite(store) => store.record_run(id, generation, at(), &RunOutcome::Ok),
            Self::Blocking(store) => store.record_run(id, generation, at(), &RunOutcome::Ok),
        }
    }

    async fn assert_self_flag_rejected(&self) {
        match self {
            Self::CronStorage(store, _) => {
                let scheduler = Scheduler::new(
                    Arc::clone(store),
                    Arc::new(ManualClock::new(at().as_datetime())),
                    Arc::new(SeqJitter::default()),
                );
                let before = assert_self_flag_is_rejected(&scheduler).await;
                let after = store.get(before.id).await.unwrap().unwrap();
                assert_eq!(after, before);
                assert_eq!(after.generation, before.generation);
            }
            #[cfg(feature = "blocking")]
            Self::LegacySqlite(store) => {
                let scheduler = Scheduler::new(
                    Arc::clone(store),
                    Arc::new(ManualClock::new(at().as_datetime())),
                    Arc::new(SeqJitter::default()),
                );
                let before = assert_self_flag_is_rejected(&scheduler).await;
                let after = store.get(before.id).unwrap().unwrap();
                assert_eq!(after, before);
                assert_eq!(after.generation, before.generation);
            }
            Self::Blocking(store) => {
                let scheduler = Scheduler::new(
                    Arc::clone(store),
                    Arc::new(ManualClock::new(at().as_datetime())),
                    Arc::new(SeqJitter::default()),
                );
                let before = assert_self_flag_is_rejected(&scheduler).await;
                let after = store.get(before.id).unwrap().unwrap();
                assert_eq!(after, before);
                assert_eq!(after.generation, before.generation);
            }
        }
    }
}

async fn run_scenario_table(kind: StoreKind) {
    let store = StoreUnderTest::open(kind, ScheduleLimits::default());
    let scenarios = [
        "create and reject duplicate active name",
        "enforce active row cap",
        "query bounded pages in ascending id order by selection",
        "do not reuse an ended row id",
        "toggle enabled state without ending the schedule",
        "replace an active row and advance its generation",
        "reject self-flag replacement without changing the row",
        "fence stale generations",
        "keep CronStorage usable after a pre-write timeout",
        "roll back a failed producer through CronStorage",
        "reject an oversized row through CronStorage",
    ];
    let mut first = None;
    let mut second = None;

    for scenario in scenarios {
        match scenario {
            "create and reject duplicate active name" => {
                let created = store.create("first").await.unwrap();
                assert_eq!(created.id.get(), 1);
                assert!(
                    matches!(
                        store.create("first").await,
                        Err(CronError::AlreadyActive(_))
                    ),
                    "an active name is unique"
                );
                first = Some(created);
                second = Some(store.create("second").await.unwrap());
                store.create("third").await.unwrap();
            }
            "enforce active row cap" => {
                let capped = StoreUnderTest::open(
                    kind,
                    ScheduleLimits {
                        max_schedule_rows: NonZeroUsize::new(1),
                    },
                );
                capped.create("one").await.unwrap();
                assert!(matches!(
                    capped.create("two").await,
                    Err(CronError::InvalidSpec(_))
                ));
            }
            "query bounded pages in ascending id order by selection" => {
                let ended = second.as_ref().expect("second row");
                assert!(
                    store
                        .stop(ended.id, ended.generation, "done")
                        .await
                        .unwrap()
                );
                let active = store
                    .query(&ScheduleQuery {
                        selection: ScheduleSelection::Active,
                        name: None,
                        after_id: None,
                        limit: 1,
                    })
                    .await
                    .unwrap();
                assert_eq!(active.items.len(), 1);
                assert_eq!(active.items[0].id, first.as_ref().unwrap().id);
                assert_eq!(active.next_after_id, Some(active.items[0].id));
                let next_active = store
                    .query(&ScheduleQuery {
                        selection: ScheduleSelection::Active,
                        name: None,
                        after_id: active.next_after_id,
                        limit: 1,
                    })
                    .await
                    .unwrap();
                assert_eq!(next_active.items.len(), 1);
                assert!(next_active.items[0].id > active.items[0].id);
                assert!(next_active.next_after_id.is_none());
                let ended_page = store
                    .query(&ScheduleQuery {
                        selection: ScheduleSelection::Ended,
                        name: None,
                        after_id: None,
                        limit: 1,
                    })
                    .await
                    .unwrap();
                assert_eq!(ended_page.items.len(), 1);
                assert_eq!(ended_page.items[0].id, ended.id);
            }
            "do not reuse an ended row id" => {
                let next = store.create("fourth").await.unwrap();
                assert_eq!(next.id.get(), 4);
            }
            "fence stale generations" => {
                let row = first.as_ref().expect("first row");
                assert!(
                    !store
                        .record_run(row.id, Generation::new(1).unwrap())
                        .await
                        .unwrap()
                );
            }
            "keep CronStorage usable after a pre-write timeout" => {
                if matches!(kind, StoreKind::CronStorage) {
                    assert_pre_write_timeout_keeps_store_usable().await;
                }
            }
            "toggle enabled state without ending the schedule" => {
                let row = first.as_ref().expect("first row");
                assert!(store.set_enabled(&row.spec.name).await.unwrap());
                let stored = store.get(row.id).await.unwrap().unwrap();
                assert!(!stored.enabled);
                assert!(stored.is_active());
            }
            "replace an active row and advance its generation" => {
                let before = first.as_ref().expect("first row");
                let replacement = store.replace("first").await.unwrap().unwrap();
                assert_eq!(replacement.id, before.id);
                assert_eq!(replacement.generation.get(), before.generation.get() + 1);
                first = Some(replacement);
            }
            "reject self-flag replacement without changing the row" => {
                store.assert_self_flag_rejected().await;
            }
            "roll back a failed producer through CronStorage" => {
                if let StoreUnderTest::CronStorage(cron, memory) = &store {
                    assert_failed_producer_rolls_back(cron, memory).await;
                }
            }
            "reject an oversized row through CronStorage" => {
                if let StoreUnderTest::CronStorage(cron, memory) = &store {
                    assert_oversized_row_is_rejected(cron, memory).await;
                }
            }
            _ => unreachable!("scenario table entry"),
        }
    }
}

async fn assert_pre_write_timeout_keeps_store_usable() {
    let adapter = FailBeforeBegin {
        inner: MemoryStorage::new(),
        fail: AtomicBool::new(true),
    };
    let store = CronStorage::new(adapter, ScheduleLimits::default());
    let failure = store
        .create(&new_schedule("begin-timeout"), at())
        .await
        .expect_err("injected pre-write begin timeout");
    assert!(
        matches!(failure, CronError::Store(ref error) if error.kind() == sc_cron::StoreErrorKind::Busy),
        "preserve the adapter's typed timeout instead of reporting indeterminate: {failure:?}"
    );

    let created = store
        .create(&new_schedule("after-timeout"), at())
        .await
        .expect("store remains usable after a pre-write timeout");
    assert_eq!(created.id.get(), 1);
}

#[tokio::test]
async fn both_stores_run_the_same_behavioral_scenario_table() {
    let mut kinds = vec![StoreKind::CronStorage];
    #[cfg(feature = "blocking")]
    kinds.push(StoreKind::LegacySqlite);
    kinds.push(StoreKind::Blocking);
    for kind in kinds {
        run_scenario_table(kind).await;
    }
}

async fn assert_failed_producer_rolls_back(store: &CronStorage, memory: &MemoryStorage) {
    let rolled_back = CronRow {
        id: 99,
        generation: 1,
        name: "rollback".into(),
        expr: "* * * * *".into(),
        timeout_ms: 10_000,
        jitter_ms: 0,
        payload: "{}".into(),
        created_at: at().to_string(),
        next_run_at: Some(at().to_string()),
        last_run_at: None,
        last_outcome: None,
        ended_at: None,
        stop_reason: None,
        enabled: 1,
        hook_kind: "rust".into(),
        hook_module: "".into(),
        hook_source: "".into(),
        hook_environment: r#"{"dotenv":[],"variables":{}}"#.into(),
    };
    let failure = memory
        .transaction(
            &TransactionSpec::new("parity producer failure", TransactionMode::ReadWrite),
            |tx| {
                let row = rolled_back.clone();
                Box::pin(async move {
                    tx.insert(&row).await?;
                    Err::<(), _>(StorageError::new(
                        StorageErrorKind::Other,
                        "TEST.PRODUCER_REFUSED",
                        "producer refused",
                        false,
                        "Do not replay.",
                    ))
                })
            },
        )
        .await
        .expect_err("producer failure");
    assert_eq!(failure.kind(), StorageErrorKind::Other);
    assert!(
        store
            .get(sc_cron::ScheduleId::new(99))
            .await
            .unwrap()
            .is_none()
    );
}

async fn assert_oversized_row_is_rejected(store: &CronStorage, memory: &MemoryStorage) {
    let rolled_back = CronRow {
        id: 99,
        generation: 1,
        name: "rollback".into(),
        expr: "* * * * *".into(),
        timeout_ms: 10_000,
        jitter_ms: 0,
        payload: "{}".into(),
        created_at: at().to_string(),
        next_run_at: Some(at().to_string()),
        last_run_at: None,
        last_outcome: None,
        ended_at: None,
        stop_reason: None,
        enabled: 1,
        hook_kind: "rust".into(),
        hook_module: "".into(),
        hook_source: "".into(),
        hook_environment: r#"{"dotenv":[],"variables":{}}"#.into(),
    };
    let oversized = CronRow {
        id: 100,
        hook_environment: " ".repeat(256 * 1024 + 1),
        name: "oversized".into(),
        ..rolled_back
    };
    memory
        .transaction(
            &TransactionSpec::new("insert oversized row", TransactionMode::ReadWrite),
            |tx| {
                let row = oversized.clone();
                Box::pin(async move { tx.insert(&row).await })
            },
        )
        .await
        .unwrap();
    let error = store
        .get(sc_cron::ScheduleId::new(100))
        .await
        .expect_err("decode limit");
    assert!(
        matches!(error, CronError::Store(ref e) if e.kind() == sc_cron::StoreErrorKind::Corrupt)
    );
}

#[test]
fn blocking_create_retries_conflict_without_reusing_sequence() {
    let memory = BlockingMemoryStorage::new();
    let store = BlockingCronStorage::new(memory.clone(), ScheduleLimits::default());
    memory.fail_next_commit_with_conflict();
    let first = store.create(&new_schedule("retry"), at()).unwrap();
    let second = store.create(&new_schedule("after"), at()).unwrap();
    assert_eq!(first.id.get(), 1);
    assert_eq!(second.id.get(), 2);
    assert_eq!(store.list_active().unwrap().len(), 2);
}
