//! Real SQLite schema registration, using both public feature surfaces.
#![cfg(any(feature = "async", feature = "blocking"))]
use sc_runtime_db_sqlite::SqliteOpenOptions;
use sc_storage::{
    SchemaSpec, StorageEngine as Engine, StorageError, StorageErrorKind, UpgradeStep,
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
const GUARD: Duration = Duration::from_secs(1800);

trait Api {
    async fn register(&self, spec: &SchemaSpec) -> Result<(), StorageError>;
    async fn version(&self, owner: &str) -> Result<Option<String>, StorageError>;
    fn path(&self) -> &Path;
}
fn create(owner: &str, version: &str, table: &str) -> SchemaSpec {
    SchemaSpec::new(owner, version).add_create_statement(
        Engine::Sqlite,
        format!("CREATE TABLE {table} (id INTEGER PRIMARY KEY)"),
    )
}
fn exists(path: &Path, table: &str) -> bool {
    rusqlite::Connection::open(path)
        .unwrap()
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            [table],
            |r| r.get(0),
        )
        .unwrap()
}
fn count(path: &Path, table: &str) -> i64 {
    rusqlite::Connection::open(path)
        .unwrap()
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}
async fn creates_noops_and_upgrades_owners_independently(api: &impl Api) {
    assert_eq!(api.version("jobs").await.unwrap(), None);
    assert!(!exists(api.path(), "schema_versions"));
    let spec = create("jobs", "one", "jobs");
    api.register(&spec).await.unwrap();
    api.register(&spec).await.unwrap(); // Re-executing non-idempotent CREATE would fail.
    api.register(&create("audit", "separate", "audit"))
        .await
        .unwrap();
    let upgrade = SchemaSpec::new("jobs", "three")
        .add_upgrade_step(
            UpgradeStep::new("one", "two")
                .add_statement(Engine::Sqlite, "INSERT INTO jobs VALUES (1)"),
        )
        .add_upgrade_step(
            UpgradeStep::new("two", "three")
                .add_statement(Engine::Sqlite, "INSERT INTO jobs VALUES (2)"),
        );
    api.register(&upgrade).await.unwrap();
    api.register(&upgrade).await.unwrap();
    assert_eq!(api.version("jobs").await.unwrap().as_deref(), Some("three"));
    assert_eq!(
        api.version("audit").await.unwrap().as_deref(),
        Some("separate")
    );
    assert_eq!(api.version("absent").await.unwrap(), None);
    assert_eq!(count(api.path(), "jobs"), 2);
}
async fn unknown_version_and_missing_last_engine_list_leave_database_unchanged(api: &impl Api) {
    api.register(&create("jobs", "unknown", "jobs"))
        .await
        .unwrap();
    let spec = SchemaSpec::new("jobs", "two").add_upgrade_step(
        UpgradeStep::new("one", "two").add_statement(Engine::Sqlite, "DROP TABLE jobs"),
    );
    assert_eq!(
        api.register(&spec).await.unwrap_err().kind(),
        StorageErrorKind::SchemaMismatch
    );
    assert_eq!(
        api.version("jobs").await.unwrap().as_deref(),
        Some("unknown")
    );
    assert!(exists(api.path(), "jobs"));
    let missing = SchemaSpec::new("jobs", "three")
        .add_upgrade_step(
            UpgradeStep::new("unknown", "one")
                .add_statement(Engine::Sqlite, "CREATE TABLE changed (id INTEGER)"),
        )
        .add_upgrade_step(
            UpgradeStep::new("one", "two")
                .add_statement(Engine::Sqlite, "INSERT INTO changed VALUES (1)"),
        )
        .add_upgrade_step(
            UpgradeStep::new("two", "three").add_statement(Engine::Postgres, "finish"),
        );
    assert_eq!(
        api.register(&missing).await.unwrap_err().kind(),
        StorageErrorKind::SchemaMismatch
    );
    assert!(!exists(api.path(), "changed"));
    assert_eq!(
        api.version("jobs").await.unwrap().as_deref(),
        Some("unknown")
    );
}
async fn statement_failure_rolls_back_ddl_and_version(api: &impl Api) {
    api.register(&create("jobs", "one", "jobs")).await.unwrap();
    let upgrade = SchemaSpec::new("jobs", "two").add_upgrade_step(
        UpgradeStep::new("one", "two")
            .add_statement(Engine::Sqlite, "CREATE TABLE transient (id INTEGER)")
            .add_statement(Engine::Sqlite, "INSERT INTO missing_table VALUES (1)"),
    );
    assert!(api.register(&upgrade).await.is_err());
    assert!(!exists(api.path(), "transient"));
    assert_eq!(api.version("jobs").await.unwrap().as_deref(), Some("one"));
}
async fn failed_creation_leaves_no_owner_or_version_table(api: &impl Api) {
    let spec = create("jobs", "one", "jobs")
        .add_create_statement(Engine::Sqlite, "INSERT INTO missing_table VALUES (1)");
    assert!(api.register(&spec).await.is_err());
    assert!(!exists(api.path(), "jobs"));
    assert!(!exists(api.path(), "schema_versions"));
    assert_eq!(api.version("jobs").await.unwrap(), None);
}

