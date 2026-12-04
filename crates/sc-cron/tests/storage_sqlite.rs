//! The cron schema and storage boundary on the real SQLite adapter.
use sc_cron::{CronRow, CronStorage, ScheduleId, ScheduleLimits, schema_spec};
use sc_runtime_db_sqlite::{SqliteOpenOptions, async_impl::SqliteDatabase};
use sc_storage::{Storage, register_schema};

#[tokio::test]
async fn registers_schema_and_reads_a_persisted_schedule() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let db = SqliteDatabase::open(dir.path().join("cron.db"), SqliteOpenOptions::default())
        .await
        .expect("open SQLite");
    register_schema(&db, &schema_spec())
        .await
        .expect("register cron schema");
    let store = CronStorage::new(db.clone(), ScheduleLimits::default());
    assert!(
        store
            .get(ScheduleId::new(1))
            .await
            .expect("read absent")
            .is_none()
    );
    let row = CronRow {
        id: 1,
        generation: 1,
        name: "example".into(),
        expr: "* * * * *".into(),
        timeout_ms: 1000,
        jitter_ms: 0,
        payload: "{}".into(),
        created_at: "2026-12-03T00:00:00Z".into(),
        next_run_at: Some("2026-12-03T00:01:00Z".into()),
        last_run_at: None,
        last_outcome: None,
        ended_at: None,
        stop_reason: None,
        enabled: 1,
        hook_kind: "rust".into(),
        hook_module: String::new(),
        hook_source: String::new(),
        hook_environment: "{\"dotenv\":[],\"variables\":{}}".into(),
    };
    db.write(&row).await.expect("write row");
    let schedule = store
        .get(ScheduleId::new(1))
        .await
        .expect("read schedule")
        .expect("exists");
    assert_eq!(schedule.id, ScheduleId::new(1));
    assert_eq!(schedule.spec.name.as_str(), "example");
    let mut corrupt = row;
    corrupt.id = 2;
    corrupt.name = "corrupt".into();
    corrupt.payload = "not json".into();
    db.write(&corrupt).await.expect("write corrupt row");
    let active = store.list_active().await.expect("skip corrupt row");
    assert_eq!(active, [schedule]);
}

#[tokio::test]
async fn create_assigns_id_and_enforces_active_name_and_row_limit() {
    use sc_cron::{CronError, NewSchedule, ScheduleSpec, Timestamp};
    use std::num::NonZeroUsize;
    use std::time::Duration;
    let dir = tempfile::tempdir().expect("temporary directory");
    let db = SqliteDatabase::open(dir.path().join("cron.db"), SqliteOpenOptions::default())
        .await
        .expect("open SQLite");
    register_schema(&db, &schema_spec())
        .await
        .expect("register cron schema");
    let store = CronStorage::new(
        db,
        ScheduleLimits::with_max_schedule_rows(NonZeroUsize::new(1)),
    );
    let now: Timestamp = "2026-12-03T00:00:00Z".parse().expect("timestamp");
    let next: Timestamp = "2026-12-03T00:01:00Z".parse().expect("timestamp");
    let schedule = |name| NewSchedule {
        spec: ScheduleSpec::new(
            name,
            "* * * * *",
            Duration::from_secs(1),
            serde_json::json!({}),
        )
        .expect("schedule"),
        jitter: Duration::ZERO,
        next_run_at: next,
    };
    let first = store
        .create(&schedule("first"), now)
        .await
        .expect("create schedule");
    assert_eq!(first.id, ScheduleId::new(1));
    assert!(matches!(
        store.create(&schedule("first"), now).await,
        Err(CronError::AlreadyActive(_))
    ));
    assert!(matches!(
        store.create(&schedule("second"), now).await,
        Err(CronError::InvalidSpec(_))
    ));
    assert_eq!(
        store.get(first.id).await.expect("read schedule"),
        Some(first)
    );
}

