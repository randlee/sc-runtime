//! Schema description values: one owner's schema, per engine.
//!
//! A [`SchemaSpec`] names a schema owner, the target version as text, the
//! create statements for each [`StorageEngine`] the owner supports, and the
//! ordered [`UpgradeStep`]s. These are plain data; registration and the
//! upgrade-path search are separate items.
//!
//! ```
//! use sc_storage::{SchemaSpec, StorageEngine, UpgradeStep};
//!
//! let spec = SchemaSpec::new("example", "2")
//!     .add_create_statement(StorageEngine::Sqlite, "CREATE TABLE t (id INTEGER)")
//!     .add_upgrade_step(
//!         UpgradeStep::new("1", "2")
//!             .add_statement(StorageEngine::Sqlite, "ALTER TABLE t ADD COLUMN v TEXT"),
//!     );
//! assert_eq!(spec.owner(), "example");
//! assert_eq!(spec.upgrade_steps().len(), 1);
//! ```

use std::collections::BTreeMap;

/// Database engine that a statement list is written for.
///
/// More engines may be added, so match with a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum StorageEngine {
    /// SQLite.
    Sqlite,
    /// Postgres.
    Postgres,
    /// MySQL.
    MySql,
}

/// Statements per engine, each list in the order it was added.
type EngineStatements = BTreeMap<StorageEngine, Vec<String>>;

/// One step that moves a schema owner from one schema version to the next.
#[derive(Clone)]
#[non_exhaustive]
pub struct UpgradeStep {
    from_version: String,
    to_version: String,
    statements: EngineStatements,
    #[cfg(feature = "async")]
    pub(crate) data_step: Option<std::sync::Arc<crate::async_impl::schema::DataStep>>,
}

impl std::fmt::Debug for UpgradeStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut fields = f.debug_struct("UpgradeStep");
        fields
            .field("from_version", &self.from_version)
            .field("to_version", &self.to_version)
            .field("statements", &self.statements);
        #[cfg(feature = "async")]
        fields.field("has_data_step", &self.data_step.is_some());
        fields.finish()
    }
}

impl UpgradeStep {
    /// Builds a step from `from_version` to `to_version` with no statements.
    #[must_use]
    pub fn new(from_version: impl Into<String>, to_version: impl Into<String>) -> Self {
        Self {
            from_version: from_version.into(),
            to_version: to_version.into(),
            statements: EngineStatements::new(),
            #[cfg(feature = "async")]
            data_step: None,
        }
    }

    /// Appends one SQL statement for `engine`, after those already added for it.
    #[must_use]
    pub fn add_statement(mut self, engine: StorageEngine, statement: impl Into<String>) -> Self {
        self.statements
            .entry(engine)
            .or_default()
            .push(statement.into());
        self
    }

    /// Schema version this step starts from.
    #[must_use]
    pub fn from_version(&self) -> &str {
        &self.from_version
    }

    /// Schema version this step ends at.
    #[must_use]
    pub fn to_version(&self) -> &str {
        &self.to_version
    }

    /// Statements for `engine` in order, or `None` when the step has none for it.
    #[must_use]
    pub fn statements(&self, engine: StorageEngine) -> Option<&[String]> {
        self.statements.get(&engine).map(Vec::as_slice)
    }
}

/// One schema owner's schema: target version, create statements, upgrade steps.
#[derive(Clone, Debug)]
pub struct SchemaSpec {
    owner: String,
    target_version: String,
    create_statements: EngineStatements,
    upgrade_steps: Vec<UpgradeStep>,
}

impl SchemaSpec {
    /// Builds a spec for `owner` that asks for `target_version`, with no
    /// statements and no steps.
    #[must_use]
    pub fn new(owner: impl Into<String>, target_version: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            target_version: target_version.into(),
            create_statements: EngineStatements::new(),
            upgrade_steps: Vec::new(),
        }
    }

    /// Appends one create statement for `engine`, after those already added for it.
    #[must_use]
    pub fn add_create_statement(
        mut self,
        engine: StorageEngine,
        statement: impl Into<String>,
    ) -> Self {
        self.create_statements
            .entry(engine)
            .or_default()
            .push(statement.into());
        self
    }

    /// Appends an upgrade step after the steps already added.
    #[must_use]
    pub fn add_upgrade_step(mut self, step: UpgradeStep) -> Self {
        self.upgrade_steps.push(step);
        self
    }

    /// Schema owner name.
    #[must_use]
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// Schema version this spec asks for.
    #[must_use]
    pub fn target_version(&self) -> &str {
        &self.target_version
    }

    /// Create statements for `engine` in order, or `None` when the spec has none for it.
    #[must_use]
    pub fn create_statements(&self, engine: StorageEngine) -> Option<&[String]> {
        self.create_statements.get(&engine).map(Vec::as_slice)
    }

    /// Upgrade steps in the order they were added.
    #[must_use]
    pub fn upgrade_steps(&self) -> &[UpgradeStep] {
        &self.upgrade_steps
    }
}
