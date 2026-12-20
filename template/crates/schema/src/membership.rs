//! Engine-keyed table membership for paired stores.
//!
//! [`EngineStore`](crate::EngineStore) does not read this module. A project
//! whose engines share one schema uses [`Membership::empty`] and can delete
//! `membership.toml` plus this module. The adaptor in sprint b-7 is the first
//! runtime consumer (ADR-RUN-0305 point 5). Until then the `toml` crate
//! parses the file only in tests, so a generated project does not take a
//! runtime parser dependency.

use std::collections::BTreeMap;

use crate::valid_identifier;

/// Failure in a paired-store membership description.
#[derive(Debug, PartialEq, Eq)]
pub enum MembershipError {
    /// An engine or table name is empty or dotted.
    InvalidName { scope: String },
    /// A table is listed twice in the same section.
    DuplicateName { scope: String, name: String },
    /// A shared table is also listed on one engine.
    SharedTable { engine: String, table: String },
    /// A column is not a pair of identifiers.
    InvalidColumn(String),
    /// A column names a table absent from the engine.
    TableNotStored { engine: String, column: String },
}

impl std::fmt::Display for MembershipError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidName { scope } => {
                write!(formatter, "{scope} contains an empty or dotted name")
            }
            Self::DuplicateName { scope, name } => {
                write!(formatter, "{scope} lists {name} more than once")
            }
            Self::SharedTable { engine, table } => write!(
                formatter,
                "table {table} is shared and listed under {engine}"
            ),
            Self::InvalidColumn(column) => write!(formatter, "column {column} is not table.column"),
            Self::TableNotStored { engine, column } => write!(
                formatter,
                "column {column} names a table {engine} does not store"
            ),
        }
    }
}

impl std::error::Error for MembershipError {}

/// Tables and columns that exist on one named engine and not on every engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineMembership {
    tables: Vec<String>,
    columns: Vec<String>,
}

impl EngineMembership {
    /// Builds one engine's one-sided names.
    ///
    /// Empty `tables` and empty `columns` are valid. [`Membership::try_new`]
    /// checks the names.
    #[must_use]
    pub fn new(tables: Vec<String>, columns: Vec<String>) -> Self {
        Self { tables, columns }
    }

    /// Tables stored on this engine and not listed as shared.
    #[must_use]
    pub fn tables(&self) -> &[String] {
        &self.tables
    }

    /// Columns stored on this engine only, written as `table.column`.
    #[must_use]
    pub fn columns(&self) -> &[String] {
        &self.columns
    }
}

/// Tables shared by every engine, plus tables and columns that exist on only
/// some engines.
///
/// Keys of [`Membership::only_in`] are engine names (`sqlite`, `postgres`,
/// `mysql`), not a fixed sqlite/remote pair. An empty description is valid
/// when every engine stores the same tables and columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    shared: Vec<String>,
    only_in: BTreeMap<String, EngineMembership>,
}

impl Membership {
    /// A description with no shared tables and no one-sided names.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            shared: Vec::new(),
            only_in: BTreeMap::new(),
        }
    }

    /// Builds a description from already-split names.
    ///
    /// # Errors
    ///
    /// Returns [`MembershipError`] when a name is empty or dotted, a table is
    /// both shared and one-sided, or a column is not `table.column` on a
    /// table that engine stores.
    pub fn try_new(
        shared: Vec<String>,
        only_in: BTreeMap<String, EngineMembership>,
    ) -> Result<Self, MembershipError> {
        let membership = Self { shared, only_in };
        membership.check()?;
        Ok(membership)
    }

    /// Tables that exist on every engine.
    #[must_use]
    pub fn shared(&self) -> &[String] {
        &self.shared
    }

    /// One-sided tables and columns, keyed by engine name.
    #[must_use]
    pub fn only_in(&self) -> &BTreeMap<String, EngineMembership> {
        &self.only_in
    }

    /// Engine names that declare a one-sided table or column.
    pub fn engines(&self) -> impl Iterator<Item = &str> {
        self.only_in.keys().map(String::as_str)
    }

    fn check(&self) -> Result<(), MembershipError> {
        check_names("shared", &self.shared)?;
        for (engine, side) in &self.only_in {
            if !valid_identifier(engine) {
                return Err(MembershipError::InvalidName {
                    scope: format!("engine {engine:?}"),
                });
            }
            check_names(&format!("only_in.{engine}.tables"), side.tables())?;
            for table in side.tables() {
                if self.shared.iter().any(|name| name == table) {
                    return Err(MembershipError::SharedTable {
                        engine: engine.clone(),
                        table: table.clone(),
                    });
                }
            }
            for column in side.columns() {
                let ColumnRef { table, .. } = ColumnRef::parse(column)?;
                let on_engine = self.shared.iter().any(|name| name == table)
                    || side.tables().iter().any(|name| name == table);
                if !on_engine {
                    return Err(MembershipError::TableNotStored {
                        engine: engine.clone(),
                        column: column.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

struct ColumnRef<'a> {
    table: &'a str,
    field: &'a str,
}

impl<'a> ColumnRef<'a> {
    fn parse(name: &'a str) -> Result<Self, MembershipError> {
        let column = name
            .split_once('.')
            .map(|(table, field)| Self { table, field });
        column
            .filter(|column| valid_identifier(column.table) && valid_identifier(column.field))
            .ok_or_else(|| MembershipError::InvalidColumn(name.into()))
    }
}

fn check_names(label: &str, names: &[String]) -> Result<(), MembershipError> {
    let mut seen = Vec::new();
    for name in names {
        if !valid_identifier(name) {
            return Err(MembershipError::InvalidName {
                scope: label.into(),
            });
        }
        if seen.contains(name) {
            return Err(MembershipError::DuplicateName {
                scope: label.into(),
                name: name.clone(),
            });
        }
        seen.push(name.clone());
    }
    Ok(())
}
