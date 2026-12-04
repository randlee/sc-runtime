//! Native blocking schema operations; no future-driving wrapper.
use crate::{SchemaSpec, StorageEngine, StorageError, UpgradeStep, schema_path::registration};

/// Blocking engine operations for schema registration.
///
/// Drivers own locks, re-read versions under the lock, skip completed work,
/// and atomically store versions with statements. Expired lock waits are `Timeout`.
pub trait SchemaDriver: Send + Sync {
    /// Engine whose statement lists this driver executes.
    fn engine(&self) -> StorageEngine;
    /// Stored version, or `None` for an absent owner or version table.
    ///
    /// # Errors
    /// Returns typed engine failures.
    fn stored_version(&self, owner: &str) -> Result<Option<String>, StorageError>;
    /// Creates the schema and stores its target version atomically.
    ///
    /// # Errors
    /// Returns typed engine or lock failures.
    fn create_schema(&self, spec: &SchemaSpec) -> Result<(), StorageError>;
    /// Runs one step and compare-and-sets its end version atomically.
    ///
    /// # Errors
    /// Returns typed engine or lock failures.
    fn run_upgrade_step(&self, owner: &str, step: &UpgradeStep) -> Result<(), StorageError>;
}

/// Creates an owner or runs its complete, validated upgrade path.
///
/// # Errors
/// Returns `SchemaMismatch` for an unsupported path, or the driver's failure.
pub fn register_schema<D: SchemaDriver>(driver: &D, spec: &SchemaSpec) -> Result<(), StorageError> {
    let version = driver.stored_version(spec.owner())?;
    let plan = registration(spec, version.as_deref(), driver.engine())?;
    #[cfg(feature = "async")]
    if plan
        .as_ref()
        .is_some_and(|steps| steps.iter().any(|step| step.data_step().is_some()))
    {
        return Err(crate::schema_path::schema_mismatch(
            "blocking registration cannot run a data step",
        ));
    }
    match plan {
        None => driver.create_schema(spec),
        Some(steps) => {
            for step in steps {
                driver.run_upgrade_step(spec.owner(), step)?;
            }
            Ok(())
        }
    }
}

/// Reads an owner's version without creating a table.
///
/// # Errors
/// Returns the driver's read failure unchanged.
pub fn schema_version<D: SchemaDriver>(
    driver: &D,
    owner: &str,
) -> Result<Option<String>, StorageError> {
    driver.stored_version(owner)
}