#[tokio::test]
async fn restart_reuses_id_and_fences_the_old_generation() {
    use sc_cron::{Generation, NewSchedule, RunOutcome, ScheduleSpec, Timestamp};
    use std::time::Duration;
    let dir = tempfile::tempdir().expect("temporary directory");
    let db = SqliteDatabase::open(dir.path().join("cron.db"), SqliteOpenOptions::default())
        .await
        .expect("open SQLite");
    register_schema(&db, &schema_spec())
        .await
        .expect("register cron schema");
    let store = CronStorage::new(db, ScheduleLimits::default());
    let now: Timestamp = "2026-12-03T00:00:00Z".parse().expect("timestamp");
    let next: Timestamp = "2026-12-03T00:01:00Z".parse().expect("timestamp");
    let schedule = |name| NewSchedule {
        spec: ScheduleSpec::new(
            name,
            "* * * * *",
            Duration::from_secs(1),
            serde_json::json!({}),
        )
        .expect("schedule"),
        jitter: Duration::ZERO,
        next_run_at: next,
    };
    let first = store
        .create(&schedule("first"), now)
        .await
        .expect("create first");
    let second = store
        .create(&schedule("second"), now)
        .await
        .expect("create second");
    assert_eq!(
        (first.id, second.id),
        (ScheduleId::new(1), ScheduleId::new(2))
    );
    assert!(
        store
            .stop(first.id, first.generation, now, "ended")
            .await
            .expect("stop")
    );
    let restarted = store
        .create(&schedule("first"), now)
        .await
        .expect("restart");
    assert_eq!(restarted.id, first.id);
    assert_eq!(
        restarted.generation,
        Generation::new(2).expect("generation")
    );
    assert!(
        !store
            .record_run(first.id, first.generation, now, &RunOutcome::Ok)
            .await
            .expect("stale write")
    );
    assert_eq!(store.get(first.id).await.expect("read"), Some(restarted));
}

#[tokio::test]
async fn query_pages_and_flag_changes_are_atomic() {
    use sc_cron::{NewSchedule, ScheduleName, ScheduleQuery, ScheduleSpec, Timestamp};
    use std::time::Duration;
    let dir = tempfile::tempdir().expect("temporary directory");
    let db = SqliteDatabase::open(dir.path().join("cron.db"), SqliteOpenOptions::default())
        .await
        .expect("open SQLite");
    register_schema(&db, &schema_spec())
        .await
        .expect("register cron schema");
    let store = CronStorage::new(db, ScheduleLimits::default());
    let now: Timestamp = "2026-12-03T00:00:00Z".parse().expect("timestamp");
    let next: Timestamp = "2026-12-03T00:01:00Z".parse().expect("timestamp");
    let schedule = |name| NewSchedule {
        spec: ScheduleSpec::new(
            name,
            "* * * * *",
            Duration::from_secs(1),
            serde_json::json!({}),
        )
        .expect("schedule"),
        jitter: Duration::ZERO,
        next_run_at: next,
    };
    let first = store
        .create(&schedule("first"), now)
        .await
        .expect("create first");
    let second = store
        .create(&schedule("second"), now)
        .await
        .expect("create second");
    let a = ScheduleName::new("first").expect("name");
    let b = ScheduleName::new("second").expect("name");
    let missing = ScheduleName::new("missing").expect("name");
    assert!(
        !store
            .set_enabled_many(&[(a.clone(), false), (missing, false)])
            .await
            .expect("refuse missing")
    );
    assert!(
        store
            .get(first.id)
            .await
            .expect("read")
            .expect("exists")
            .enabled
    );
    assert!(
        store
            .set_enabled_many(&[(a, false), (b, false)])
            .await
            .expect("set flags")
    );
    assert!(
        !store
            .get(second.id)
            .await
            .expect("read")
            .expect("exists")
            .enabled
    );
    let replaced = store
        .replace_and_set_enabled(
            &schedule("first"),
            true,
            now,
            &[(ScheduleName::new("second").expect("name"), true)],
        )
        .await
        .expect("replace and update")
        .expect("all rows exist");
    assert_eq!(replaced.id, first.id);
    assert_ne!(replaced.generation, first.generation);
    assert!(
        store
            .get(second.id)
            .await
            .expect("read")
            .expect("exists")
            .enabled
    );
    let missing = ScheduleName::new("missing").expect("name");
    assert!(
        store
            .replace_and_set_enabled(&schedule("first"), false, now, &[(missing, false)])
            .await
            .expect("missing flag")
            .is_none()
    );
    assert_eq!(store.get(first.id).await.expect("read"), Some(replaced));
    let page = store
        .query(&ScheduleQuery {
            limit: 1,
            ..Default::default()
        })
        .await
        .expect("first page");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id, first.id);
    assert_eq!(page.next_after_id, Some(first.id));
    let page = store
        .query(&ScheduleQuery {
            limit: 1,
            after_id: page.next_after_id,
            ..Default::default()
        })
        .await
        .expect("second page");
    assert_eq!(page.items[0].id, second.id);
    assert_eq!(page.next_after_id, None);
}

