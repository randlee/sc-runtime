use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use schema::{
    EngineMembership, EngineStore, MAX_PAIRING_ROWS, Membership, OpenConfig, RowRecord, StoreError,
    TableName, check_read_limit, check_write_limit,
};
use store_adaptor::{Rollup, TableFlags, copy_shared_rows};

#[path = "../../schema/tests/common/mod.rs"]
mod schema_membership;

fn asymmetric_membership() -> Membership {
    Membership::try_new(
        vec!["widgets".into()],
        BTreeMap::from([
            (
                "sqlite".into(),
                EngineMembership::new(vec!["local_notes".into()], vec!["widgets.host_id".into()]),
            ),
            (
                "postgres".into(),
                EngineMembership::new(vec!["remote_audit".into()], Vec::new()),
            ),
            (
                "mysql".into(),
                EngineMembership::new(vec!["remote_audit".into()], Vec::new()),
            ),
        ]),
    )
    .expect("asymmetric membership")
}

struct MemoryStore {
    rows: Mutex<Vec<RowRecord>>,
    reads: Mutex<u32>,
    writes: Mutex<u32>,
    fail_read: Option<sc_error::Error>,
    fail_write: Option<sc_error::Error>,
}

impl MemoryStore {
    fn with_rows(rows: Vec<RowRecord>) -> Self {
        Self {
            rows: Mutex::new(rows),
            reads: Mutex::new(0),
            writes: Mutex::new(0),
            fail_read: None,
            fail_write: None,
        }
    }

    fn failing_read(code: StoreError, message: &'static str) -> Self {
        let mut store = Self::with_rows(Vec::new());
        store.fail_read = Some(sc_error::Error::from(code).with_message(message));
        store
    }

    fn failing_write(rows: Vec<RowRecord>, code: StoreError, message: &'static str) -> Self {
        let mut store = Self::with_rows(rows);
        store.fail_write = Some(sc_error::Error::from(code).with_message(message));
        store
    }

    fn read_count(&self) -> u32 {
        *self.reads.lock().expect("reads")
    }

    fn write_count(&self) -> u32 {
        *self.writes.lock().expect("writes")
    }

    fn tables(&self) -> Vec<String> {
        let rows = self.rows.lock().expect("rows");
        let mut names: Vec<String> = rows
            .iter()
            .map(|row| row.table.as_str().to_owned())
            .collect();
        names.sort();
        names.dedup();
        names
    }
}

impl EngineStore for MemoryStore {
    async fn open(_cfg: &OpenConfig) -> Result<Self, sc_error::Error> {
        Ok(Self::with_rows(Vec::new()))
    }

    fn read_rows(
        &self,
        table: &TableName,
    ) -> impl std::future::Future<Output = Result<Vec<RowRecord>, sc_error::Error>> + Send {
        let result = if let Some(error) = &self.fail_read {
            Err(error.clone())
        } else {
            *self.reads.lock().expect("reads") += 1;
            let matched: Vec<_> = self
                .rows
                .lock()
                .expect("rows")
                .iter()
                .filter(|row| &row.table == table)
                .cloned()
                .collect();
            check_read_limit(table, matched.len()).map(|()| matched)
        };
        async move { result }
    }

    fn write_rows(
        &self,
        table: &TableName,
        rows: &[RowRecord],
    ) -> impl std::future::Future<Output = Result<(), sc_error::Error>> + Send {
        let result = if let Some(error) = &self.fail_write {
            Err(error.clone())
        } else if let Err(err) = check_write_limit(rows) {
            Err(err)
        } else if rows.iter().any(|row| &row.table != table) {
            Err(schema::query().with_message("row table does not match the destination table"))
        } else {
            self.rows.lock().expect("rows").extend(rows.iter().cloned());
            *self.writes.lock().expect("writes") += 1;
            Ok(())
        };
        async move { result }
    }
}

fn rows_count_json(row_count: usize) -> String {
    let mut s = String::with_capacity(9 + row_count.to_string().len());
    s.push('{');
    s.push_str("\"rows\":");
    s.push_str(&row_count.to_string());
    s.push('}');
    s
}

fn row(table: &str, payload: &str) -> RowRecord {
    RowRecord {
        table: TableName::new(table).expect("table"),
        payload: payload.as_bytes().to_vec(),
    }
}

struct CountRows;

