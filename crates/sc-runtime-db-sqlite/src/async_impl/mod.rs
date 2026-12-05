//! The generic asynchronous storage port over the copied SQLite machinery.
use crate::writer::ops::{ReadKind, ReadOp, ReadOutput, WriteOp, decode};
use crate::{AtmError, AtmErrorCode, SharedDb};
use sc_storage::{Filter, Order, StorageError, StorageErrorKind, StorageRow, StorageValue};
use std::num::NonZeroU32;

impl SharedDb {
    async fn read_op<T: StorageRow>(&self, kind: ReadKind) -> Result<ReadOutput, StorageError> {
        let operation = ReadOp::new::<T>(kind)?;
        self.read_with_deadline_async(self.read_pool.request_deadline(), move |connection| {
            operation
                .execute(connection)
                .map_err(|error| AtmError::mailbox_read(error.to_string()).with_cause(error))
        })
        .await
        .map_err(storage_error)
    }
}

fn storage_error(error: AtmError) -> StorageError {
    let (kind, retryable) = match error.code() {
        AtmErrorCode::DaemonConnectionSaturated => (StorageErrorKind::Timeout, true),
        AtmErrorCode::MailboxLockFailed | AtmErrorCode::MailboxLockTimeout => {
            (StorageErrorKind::Timeout, false)
        }
        _ => (StorageErrorKind::Other, false),
    };
    StorageError::new(
        kind,
        error.code().as_str(),
        error.message(),
        retryable,
        crate::error_catalog::guidance(error.code()),
    )
    .with_source(error)
}

impl<T: StorageRow> sc_storage::Storage<T> for SharedDb {
    async fn read(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError> {
        decode(self.read_op::<T>(ReadKind::Key(key.to_vec())).await?).map(|mut rows| rows.pop())
    }
    async fn read_all(&self) -> Result<Vec<T>, StorageError> {
        decode(self.read_op::<T>(ReadKind::All).await?)
    }
    async fn write(&self, row: &T) -> Result<(), StorageError> {
        self.writer
            .submit_async(WriteOp::write(row)?)
            .await
            .map_err(storage_error)
            .and_then(crate::writer::ops::written)
    }
}

impl<T: StorageRow> sc_storage::StorageQuery<T> for SharedDb {
    async fn read_where(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError> {
        decode(
            self.read_op::<T>(ReadKind::Where(filter.clone(), order.clone(), limit.get()))
                .await?,
        )
    }
}
#[cfg(test)]
mod tests;

#[cfg(test)]
mod query_tests;