#[tokio::test]
async fn insert_hook_runs_after_checks_once_for_a_new_row() {
    use sc_cron::{NewSchedule, ScheduleSpec, Timestamp};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use std::time::Duration;
    let dir = tempfile::tempdir().expect("temporary directory");
    let db = SqliteDatabase::open(dir.path().join("cron.db"), SqliteOpenOptions::default())
        .await
        .expect("open SQLite");
    register_schema(&db, &schema_spec())
        .await
        .expect("register schema");
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let store = CronStorage::new(db, ScheduleLimits::default()).with_insert_hook(move || {
        let counter = Arc::clone(&counter);
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    });
    let now: Timestamp = "2026-12-03T00:00:00Z".parse().expect("timestamp");
    let next: Timestamp = "2026-12-03T00:01:00Z".parse().expect("timestamp");
    let schedule = NewSchedule {
        spec: ScheduleSpec::new(
            "first",
            "* * * * *",
            Duration::from_secs(1),
            serde_json::json!({}),
        )
        .expect("schedule"),
        jitter: Duration::ZERO,
        next_run_at: next,
    };
    store.create(&schedule, now).await.expect("create");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(store.create(&schedule, now).await.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn existing_v1_cron_database_keeps_its_schedules() {
    use sc_runtime_db_sqlite::blocking::SqliteWriter;
    let dir = tempfile::tempdir().expect("temporary directory");
    let path = dir.path().join("cron.db");
    {
        let writer = SqliteWriter::open(&path).expect("legacy writer");
        writer.execute(r#"CREATE TABLE sc_cron_schedule (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            generation INTEGER NOT NULL CHECK (generation BETWEEN 1 AND 4294967295),
            name TEXT NOT NULL UNIQUE CHECK (length(CAST(name AS BLOB)) BETWEEN 1 AND 128),
            expr TEXT NOT NULL CHECK (length(CAST(expr AS BLOB)) <= 256),
            timeout_ms INTEGER NOT NULL CHECK (timeout_ms > 0),
            jitter_ms INTEGER NOT NULL CHECK (jitter_ms >= 0),
            payload TEXT NOT NULL CHECK (length(CAST(payload AS BLOB)) <= 65536),
            created_at TEXT NOT NULL, next_run_at TEXT, last_run_at TEXT, last_outcome TEXT,
            ended_at TEXT, stop_reason TEXT,
            enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
            hook_kind TEXT NOT NULL DEFAULT 'rust' CHECK (hook_kind IN ('rust', 'python', 'monty')),
            hook_module TEXT NOT NULL DEFAULT '',
            hook_source TEXT NOT NULL DEFAULT '' CHECK (length(CAST(hook_source AS BLOB)) <= 65536),
            hook_environment TEXT NOT NULL DEFAULT '{"dotenv":[],"variables":{}}' CHECK (length(CAST(hook_environment AS BLOB)) <= 262144),
            CHECK ((ended_at IS NULL) = (next_run_at IS NOT NULL)),
            CHECK ((ended_at IS NULL) = (stop_reason IS NULL))
        )"#, &[]).expect("legacy schema");
        writer
            .execute("PRAGMA user_version = 1", &[])
            .expect("legacy version");
        for name in ["first", "second"] {
            writer.execute("INSERT INTO sc_cron_schedule (generation,name,expr,timeout_ms,jitter_ms,payload,created_at,next_run_at) VALUES (1,?1,'* * * * *',1000,0,'{}','2026-12-03T00:00:00Z','2026-12-03T00:01:00Z')", &[sc_runtime_db_sqlite::blocking::SqlValue::Text(name.into())]).expect("legacy row");
        }
    }
    let db = SqliteDatabase::open(&path, SqliteOpenOptions::default())
        .await
        .expect("open existing database");
    register_schema(&db, &schema_spec())
        .await
        .expect("register existing table");
    let store = CronStorage::new(db, ScheduleLimits::default());
    let rows = store.list_active().await.expect("read existing rows");
    assert_eq!(
        rows.iter()
            .map(|row| (row.id.get(), row.spec.name.as_str()))
            .collect::<Vec<_>>(),
        [(1, "first"), (2, "second")]
    );
}

#[tokio::test]
async fn shared_sqlite_writer_enforces_foreign_keys() {
    use sc_runtime_db_sqlite::blocking::SqliteWriter;
    use sc_storage::{StorageError, StorageErrorKind, StorageRow, StorageValue};
    struct Child;
    impl StorageRow for Child {
        const TABLE: &'static str = "legacy_child";
        const COLUMNS: &'static [&'static str] = &["id", "parent_id"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![StorageValue::Integer(1), StorageValue::Integer(99)])
        }
        fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
            match values.as_slice() {
                [StorageValue::Integer(1), StorageValue::Integer(99)] => Ok(Self),
                _ => Err(StorageError::new(
                    StorageErrorKind::Other,
                    "TEST.DECODE",
                    "invalid row",
                    false,
                    "inspect",
                )),
            }
        }
    }
    let dir = tempfile::tempdir().expect("temporary directory");
    let path = dir.path().join("cron.db");
    {
        let writer = SqliteWriter::open(&path).expect("fixture writer");
        writer
            .execute("CREATE TABLE legacy_parent (id INTEGER PRIMARY KEY)", &[])
            .expect("parent");
        writer.execute("CREATE TABLE legacy_child (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES legacy_parent(id))", &[]).expect("child");
    }
    let db = SqliteDatabase::open(&path, SqliteOpenOptions::default())
        .await
        .expect("open shared store");
    register_schema(&db, &schema_spec())
        .await
        .expect("register cron schema");
    let error = db
        .write(&Child)
        .await
        .expect_err("missing parent must be refused");
    assert_eq!(error.kind(), StorageErrorKind::Constraint);
}

