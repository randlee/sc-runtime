//! Gates both registrations after their initial read, before either can write.
#![cfg(feature = "blocking")]
use sc_runtime_db_sqlite::{SqliteOpenOptions, blocking::SqliteDatabase};
use sc_storage::{
    SchemaSpec, StorageEngine as Engine, StorageError, UpgradeStep,
    blocking::{SchemaDriver, register_schema, schema_version},
};
use std::{
    sync::{Mutex, mpsc},
    time::Duration,
};
const GUARD: Duration = Duration::from_secs(1800);
struct Gated {
    db: SqliteDatabase,
    entered: mpsc::Sender<()>,
    release: Mutex<mpsc::Receiver<()>>,
    gated: std::sync::atomic::AtomicBool,
}
impl SchemaDriver for Gated {
    fn engine(&self) -> Engine {
        Engine::Sqlite
    }
    fn stored_version(&self, owner: &str) -> Result<Option<String>, StorageError> {
        let version = self.db.stored_version(owner);
        if self.gated.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return version;
        }
        self.entered.send(()).unwrap();
        self.release
            .lock()
            .unwrap()
            .recv_timeout(GUARD)
            .expect("registration read release");
        version
    }
    fn create_schema(&self, spec: &SchemaSpec) -> Result<bool, StorageError> {
        self.db.create_schema(spec)
    }
    fn run_upgrade_step(&self, owner: &str, step: &UpgradeStep) -> Result<bool, StorageError> {
        self.db.run_upgrade_step(owner, step)
    }
}
fn spec(owner: &str, table: &str) -> SchemaSpec {
    SchemaSpec::new(owner, "one").add_create_statement(
        Engine::Sqlite,
        format!("CREATE TABLE {table} (id INTEGER PRIMARY KEY)"),
    )
}
fn overlap(db: &SqliteDatabase, specs: [SchemaSpec; 2]) {
    let (entered, observed) = mpsc::channel();
    let (finished, results) = mpsc::channel();
    let mut releases = Vec::new();
    let mut workers = Vec::new();
    for spec in specs {
        let (release, released) = mpsc::channel();
        releases.push(release);
        let driver = Gated {
            db: db.clone(),
            entered: entered.clone(),
            release: Mutex::new(released),
            gated: Default::default(),
        };
        let finished = finished.clone();
        workers.push(std::thread::spawn(move || {
            let result = register_schema(&driver, &spec);
            let _ = finished.send(result);
        }));
    }
    drop(entered);
    drop(finished);
    for _ in 0..2 {
        observed
            .recv_timeout(GUARD)
            .expect("both registrations read the start version");
    }
    for release in releases {
        release.send(()).unwrap();
    }
    for _ in 0..2 {
        results
            .recv_timeout(GUARD)
            .expect("registration completion")
            .unwrap();
    }
    for worker in workers {
        worker.join().unwrap();
    }
}
#[test]
fn same_owner_create_and_upgrade_overlap_without_a_runtime() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("same.db");
    let db = SqliteDatabase::open(&path, SqliteOpenOptions::default()).unwrap();
    overlap(&db, [spec("jobs", "jobs"), spec("jobs", "jobs")]);
    let upgrade = SchemaSpec::new("jobs", "three")
        .add_upgrade_step(
            UpgradeStep::new("one", "two")
                .add_statement(Engine::Sqlite, "INSERT INTO jobs VALUES (1)"),
        )
        .add_upgrade_step(
            UpgradeStep::new("two", "three")
                .add_statement(Engine::Sqlite, "INSERT INTO jobs VALUES (2)"),
        );
    overlap(&db, [upgrade.clone(), upgrade]);
    assert_eq!(
        schema_version(&db, "jobs").unwrap().as_deref(),
        Some("three")
    );
    let count: i64 = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM jobs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
}
#[test]
fn different_owner_creations_overlap_on_an_empty_database() {
    let directory = tempfile::tempdir().unwrap();
    let db = SqliteDatabase::open(
        directory.path().join("different.db"),
        SqliteOpenOptions::default(),
    )
    .unwrap();
    overlap(&db, [spec("jobs", "jobs"), spec("audit", "audit")]);
    assert_eq!(schema_version(&db, "jobs").unwrap().as_deref(), Some("one"));
    assert_eq!(
        schema_version(&db, "audit").unwrap().as_deref(),
        Some("one")
    );
}
