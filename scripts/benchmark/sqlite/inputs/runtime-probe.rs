//! Storage calls only; both sides include the same workload module.
mod workload;
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{
    AtomicStorage, Storage, StorageError, StorageRow, StorageValue as V, TransactionMode,
    TransactionSpec,
};
use std::{path::Path, sync::Arc};
use workload::{Error, Record, Store};
#[derive(Clone)]
struct Row([String; 4]);
fn row(record: &Record) -> Row {
    let envelope = serde_json::json!({
        "from": "capacity-direct-agent", "text": record.text,
        "timestamp": record.timestamp.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
        "read": false,
        "source_team": record.team, "requires_ack": false
    });
    Row([
        record.key.clone(),
        record.team.clone(),
        record.agent.clone(),
        envelope.to_string(),
    ])
}
impl StorageRow for Row {
    const TABLE: &'static str = "probe_messages";
    const COLUMNS: &'static [&'static str] = &["key", "team", "agent", "envelope"];
    const KEY_COLUMNS: &'static [&'static str] = &["key"];
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(self.0.iter().cloned().map(V::Text).collect())
    }
    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        let strings = values
            .into_iter()
            .map(|value| match value {
                V::Text(text) => Ok(text),
                _ => Err(row_error("benchmark text column")),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self(
            strings
                .try_into()
                .map_err(|_| row_error("benchmark row width"))?,
        ))
    }
}
fn row_error(message: &str) -> StorageError {
    StorageError::new(
        sc_storage::StorageErrorKind::SchemaMismatch,
        "BENCH.ROW",
        message,
        false,
        "Check the benchmark row schema.",
    )
}
struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}
#[derive(Clone)]
struct Database(SharedDb);
impl Store for Database {
    fn open(path: &Path) -> Result<Self, Error> {
        rusqlite::Connection::open(path)?.execute_batch(
            "CREATE TABLE probe_messages(key TEXT PRIMARY KEY,team TEXT,agent TEXT,envelope TEXT)",
        )?;
        Ok(Self(SharedDb::new(
            path,
            Arc::new(Observer),
            SharedReadPoolConfig::default(),
        )?))
    }
    async fn write(&self, record: &Record) -> Result<(), Error> {
        self.0.write(&row(record)).await?;
        Ok(())
    }
    async fn transaction(&self, rows: Vec<Record>) -> Result<(), Error> {
        let rows: Vec<_> = rows.iter().map(row).collect();
        self.0
            .transaction(
                &TransactionSpec::new("probe", TransactionMode::ReadWrite),
                |tx| {
                    let rows = rows.clone();
                    Box::pin(async move {
                        for row in &rows {
                            tx.write(row).await?;
                        }
                        Ok(())
                    })
                },
            )
            .await?;
        Ok(())
    }
    fn source() -> (&'static str, &'static str) {
        (
            "crates/sc-runtime-db-sqlite/src/copied/shared_db.rs",
            include_str!("@SOURCE@/crates/sc-runtime-db-sqlite/src/copied/shared_db.rs"),
        )
    }
    fn rows(path: &Path) -> Result<u64, Error> {
        Ok(rusqlite::Connection::open(path)?
            .query_row("SELECT count(*) FROM probe_messages", [], |row| {
                row.get::<_, i64>(0)
            })?
            .try_into()?)
    }
}
#[tokio::main]
async fn main() -> Result<(), Error> {
    workload::entry::<Database>().await
}