#[cfg(feature = "async")]
mod asynchronous {
    use super::*;
    use sc_runtime_db_sqlite::async_impl::SqliteDatabase;
    struct Client(SqliteDatabase, PathBuf);
    impl Api for Client {
        async fn register(&self, spec: &SchemaSpec) -> Result<(), StorageError> {
            sc_storage::register_schema(&self.0, spec).await
        }
        async fn version(&self, owner: &str) -> Result<Option<String>, StorageError> {
            sc_storage::schema_version(&self.0, owner).await
        }
        fn path(&self) -> &Path {
            &self.1
        }
    }
    macro_rules! cases {
        ($($name:ident),+ $(,)?) => {$(
            #[tokio::test]
            async fn $name() {
                tokio::time::timeout(GUARD, async {
                    let dir = tempfile::tempdir().unwrap();
                    let path = dir.path().join("async.db");
                    let db = SqliteDatabase::open(&path, SqliteOpenOptions::default()).await.unwrap();
                    super::$name(&Client(db, path)).await;
                }).await.expect("schema case hang guard");
            }
        )+};
    }
    cases!(
        creates_noops_and_upgrades_owners_independently,
        unknown_version_and_missing_last_engine_list_leave_database_unchanged,
        statement_failure_rolls_back_ddl_and_version,
        failed_creation_leaves_no_owner_or_version_table
    );

