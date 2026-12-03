use crate::{SqliteOpenOptions, SqliteWriterError, reader_pool::ReaderPool, writer::Writer};
use sc_storage::{StorageError, StorageErrorKind};
use std::{path::Path, sync::Arc};

pub(crate) struct Core {
    #[cfg(test)]
    pub(crate) on_drop: Option<Box<dyn FnOnce() + Send + Sync>>,
    pub(crate) writer: Arc<Writer>,
    pub(crate) readers: Option<ReaderPool>,
    pub(crate) read_deadline: std::time::Duration,
}
impl Core {
    pub(crate) fn open(
        path: &Path,
        options: SqliteOpenOptions,
    ) -> Result<Arc<Self>, SqliteWriterError> {
        let writer = Writer::open(path, options.clone())?;
        let readers = if path == Path::new(":memory:") {
            None
        } else {
            Some(ReaderPool::open(path, &options)?)
        };
        Ok(Arc::new(Self {
            #[cfg(test)]
            on_drop: None,
            writer,
            readers,
            read_deadline: crate::WRITE_DEADLINE,
        }))
    }
}
pub(crate) fn storage_error(error: SqliteWriterError) -> StorageError {
    let (kind, retryable) = match &error {
        SqliteWriterError::QueueFull | SqliteWriterError::DeadlineExceeded => {
            (StorageErrorKind::Timeout, true)
        }
        SqliteWriterError::ChannelClosed => (StorageErrorKind::Closed, false),
        SqliteWriterError::Sqlite { source, .. } | SqliteWriterError::Commit { source, .. }
            if source
                .sqlite_error()
                .is_some_and(|e| e.code == rusqlite::ErrorCode::ConstraintViolation) =>
        {
            (StorageErrorKind::Constraint, false)
        }
        _ => (StorageErrorKind::Other, false),
    };
    let storage = StorageError::new(
        kind,
        error.code(),
        error.to_string(),
        retryable,
        error.recovery(),
    );
    match error {
        SqliteWriterError::Sqlite { source, .. } | SqliteWriterError::Commit { source, .. } => {
            storage.with_shared_source(source)
        }
        SqliteWriterError::Open {
            source: Some(source),
            ..
        } => storage.with_shared_source(source.into()),
        _ => storage,
    }
}

#[cfg(test)]
impl Drop for Core {
    fn drop(&mut self) {
        if let Some(probe) = self.on_drop.take() {
            probe();
        }
    }
}
