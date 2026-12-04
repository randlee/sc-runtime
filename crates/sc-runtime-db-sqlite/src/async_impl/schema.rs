//! Schema operations use the same writer actor as typed row operations.
use super::{SqliteDatabase, submit};
use crate::{
    SqliteWriterError,
    batch::Job,
    reply::{ReplySlot, Sender},
    schema::{Change, Work, schema_error},
};
use sc_storage::{SchemaDriver, SchemaSpec, StorageEngine, StorageError};
use tokio::sync::oneshot;

impl SchemaDriver for SqliteDatabase {
    fn engine(&self) -> StorageEngine {
        StorageEngine::Sqlite
    }
    async fn stored_version(&self, owner: &str) -> Result<Option<String>, StorageError> {
        let owner = owner.to_owned();
        self.schema_call(|reply| Work::Version(owner, reply)).await
    }
    async fn create_schema(&self, spec: &SchemaSpec) -> Result<bool, StorageError> {
        let change = Change(spec.clone());
        self.schema_call(|reply| Work::Apply(change, reply)).await?
    }
}
impl SqliteDatabase {
    async fn schema_call<T: Send>(
        &self,
        build: impl FnOnce(ReplySlot<T>) -> Work,
    ) -> Result<T, StorageError> {
        let writer = &self.core.writer;
        let budget = writer.options.write_deadline;
        let (sender, receiver) = oneshot::channel();
        let (reply, _waiting) = ReplySlot::channel(Sender::Async(sender));
        let sender = writer.sender().map_err(schema_error)?;
        let permit = submit::race(
            sender.reserve(),
            submit::expires(budget),
            SqliteWriterError::QueueFull,
        )
        .await
        .map_err(schema_error)?
        .map_err(|_| schema_error(SqliteWriterError::ChannelClosed))?;
        {
            #[cfg(test)]
            let mut queued = writer.queued.lock();
            submit::send_reserved(sender, permit, Job::Schema(build(reply)))
                .map_err(schema_error)?;
            #[cfg(test)]
            writer.queued.accept(&mut queued);
        }
        submit::race(
            receiver,
            submit::expires(budget),
            SqliteWriterError::DeadlineExceeded,
        )
        .await
        .map_err(schema_error)?
        .map_err(|_| schema_error(SqliteWriterError::ChannelClosed))?
        .map_err(schema_error)
    }
}
