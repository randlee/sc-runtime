//! One owner, one version and create statements for each supported engine.
//!
//! ```
//! use sc_storage::{SchemaSpec, StorageEngine};
//! let spec = SchemaSpec::new("example", "1")
//!     .add_create_statement(StorageEngine::Sqlite, "CREATE TABLE t (id INTEGER)");
//! assert_eq!(spec.owner(), "example");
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

/// One schema owner's version and create statements.
#[derive(Clone, Debug)]
pub struct SchemaSpec {
    owner: String,
    target_version: String,
    create_statements: EngineStatements,
}

impl SchemaSpec {
    /// Builds a spec for `owner` that asks for `target_version`, with no
    /// statements.
    #[must_use]
    pub fn new(owner: impl Into<String>, target_version: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            target_version: target_version.into(),
            create_statements: EngineStatements::new(),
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
}