    struct Gated<'a> {
        db: &'a SqliteDatabase,
        ready: &'a tokio::sync::Barrier,
        reads: std::sync::atomic::AtomicUsize,
    }
    impl sc_storage::SchemaDriver for Gated<'_> {
        fn engine(&self) -> Engine {
            Engine::Sqlite
        }
        async fn stored_version(&self, owner: &str) -> Result<Option<String>, StorageError> {
            let result = sc_storage::SchemaDriver::stored_version(self.db, owner).await;
            if self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 2 {
                self.ready.wait().await;
            }
            result
        }
        async fn create_schema(&self, spec: &SchemaSpec) -> Result<bool, StorageError> {
            sc_storage::SchemaDriver::create_schema(self.db, spec).await
        }
        async fn run_upgrade_step(
            &self,
            owner: &str,
            step: &UpgradeStep,
        ) -> Result<bool, StorageError> {
            sc_storage::SchemaDriver::run_upgrade_step(self.db, owner, step).await
        }
    }
    #[tokio::test]
    async fn overlapping_registrations_create_once_and_apply_each_step_once() {
        tokio::time::timeout(GUARD, async {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("overlap.db");
            let db = SqliteDatabase::open(&path, SqliteOpenOptions::default())
                .await
                .unwrap();
            let gate = tokio::sync::Barrier::new(2);
            let gated = Gated {
                db: &db,
                ready: &gate,
                reads: Default::default(),
            };
            let spec = create("jobs", "one", "jobs");
            let (a, b) = tokio::join!(
                sc_storage::register_schema(&gated, &spec),
                sc_storage::register_schema(&gated, &spec)
            );
            a.unwrap();
            b.unwrap();
            gated.reads.store(0, std::sync::atomic::Ordering::SeqCst);
            let step = SchemaSpec::new("jobs", "three")
                .add_upgrade_step(
                    UpgradeStep::new("one", "two")
                        .add_statement(Engine::Sqlite, "INSERT INTO jobs VALUES (1)"),
                )
                .add_upgrade_step(
                    UpgradeStep::new("two", "three")
                        .add_statement(Engine::Sqlite, "INSERT INTO jobs VALUES (2)"),
                );
            let (a, b) = tokio::join!(
                sc_storage::register_schema(&gated, &step),
                sc_storage::register_schema(&gated, &step)
            );
            a.unwrap();
            b.unwrap();
            assert_eq!(count(&path, "jobs"), 2);
            assert_eq!(
                sc_storage::schema_version(&db, "jobs")
                    .await
                    .unwrap()
                    .as_deref(),
                Some("three")
            );
        })
        .await
        .expect("overlap hang guard");
    }
    #[tokio::test]
    async fn overlapping_different_owners_create_the_shared_table_once() {
        tokio::time::timeout(GUARD, async {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("owners.db");
            let db = SqliteDatabase::open(&path, SqliteOpenOptions::default())
                .await
                .unwrap();
            let gate = tokio::sync::Barrier::new(2);
            let gated = Gated {
                db: &db,
                ready: &gate,
                reads: Default::default(),
            };
            let a = create("jobs", "one", "jobs");
            let b = create("audit", "two", "audit");
            let (a, b) = tokio::join!(
                sc_storage::register_schema(&gated, &a),
                sc_storage::register_schema(&gated, &b)
            );
            a.unwrap();
            b.unwrap();
            assert_eq!(
                sc_storage::schema_version(&db, "jobs")
                    .await
                    .unwrap()
                    .as_deref(),
                Some("one")
            );
            assert_eq!(
                sc_storage::schema_version(&db, "audit")
                    .await
                    .unwrap()
                    .as_deref(),
                Some("two")
            );
        })
        .await
        .expect("owner overlap hang guard");
    }
}

#[cfg(feature = "blocking")]
mod blocking {
    use super::*;
    use sc_runtime_db_sqlite::blocking::SqliteDatabase;
    struct Client(SqliteDatabase, PathBuf);
    impl Api for Client {
        async fn register(&self, spec: &SchemaSpec) -> Result<(), StorageError> {
            sc_storage::blocking::register_schema(&self.0, spec)
        }
        async fn version(&self, owner: &str) -> Result<Option<String>, StorageError> {
            sc_storage::blocking::schema_version(&self.0, owner)
        }
        fn path(&self) -> &Path {
            &self.1
        }
    }
    fn ready<R>(future: impl std::future::Future<Output = R>) -> R {
        use std::task::{Context, Poll, Waker};
        match std::pin::pin!(future)
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("blocking API suspended"),
        }
    }
    fn on_thread(body: impl FnOnce() + Send + 'static) {
        let (done, completed) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            body();
            let _ = done.send(());
        });
        completed
            .recv_timeout(GUARD)
            .expect("blocking schema hang guard");
        worker.join().unwrap();
    }
    macro_rules! cases {
        ($($name:ident),+ $(,)?) => {$(
            #[test]
            fn $name() {
                on_thread(|| {
                    assert!(tokio::runtime::Handle::try_current().is_err());
                    let dir = tempfile::tempdir().unwrap();
                    let path = dir.path().join("blocking.db");
                    let db = SqliteDatabase::open(&path, SqliteOpenOptions::default()).unwrap();
                    ready(super::$name(&Client(db, path)));
                });
            }
        )+};
    }
    cases!(
        creates_noops_and_upgrades_owners_independently,
        unknown_version_and_missing_last_engine_list_leave_database_unchanged,
        statement_failure_rolls_back_ddl_and_version,
        failed_creation_leaves_no_owner_or_version_table
    );
}
