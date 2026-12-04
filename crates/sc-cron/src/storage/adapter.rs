//! Private object-safe boundary over the generic transaction port.
use std::any::Any;
use std::sync::Arc;

use super::CronRow;
use crate::{CronError, Schedule, ScheduleId, ScheduleLimits, StoreError, StoreErrorKind};
use sc_storage::{
    AtomicStorage, Storage, StorageError, StorageValue, Transaction, TransactionFuture,
    TransactionMode, TransactionSpec,
};

pub(super) type Value = Box<dyn Any + Send>;
type Producer<'p> =
    dyn for<'t> FnMut(&'t mut Transaction<'_>) -> TransactionFuture<'t, Value> + Send + 'p;
#[cfg(feature = "test-utils")]
pub(super) type InsertHook =
    Arc<dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> + Send + Sync>;
pub(super) trait Adapter: Send + Sync {
    fn transaction<'a>(
        &'a self,
        spec: &'a TransactionSpec,
        producer: &'a mut Producer<'_>,
    ) -> TransactionFuture<'a, Value>;
}
struct Backend<A>(A);
impl<A: AtomicStorage + Send + Sync> Adapter for Backend<A> {
    fn transaction<'a>(
        &'a self,
        spec: &'a TransactionSpec,
        producer: &'a mut Producer<'_>,
    ) -> TransactionFuture<'a, Value> {
        Box::pin(async move { self.0.transaction(spec, |tx| producer(tx)).await })
    }
}

/// Schedule storage on an application-owned storage adapter.
#[derive(Clone)]
pub struct CronStorage {
    pub(super) adapter: Arc<dyn Adapter>,
    pub(super) limits: ScheduleLimits,
    pub(super) logger: Arc<std::sync::Mutex<sc_command::observability::SharedCanonicalLog>>,
    pub(super) warned: Arc<std::sync::Mutex<std::collections::HashSet<i64>>>,
    #[cfg(feature = "test-utils")]
    pub(super) insert_hook: Option<InsertHook>,
    #[cfg(feature = "test-utils")]
    pub(super) observations: tokio::sync::watch::Sender<Vec<super::TestStorageEvent>>,
}
impl CronStorage {
    pub(crate) fn attach_logger(&self, logger: sc_command::observability::SharedCanonicalLog) {
        *self
            .logger
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = logger;
    }
    /// Wraps an adapter and the application's schedule row limit.
    pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self
    where
        A: Storage<CronRow> + AtomicStorage + Send + Sync + 'static,
    {
        Self {
            adapter: Arc::new(Backend(adapter)),
            limits,
            logger: Arc::new(std::sync::Mutex::new(crate::noop_logger())),
            warned: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
            #[cfg(feature = "test-utils")]
            insert_hook: None,
            #[cfg(feature = "test-utils")]
            observations: tokio::sync::watch::channel(Vec::new()).0,
        }
    }
    /// The schedule row limit supplied by the application.
    pub fn limits(&self) -> ScheduleLimits {
        self.limits
    }

    /// Subscribes to completed storage operations for deterministic tests.
    #[cfg(feature = "test-utils")]
    #[must_use]
    pub fn subscribe_observations(
        &self,
    ) -> tokio::sync::watch::Receiver<Vec<super::TestStorageEvent>> {
        self.observations.subscribe()
    }

    #[cfg(feature = "test-utils")]
    pub(super) fn observe(&self, event: super::TestStorageEvent) {
        self.observations.send_modify(|events| events.push(event));
    }

    /// Installs a test-only signal after admission checks and before insertion.
    #[cfg(feature = "test-utils")]
    #[must_use]
    pub fn with_insert_hook<F, Fut>(mut self, hook: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        self.insert_hook = Some(Arc::new(move || Box::pin(hook())));
        self
    }

    /// Reads a schedule by its stable id.
    ///
    /// # Errors
    /// Returns a store failure if the read or row decoding fails.
    pub async fn get(&self, id: ScheduleId) -> Result<Option<Schedule>, CronError> {
        let Ok(id) = i64::try_from(id.get()) else {
            return Ok(None);
        };
        let spec = TransactionSpec::new("cron read", TransactionMode::ReadOnly);
        let value = self
            .adapter
            .transaction(&spec, &mut |tx| {
                Box::pin(async move {
                    tx.read::<CronRow>(&[StorageValue::Integer(id)])
                        .await
                        .map(|row| Box::new(row) as Value)
                })
            })
            .await
            .map_err(storage_error)?;
        let row = value
            .downcast::<Option<CronRow>>()
            .map(|value| *value)
            .map_err(|_| {
                StoreError::new(StoreErrorKind::Other, "transaction result type mismatch")
            })?;
        row.map(CronRow::decode_schedule).transpose()
    }
}

pub(super) fn storage_error(error: StorageError) -> CronError {
    let kind = match (error.code(), error.kind()) {
        ("CRON.CORRUPT_ROW", _) => StoreErrorKind::Corrupt,
        (_, sc_storage::StorageErrorKind::Timeout) => StoreErrorKind::DeadlineExceeded,
        (_, sc_storage::StorageErrorKind::Closed) => StoreErrorKind::Unavailable,
        (_, sc_storage::StorageErrorKind::SchemaMismatch) => StoreErrorKind::SchemaMismatch,
        _ => StoreErrorKind::Other,
    };
    StoreError::new(kind, "schedule storage operation failed")
        .with_source(error)
        .into()
}