impl Rollup for CountRows {
    fn rollup(&self, host_rows: &[RowRecord], _one_sided_columns: &[String]) -> Vec<RowRecord> {
        let table = host_rows
            .first()
            .map(|row| row.table.clone())
            .unwrap_or_else(TableName::widgets);
        vec![row(table.as_str(), &rows_count_json(host_rows.len()))]
    }
}

struct KeepRows;

impl Rollup for KeepRows {
    fn rollup(&self, host_rows: &[RowRecord], _one_sided_columns: &[String]) -> Vec<RowRecord> {
        host_rows.to_vec()
    }
}

struct SeenColumns {
    seen: Mutex<Vec<String>>,
}

impl Rollup for SeenColumns {
    fn rollup(&self, host_rows: &[RowRecord], one_sided_columns: &[String]) -> Vec<RowRecord> {
        *self.seen.lock().expect("seen") = one_sided_columns.to_vec();
        host_rows.to_vec()
    }
}

#[test]
fn template_membership_agrees_with_the_shared_widget_layout() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../schema/membership.toml");
    let text = std::fs::read_to_string(path).expect("membership.toml");
    let membership = schema_membership::membership_from_toml(&text).expect("membership");
    let mut expected = vec!["widgets".to_owned()];
    if Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../store-sqlite/migrations/0002_ai.sql")
        .is_file()
    {
        expected.extend(
            [
                "sc_ai_sessions",
                "sc_ai_runs",
                "sc_ai_events",
                "sc_ai_approvals",
            ]
            .map(str::to_owned),
        );
    }
    assert_eq!(membership.shared(), expected);
    assert!(membership.only_in().is_empty());
}

#[test]
fn table_flags_follow_asymmetric_membership() {
    let membership = asymmetric_membership();
    let flags = TableFlags::from_membership(&membership, "postgres").expect("flags");
    assert_eq!(flags.sqlite_only, vec!["local_notes".to_owned()]);
    assert_eq!(flags.remote_only, vec!["remote_audit".to_owned()]);
    assert_eq!(flags.column_on_one_side, vec!["widgets.host_id".to_owned()]);
    assert_eq!(membership.shared(), &["widgets".to_owned()]);
}

#[test]
fn mysql_remote_uses_the_same_one_sided_table() {
    let membership = asymmetric_membership();
    let flags = TableFlags::from_membership(&membership, "mysql").expect("flags");
    assert_eq!(flags.sqlite_only, vec!["local_notes".to_owned()]);
    assert_eq!(flags.remote_only, vec!["remote_audit".to_owned()]);
    assert_eq!(flags.column_on_one_side, vec!["widgets.host_id".to_owned()]);
}

#[test]
fn flags_take_columns_from_the_selected_remote_engine() {
    let mut only_in = BTreeMap::new();
    only_in.insert(
        "sqlite".to_owned(),
        EngineMembership::new(Vec::new(), vec!["widgets.host_id".to_owned()]),
    );
    only_in.insert(
        "postgres".to_owned(),
        EngineMembership::new(
            vec!["pg_audit".to_owned()],
            vec!["widgets.region".to_owned()],
        ),
    );
    only_in.insert(
        "mysql".to_owned(),
        EngineMembership::new(
            vec!["my_audit".to_owned()],
            vec!["widgets.shard".to_owned()],
        ),
    );
    let membership = Membership::try_new(vec!["widgets".to_owned()], only_in).expect("membership");
    let postgres = TableFlags::from_membership(&membership, "postgres").expect("flags");
    assert_eq!(postgres.remote_only, vec!["pg_audit".to_owned()]);
    assert_eq!(
        postgres.column_on_one_side,
        vec!["widgets.host_id".to_owned(), "widgets.region".to_owned()]
    );
    let mysql = TableFlags::from_membership(&membership, "mysql").expect("flags");
    assert_eq!(mysql.remote_only, vec!["my_audit".to_owned()]);
    assert_eq!(
        mysql.column_on_one_side,
        vec!["widgets.host_id".to_owned(), "widgets.shard".to_owned()]
    );
}

