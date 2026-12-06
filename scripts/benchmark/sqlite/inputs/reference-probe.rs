//! Copy beside workload/mod.rs into the pinned atm-storage-rusqlite examples.
mod workload;
use atm_storage::{Message, MessageEnvelope, MessageKey};
use atm_storage_rusqlite::SqliteStorageBackend;
use std::{path::Path, sync::Arc};
use workload::{Error, Record, Store};
fn message(row: &Record) -> Result<Message, Error> {
    Ok(Message {
        team: row.team.parse()?,
        agent: row.agent.parse()?,
        message_key: MessageKey::new(row.key.clone())?,
        // atm-core 08db61f4 atm-daemon-benchmark.rs:349-378 builds this directly.
        envelope: MessageEnvelope {
            from: "capacity-direct-agent".parse()?,
            source_chat_id: None,
            text: row.text.clone(),
            timestamp: row.timestamp.into(),
            read: false,
            source_team: Some(row.team.parse()?),
            destination_chat_id: None,
            summary: None,
            message_id: None,
            requires_ack: false,
            pending_ack_at: None,
            acknowledged_at: None,
            acknowledges_message_id: None,
            parent_message_id: None,
            thread_mode: None,
            expires_at: None,
            task_id: None,
            placement: None,
            task_op: None,
            task_complete: None,
            extra: serde_json::Map::new(),
        },
    })
}
#[derive(Clone)]
struct Database(Arc<SqliteStorageBackend>);
impl Store for Database {
    fn open(path: &Path) -> Result<Self, Error> {
        Ok(Self(Arc::new(SqliteStorageBackend::new(path)?)))
    }
    async fn write(&self, row: &Record) -> Result<(), Error> {
        if self
            .0
            .async_message_store()
            .save_message_if_absent_async(message(row)?)
            .await?
            .is_some()
        {
            return Err("duplicate message".into());
        }
        Ok(())
    }
    async fn transaction(&self, rows: Vec<Record>) -> Result<(), Error> {
        let messages = rows.iter().map(message).collect::<Result<Vec<_>, _>>()?;
        let store = self.0.message_store();
        // The matching public operation is synchronous; keep it off Tokio workers.
        tokio::task::spawn_blocking(move || store.save_messages_atomically(&messages)).await??;
        Ok(())
    }
    fn rows(path: &Path) -> Result<u64, Error> {
        Ok(rusqlite::Connection::open(path)?
            .query_row("SELECT count(*) FROM mail_messages", [], |row| {
                row.get::<_, i64>(0)
            })?
            .try_into()?)
    }
    fn source() -> (&'static str, &'static str) {
        (
            "crates/atm-storage-rusqlite/src/shared_db.rs",
            include_str!("@SOURCE@/crates/atm-storage-rusqlite/src/shared_db.rs"),
        )
    }
}
#[tokio::main]
async fn main() -> Result<(), Error> {
    workload::entry::<Database>().await
}
