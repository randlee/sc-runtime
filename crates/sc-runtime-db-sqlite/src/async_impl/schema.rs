//! Schema operations use the same writer actor as typed row operations.
use super::{SqliteDatabase, submit, transaction};
use crate::{
    SqliteWriterError,
    batch::Job,
    reply::{ReplySlot, Sender},
    schema::{Change, Work, schema_error},
    transaction::Command,
};
use sc_storage::{
    SchemaDriver, SchemaSpec, StorageEngine, StorageError, Transaction, TransactionMode,
    UpgradeStep,
};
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
        let change = Change::Create(spec.clone());
        self.schema_call(|reply| Work::Apply(change, reply)).await?
    }
    async fn run_upgrade_step(
        &self,
        owner: &str,
        step: &UpgradeStep,
    ) -> Result<bool, StorageError> {
        let change = Change::Upgrade(owner.to_owned(), step.clone());
        if step.data_step().is_none() {
            self.schema_call(|reply| Work::Apply(change, reply)).await?
        } else {
            self.schema_data_step(change, step).await
        }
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
    async fn schema_data_step(
        &self,
        change: Change,
        step: &UpgradeStep,
    ) -> Result<bool, StorageError> {
        self.schema_data_with_expiry(change, step, || {
            submit::expires(self.core.writer.options.write_deadline)
        })
        .await
    }
    async fn schema_data_with_expiry<E: std::future::Future<Output = ()>>(
        &self,
        change: Change,
        step: &UpgradeStep,
        reply_expiry: impl FnOnce() -> E,
    ) -> Result<bool, StorageError> {
        let (mut begin, ready, _waiting, mut driver) =
            transaction::begin(self.core.writer.options.channel_capacity);
        begin.schema = Some(change);
        transaction::submit_begin(
            &self.core,
            begin,
            submit::expires(self.core.writer.options.write_deadline),
        )
        .await?;
        let run = async {
            let active = ready
                .await
                .map_err(|_| schema_error(SqliteWriterError::ChannelClosed))?
                .map_err(schema_error)??;
            let result = if active {
                let mut handle = Transaction::new(&mut driver, TransactionMode::ReadWrite);
                // The caller selected this path only for a step with a migration.
                match step.data_step() {
                    Some(producer) => producer(&mut handle).await,
                    None => Ok(()),
                }
            } else {
                Ok(())
            };
            if let Err(error) = result {
                let _ = driver.call(Command::Rollback).await;
                return Err(error);
            }
            driver.call(Command::SchemaCommit).await??;
            Ok(active)
        };
        submit::race(run, reply_expiry(), SqliteWriterError::DeadlineExceeded)
            .await
            .map_err(schema_error)?
    }
}
#[cfg(test)]
mod tests;
