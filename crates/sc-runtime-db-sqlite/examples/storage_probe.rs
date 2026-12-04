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
impl StorageRow for Record {
    const TABLE: &'static str = "probe_messages";
    const COLUMNS: &'static [&'static str] = &["key", "team", "agent", "envelope"];
    const KEY_COLUMNS: &'static [&'static str] = &["key"];
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok([&self.key, &self.team, &self.agent, &self.envelope]
            .map(|x| V::Text(x.clone()))
            .into())
    }
    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 4]>::try_from(values) {
            Ok(
                [
                    V::Text(key),
                    V::Text(team),
                    V::Text(agent),
                    V::Text(envelope),
                ],
            ) => Ok(Self {
                key,
                team,
                agent,
                envelope,
            }),
            _ => Err(StorageError::invalid_value("benchmark row")),
        }
    }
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
    async fn write(&self, row: &Record) -> Result<(), Error> {
        self.0.write(row).await?;
        Ok(())
    }
    async fn transaction(&self, rows: Vec<Record>) -> Result<(), Error> {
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
            "crates/sc-runtime-db-sqlite/src/shared_db.rs",
            include_str!("../src/shared_db.rs"),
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
