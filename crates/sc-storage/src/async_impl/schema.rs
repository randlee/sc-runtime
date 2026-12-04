//! Asynchronous, create-only schema registration.
use std::future::Future;

use crate::{SchemaSpec, StorageEngine, StorageError};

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
}

/// Creates an absent owner, accepts its existing version, or refuses a mismatch.
///
/// # Errors
/// Missing engine statements or a different stored version return `SchemaMismatch`.
/// Driver failures propagate unchanged.
pub async fn register_schema<D: SchemaDriver>(
    driver: &D,
    spec: &SchemaSpec,
) -> Result<(), StorageError> {
    let mut version = driver.stored_version(spec.owner()).await?;
    if version.is_none() {
        if spec.create_statements(driver.engine()).is_none() {
            return Err(mismatch("schema has no create statements for this engine"));
        }
        driver.create_schema(spec).await?;
        version = driver.stored_version(spec.owner()).await?;
    }
    if version.as_deref() == Some(spec.target_version()) {
        Ok(())
    } else {
        Err(mismatch(
            "stored schema version differs from the requested version",
        ))
    }
}
fn mismatch(message: &str) -> StorageError {
    StorageError::new(
        crate::StorageErrorKind::SchemaMismatch,
        "STO.SCHEMA_MISMATCH",
        message,
        false,
        "Use the schema version already registered for this owner.",
    )
}
