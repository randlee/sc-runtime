//! Engine work remains in the adapter; planning is shared with the blocking API.
use std::future::Future;

use crate::{SchemaSpec, StorageEngine, StorageError, UpgradeStep, schema_path::registration};

/// Atomic engine operations used by schema registration.
///
/// Implementations own registration and table locks, re-read versions after
/// locking, skip completed work, and commit statements and version together.
/// Lock waits that expire return kind `Timeout`.
pub trait SchemaDriver: Send + Sync {
    /// Engine whose statement lists this driver executes.
    fn engine(&self) -> StorageEngine;
    /// Stored owner version, or `None` if the row or version table is absent.
    fn stored_version(
        &self,
        owner: &str,
    ) -> impl Future<Output = Result<Option<String>, StorageError>> + Send;
    /// Creates and stores the target version; false means an owner row already exists.
    fn create_schema(
        &self,
        spec: &SchemaSpec,
    ) -> impl Future<Output = Result<bool, StorageError>> + Send;
    /// Runs and stores one step; false means the locked version differs from its start.
    fn run_upgrade_step(
        &self,
        owner: &str,
        step: &UpgradeStep,
    ) -> impl Future<Output = Result<bool, StorageError>> + Send;
}

/// Creates an owner or runs its complete, validated upgrade path.
///
/// # Errors
/// Invalid or unsupported paths return `SchemaMismatch`; driver failures propagate.
pub async fn register_schema<D: SchemaDriver>(
    driver: &D,
    spec: &SchemaSpec,
) -> Result<(), StorageError> {
    let mut version = driver.stored_version(spec.owner()).await?;
    for _ in 0..=spec.upgrade_steps().len() + 1 {
        let plan = registration(spec, version.as_deref(), driver.engine())?;
        match plan {
            None => {
                if driver.create_schema(spec).await? {
                    return Ok(());
                }
            }
            Some(steps) => {
                let mut completed = true;
                for step in steps {
                    if !driver.run_upgrade_step(spec.owner(), step).await? {
                        completed = false;
                        break;
                    }
                }
                if completed {
                    return Ok(());
                }
            }
        }
        version = driver.stored_version(spec.owner()).await?;
    }
    Err(crate::schema_path::schema_mismatch(
        "schema registration did not converge within the upgrade path",
    ))
}

/// Reads an owner's stored version without creating any tables.
///
/// # Errors
/// Returns the driver's read failure unchanged.
pub async fn schema_version<D: SchemaDriver>(
    driver: &D,
    owner: &str,
) -> Result<Option<String>, StorageError> {
    driver.stored_version(owner).await
}

/// Shared callable stored by an async upgrade step.
pub(crate) type DataStep = dyn for<'a> Fn(&'a mut crate::Transaction<'_>) -> crate::TransactionFuture<'a, ()>
    + Send
    + Sync;

impl UpgradeStep {
    /// Attaches the data migration run after this step's statements.
    #[must_use]
    pub fn with_data_step<F>(mut self, producer: F) -> Self
    where
        F: for<'a> Fn(&'a mut crate::Transaction<'_>) -> crate::TransactionFuture<'a, ()>
            + Send
            + Sync
            + 'static,
    {
        self.data_step = Some(std::sync::Arc::new(producer));
        self
    }

    /// Migration to run with the adapter's open transaction, if present.
    #[must_use]
    pub fn data_step(&self) -> Option<&DataStep> {
        self.data_step.as_deref()
    }
}