#[test]
fn duplicate_one_sided_column_is_named_once() {
    let mut only_in = BTreeMap::new();
    only_in.insert(
        "sqlite".to_owned(),
        EngineMembership::new(Vec::new(), vec!["widgets.host_id".to_owned()]),
    );
    only_in.insert(
        "postgres".to_owned(),
        EngineMembership::new(Vec::new(), vec!["widgets.host_id".to_owned()]),
    );
    let membership = Membership::try_new(vec!["widgets".to_owned()], only_in).expect("membership");
    let flags = TableFlags::from_membership(&membership, "postgres").expect("flags");
    assert_eq!(flags.column_on_one_side, vec!["widgets.host_id".to_owned()]);
}

#[test]
fn empty_membership_names_nothing_one_sided() {
    let flags = TableFlags::from_membership(&Membership::empty(), "postgres").expect("flags");
    assert!(flags.sqlite_only.is_empty());
    assert!(flags.remote_only.is_empty());
    assert!(flags.column_on_one_side.is_empty());
    assert!(flags.ensure_shared_table("widgets").is_ok());
}

#[tokio::test]
async fn copy_shared_rows_moves_one_table_between_doubles() {
    let source = MemoryStore::with_rows(vec![
        row("widgets", r#"{"id":"w1","name":"bolt"}"#),
        row("local_notes", r#"{"note":"keep"}"#),
    ]);
    let dest = MemoryStore::with_rows(vec![row("remote_audit", r#"{"id":"a1"}"#)]);
    let flags = TableFlags::from_membership(&Membership::empty(), "postgres").expect("flags");
    copy_shared_rows(
        &source,
        &dest,
        &TableName::new("widgets").expect("table"),
        &flags,
        &KeepRows,
    )
    .await
    .expect("copy");
    let copied = dest
        .read_rows(&TableName::new("widgets").expect("table"))
        .await
        .expect("read dest");
    assert_eq!(copied, vec![row("widgets", r#"{"id":"w1","name":"bolt"}"#)]);
    assert_eq!(
        dest.tables(),
        vec!["remote_audit".to_owned(), "widgets".to_owned()]
    );
    let notes = dest
        .read_rows(&TableName::new("local_notes").expect("table"))
        .await
        .expect("notes");
    assert!(notes.is_empty());
}

#[tokio::test]
async fn copy_shared_rows_refuses_one_sided_tables() {
    let flags = TableFlags::from_membership(&asymmetric_membership(), "postgres").expect("flags");
    let source = MemoryStore::with_rows(vec![
        row("widgets", r#"{"id":"w1","name":"bolt"}"#),
        row("local_notes", r#"{"note":"keep"}"#),
        row("remote_audit", r#"{"id":"a1"}"#),
    ]);
    let dest = MemoryStore::with_rows(Vec::new());

    copy_shared_rows(
        &source,
        &dest,
        &TableName::new("widgets").expect("table"),
        &flags,
        &KeepRows,
    )
    .await
    .expect("shared");
    let copied = dest
        .read_rows(&TableName::new("widgets").expect("table"))
        .await
        .expect("widgets");
    assert_eq!(copied.len(), 1);

    for table in ["local_notes", "remote_audit"] {
        let name = TableName::new(table).expect("table");
        let err = copy_shared_rows(&source, &dest, &name, &flags, &KeepRows)
            .await
            .expect_err(table);
        assert_eq!(StoreError::of(&err), Some(StoreError::RowNotFound {}));
        assert!(!err.fields().hints.join(" ").is_empty());
    }
    assert_eq!(dest.write_count(), 1);
    assert!(
        dest.read_rows(&TableName::new("local_notes").expect("table"))
            .await
            .expect("local")
            .is_empty()
    );
}

#[tokio::test]
async fn copy_shared_rows_propagates_store_errors_without_a_partial_write() {
    let flags = TableFlags::from_membership(&Membership::empty(), "mysql").expect("flags");
    let source = MemoryStore::failing_read(StoreError::RowNotFound {}, "unknown table extra");
    let dest = MemoryStore::with_rows(Vec::new());
    let err = copy_shared_rows(
        &source,
        &dest,
        &TableName::new("extra").expect("table"),
        &flags,
        &KeepRows,
    )
    .await
    .expect_err("read");
    assert_eq!(StoreError::of(&err), Some(StoreError::RowNotFound {}));
    assert_eq!(dest.write_count(), 0);

    let source = MemoryStore::with_rows(vec![row("widgets", r#"{"id":"w1"}"#)]);
    let mut dest = MemoryStore::with_rows(Vec::new());
    dest.fail_write = Some(sc_storage::codes::timeout("pool acquire timed out"));
    let err = copy_shared_rows(
        &source,
        &dest,
        &TableName::new("widgets").expect("table"),
        &flags,
        &KeepRows,
    )
    .await
    .expect_err("write");
    assert_eq!(err.code(), sc_storage::codes::TIMEOUT);
    assert!(
        sc_storage::StorageError::of(&err)
            .expect("storage timeout")
            .retryable()
    );
    assert_eq!(dest.write_count(), 0);
    assert!(
        dest.read_rows(&TableName::new("widgets").expect("table"))
            .await
            .expect("dest")
            .is_empty()
    );
}

#[tokio::test]
async fn copy_shared_rows_rejects_a_source_over_the_pairing_bound() {
    let flags = TableFlags::from_membership(&Membership::empty(), "postgres").expect("flags");
    let rows = (0..=MAX_PAIRING_ROWS)
        .map(|index| {
            let mut payload = String::from("{\"id\":\"w");
            payload.push_str(&index.to_string());
            payload.push_str("\"}");
            row("widgets", &payload)
        })
        .collect();
    let source = MemoryStore::with_rows(rows);
    let remote = MemoryStore::with_rows(Vec::new());

    let error = copy_shared_rows(&source, &remote, &TableName::widgets(), &flags, &KeepRows)
        .await
        .expect_err("over-bound source");

    assert_eq!(StoreError::of(&error), Some(StoreError::Query {}));
    assert!(error.message().contains(&MAX_PAIRING_ROWS.to_string()));
    assert_eq!(remote.write_count(), 0);
}

#[tokio::test]
async fn copy_shared_rows_writes_the_consumer_rollup() {
    let flags = TableFlags::from_membership(&asymmetric_membership(), "postgres").expect("flags");
    let host = MemoryStore::with_rows(vec![
        row("widgets", r#"{"id":"w1","name":"bolt"}"#),
        row("widgets", r#"{"id":"w2","name":"nut"}"#),
        row("local_notes", r#"{"note":"stay"}"#),
    ]);
    let remote = MemoryStore::with_rows(Vec::new());
    copy_shared_rows(
        &host,
        &remote,
        &TableName::new("widgets").expect("table"),
        &flags,
        &CountRows,
    )
    .await
    .expect("aggregate");
    let aggregated = remote
        .read_rows(&TableName::new("widgets").expect("table"))
        .await
        .expect("remote");
    assert_eq!(aggregated, vec![row("widgets", r#"{"rows":2}"#)]);
    let host_rows = host
        .read_rows(&TableName::new("widgets").expect("table"))
        .await
        .expect("host");
    assert_eq!(host_rows.len(), 2);
    assert_eq!(remote.write_count(), 1);
    assert!(
        remote
            .read_rows(&TableName::new("local_notes").expect("table"))
            .await
            .expect("notes")
            .is_empty()
    );
}

#[tokio::test]
async fn rollup_refuses_one_sided_tables_before_reading() {
    let flags = TableFlags::from_membership(&asymmetric_membership(), "mysql").expect("flags");
    let host = MemoryStore::failing_read(StoreError::Query {}, "should not be read");
    let remote =
        MemoryStore::failing_write(Vec::new(), StoreError::Query {}, "should not be written");
    for table in ["local_notes", "remote_audit"] {
        let name = TableName::new(table).expect("table");
        let err = copy_shared_rows(&host, &remote, &name, &flags, &CountRows)
            .await
            .expect_err(table);
        assert_eq!(StoreError::of(&err), Some(StoreError::RowNotFound {}));
        assert!(err.to_string().contains(table));
    }
    assert_eq!(host.read_count(), 0);
    assert_eq!(remote.write_count(), 0);
}

#[tokio::test]
async fn move_paths_pass_one_sided_columns_to_rollup() {
    let flags = TableFlags::from_membership(&asymmetric_membership(), "postgres").expect("flags");
    assert_eq!(flags.column_on_one_side, vec!["widgets.host_id".to_owned()]);
    let host = MemoryStore::with_rows(vec![row(
        "widgets",
        r#"{"id":"w1","name":"bolt","host_id":"h1"}"#,
    )]);
    let rollup = SeenColumns {
        seen: Mutex::new(Vec::new()),
    };

    let remote = MemoryStore::with_rows(Vec::new());
    copy_shared_rows(
        &host,
        &remote,
        &TableName::new("widgets").expect("table"),
        &flags,
        &rollup,
    )
    .await
    .expect("copy");
    assert_eq!(
        rollup.seen.lock().expect("seen").as_slice(),
        flags.column_on_one_side.as_slice()
    );
    let copied = remote
        .read_rows(&TableName::new("widgets").expect("table"))
        .await
        .expect("copied");
    assert_eq!(copied.len(), 1);

    let remote = MemoryStore::with_rows(Vec::new());
    copy_shared_rows(
        &host,
        &remote,
        &TableName::new("widgets").expect("table"),
        &flags,
        &rollup,
    )
    .await
    .expect("aggregate");
    assert_eq!(
        rollup.seen.lock().expect("seen").as_slice(),
        flags.column_on_one_side.as_slice()
    );
    let aggregated = remote
        .read_rows(&TableName::new("widgets").expect("table"))
        .await
        .expect("remote");
    assert_eq!(aggregated, copied);
}

#[tokio::test]
async fn empty_host_still_writes_the_rollup() {
    let flags = TableFlags::from_membership(&Membership::empty(), "postgres").expect("flags");
    let host = MemoryStore::with_rows(Vec::new());
    let remote = MemoryStore::with_rows(Vec::new());
    copy_shared_rows(
        &host,
        &remote,
        &TableName::new("widgets").expect("table"),
        &flags,
        &CountRows,
    )
    .await
    .expect("empty host");
    let aggregated = remote
        .read_rows(&TableName::new("widgets").expect("table"))
        .await
        .expect("remote");
    assert_eq!(aggregated, vec![row("widgets", r#"{"rows":0}"#)]);
}

#[test]
fn manifest_depends_on_schema_and_only_layout_stores() {
    let manifest = include_str!("../Cargo.toml");
    let runtime = manifest
        .split("[dev-dependencies]")
        .next()
        .expect("dependencies");
    assert!(runtime.contains("schema"), "{runtime}");
    assert!(!manifest.contains("sqlx"), "{manifest}");
    let stores: Vec<_> = ["store-sqlite", "store-postgres", "store-mysql"]
        .into_iter()
        .filter(|name| {
            runtime.lines().any(|line| {
                let line = line.trim_start();
                line.starts_with(&format!("{name} =")) || line.starts_with(&format!("{name}="))
            })
        })
        .collect();
    // The checkout crate names no store. A rendered layout depends on SQLite
    // and one remote store.
    assert!(
        stores.is_empty()
            || stores == ["store-sqlite", "store-postgres"]
            || stores == ["store-sqlite", "store-mysql"],
        "{stores:?}\n{runtime}"
    );
}

#[tokio::test]
async fn paired_delete_retries_after_sqlite_failure_without_requiring_remote_row() {
    use std::cell::Cell;
    let remote = Cell::new(true);
    let sqlite = Cell::new(true);
    let fail_sqlite = Cell::new(true);
    let remote_calls = Cell::new(0);
    let remote_delete = || async {
        remote_calls.set(remote_calls.get() + 1);
        Ok(remote.replace(false))
    };
    let sqlite_delete = || async {
        if fail_sqlite.replace(false) {
            return Err(schema::query().with_message("controlled sqlite failure"));
        }
        Ok(sqlite.replace(false))
    };
    let error = store_adaptor::delete_paired(remote_delete(), sqlite_delete())
        .await
        .unwrap_err();
    assert_eq!(StoreError::of(&error), Some(StoreError::Query {}));
    assert!(!remote.get());
    assert!(sqlite.get());
    assert!(
        store_adaptor::delete_paired(remote_delete(), sqlite_delete())
            .await
            .unwrap()
    );
    assert_eq!(remote_calls.get(), 2);
    assert!(!sqlite.get());
    assert!(
        !store_adaptor::delete_paired(remote_delete(), sqlite_delete())
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn paired_delete_does_not_poll_sqlite_after_remote_failure() {
    use std::cell::Cell;
    let sqlite_called = Cell::new(false);
    let remote = async { Err(schema::connection().with_message("controlled remote failure")) };
    let sqlite = async {
        sqlite_called.set(true);
        Ok(true)
    };
    let error = store_adaptor::delete_paired(remote, sqlite)
        .await
        .unwrap_err();
    assert_eq!(StoreError::of(&error), Some(StoreError::Connection {}));
    assert!(!sqlite_called.get());
}