#[tokio::test]
async fn observer_reports_completed_storage_calls() {
    use sc_cron::{
        NewSchedule, RunOutcome, ScheduleSpec, TestStorageOperation, TestStorageOutcome, Timestamp,
    };
    use std::time::Duration;
    let dir = tempfile::tempdir().expect("temporary directory");
    let db = SqliteDatabase::open(dir.path().join("cron.db"), SqliteOpenOptions::default())
        .await
        .expect("open SQLite");
    register_schema(&db, &schema_spec())
        .await
        .expect("register schema");
    let store = CronStorage::new(db, ScheduleLimits::default());
    let mut observations = store.subscribe_observations();
    let now: Timestamp = "2026-12-03T00:00:00Z".parse().expect("timestamp");
    let next: Timestamp = "2026-12-03T00:01:00Z".parse().expect("timestamp");
    let schedule = NewSchedule {
        spec: ScheduleSpec::new(
            "job",
            "* * * * *",
            Duration::from_secs(1),
            serde_json::json!({}),
        )
        .expect("schedule"),
        jitter: Duration::ZERO,
        next_run_at: next,
    };
    let row = store.create(&schedule, now).await.expect("create");
    assert!(
        store
            .record_run(row.id, row.generation, now, &RunOutcome::Ok)
            .await
            .expect("record")
    );
    observations
        .wait_for(|events| !events.is_empty())
        .await
        .expect("observer alive");
    let observed = observations.borrow_and_update();
    assert_eq!(observed.len(), 1);
    assert_eq!(
        observed[0].operation,
        TestStorageOperation::Run(RunOutcome::Ok)
    );
    assert_eq!(observed[0].id, Some(row.id));
    assert_eq!(observed[0].outcome, TestStorageOutcome::Applied(true));
    assert_eq!(
        store
            .get(row.id)
            .await
            .expect("read")
            .expect("row")
            .last_outcome,
        Some(RunOutcome::Ok)
    );
}
