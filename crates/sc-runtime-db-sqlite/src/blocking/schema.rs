//! Blocking registration uses native writer messages and no runtime.
use super::{SqliteDatabase, submit};
use crate::{
    batch::Job,
    schema::{Change, Work, schema_error},
};
use sc_storage::{SchemaSpec, StorageEngine, StorageError, UpgradeStep};

impl sc_storage::blocking::SchemaDriver for SqliteDatabase {
    fn engine(&self) -> StorageEngine {
        StorageEngine::Sqlite
    }
    fn stored_version(&self, owner: &str) -> Result<Option<String>, StorageError> {
        let owner = owner.to_owned();
        submit::call(
            &self.core.writer,
            self.core.writer.options.write_deadline,
            |reply| Job::Schema(Work::Version(owner, reply)),
        )
        .map_err(schema_error)
    }
    fn create_schema(&self, spec: &SchemaSpec) -> Result<bool, StorageError> {
        self.apply_schema(Change::Create(spec.clone()))
    }
    fn run_upgrade_step(&self, owner: &str, step: &UpgradeStep) -> Result<bool, StorageError> {
        #[cfg(feature = "async")]
        if step.data_step().is_some() {
            return Err(crate::schema::mismatch(
                "blocking registration cannot run a data step",
            ));
        }
        self.apply_schema(Change::Upgrade(owner.to_owned(), step.clone()))
    }
}
impl SqliteDatabase {
    fn apply_schema(&self, change: Change) -> Result<bool, StorageError> {
        submit::call(
            &self.core.writer,
            self.core.writer.options.write_deadline,
            |reply| Job::Schema(Work::Apply(change, reply)),
        )
        .map_err(schema_error)?
    }
}
