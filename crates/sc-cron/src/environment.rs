//! Validated, persisted hook policy and daemon-owned resolution authority.
//!
//! Explicit set values are plaintext configuration. Process, file and resolved
//! reference values are read only for an occurrence and never written back.

use crate::constants::MAX_ENV_DOCUMENT_BYTES;
use crate::constants::MAX_ENV_DOTENV_SOURCES;
use crate::constants::MAX_ENV_ENTRIES;
use crate::constants::MAX_ENV_FILE_BYTES;
use crate::constants::MAX_ENV_NAME_BYTES;
use crate::constants::MAX_ENV_PATH_BYTES;
use crate::constants::MAX_ENV_REFERENCE_BYTES;
use crate::constants::MAX_ENV_SNAPSHOT_BYTES;
use crate::constants::MAX_ENV_VALUE_BYTES;

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Component, Path, PathBuf};

use crate::CronError;

pub(crate) fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(feature = "async")]
mod async_api;
mod dotenv;
#[cfg(feature = "async")]
mod resolve;
mod wire;
#[cfg(feature = "async")]
pub use async_api::{
    EnvironmentReferenceError, EnvironmentReferenceRequest, EnvironmentReferenceResolver,
    HookEnvironmentHost,
};
#[cfg(feature = "async")]
pub(crate) use resolve::EnvironmentSnapshot;

#[derive(Clone, Copy, Debug)]
pub(super) enum EnvironmentFailure {
    FileInvalid,
    SnapshotLimit,
    #[cfg(feature = "async")]
    ProcessInvalid,
    #[cfg(feature = "async")]
    FileMissing,
    #[cfg(feature = "async")]
    FileDenied,
    #[cfg(feature = "async")]
    Reference,
    #[cfg(feature = "async")]
    TimedOut,
}

#[cfg(feature = "async")]
impl EnvironmentFailure {
    pub(super) fn outcome(self) -> crate::RunOutcome {
        let index = match self {
            Self::TimedOut => return crate::RunOutcome::TimedOut,
            Self::ProcessInvalid => 0,
            Self::FileInvalid => 1,
            Self::FileMissing => 2,
            Self::FileDenied => 3,
            Self::Reference => 4,
            Self::SnapshotLimit => 5,
        };
        let (code, recovery) = crate::run_failure::ENV_FAILURES[index];
        crate::RunOutcome::Failed {
            code: Some(code),
            message: "hook environment could not be resolved".into(),
            recovery: Some(recovery),
        }
    }
}

pub(super) fn check_block<'a>(
    entries: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<(), EnvironmentFailure> {
    let mut count = 0;
    let mut bytes = 1usize;
    for (name, value) in entries {
        count += 1;
        bytes = bytes.saturating_add(name.len() + value.len() + 2);
        if count > MAX_ENV_ENTRIES || bytes > MAX_ENV_SNAPSHOT_BYTES {
            return Err(EnvironmentFailure::SnapshotLimit);
        }
    }
    Ok(())
}

fn invalid() -> CronError {
    CronError::InvalidSpec("invalid or oversized hook environment configuration".into())
}

pub(crate) fn text_valid(text: &str, limit: usize) -> bool {
    text.len() <= limit && !text.contains('\0')
}

/// Validated portable ASCII environment identifier.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EnvName(String);
impl EnvName {
    /// Validates a name without including rejected input in errors.
    ///
    /// # Errors
    /// Invalid identifiers or oversized names are InvalidSpec.
    pub fn new(name: impl AsRef<str>) -> Result<Self, CronError> {
        let name = name.as_ref();
        if !is_identifier(name) || name.len() > MAX_ENV_NAME_BYTES {
            return Err(invalid());
        }
        Ok(Self(name.to_owned()))
    }
    #[cfg(feature = "async")]
    fn key(&self) -> String {
        if cfg!(windows) {
            self.0.to_ascii_uppercase()
        } else {
            self.0.clone()
        }
    }
    fn same_name(&self, other: &Self) -> bool {
        self.0.eq_ignore_ascii_case(&other.0)
    }
    /// Returns the configured spelling.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Display for EnvName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn normalized(path: PathBuf) -> Result<PathBuf, CronError> {
    if !path.is_absolute()
        || path
            .to_str()
            .is_none_or(|s| !text_valid(s, MAX_ENV_PATH_BYTES))
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(invalid());
    }
    Ok(path
        .components()
        .filter(|part| !matches!(part, Component::CurDir))
        .collect())
}

/// An absolute, normalized dotenv path with explicit absence handling.
///
/// This core type validates execution input; the command crate defines its own
/// persisted wire representation with the same name.
#[derive(Clone, PartialEq, Eq)]
pub struct DotenvSource {
    path: PathBuf,
    required: bool,
}
impl DotenvSource {
    /// Validates an absolute UTF-8 path without parent components.
    ///
    /// # Errors
    /// Invalid paths are InvalidSpec. Existence is checked only at execution.
    pub fn new(path: impl Into<PathBuf>, required: bool) -> Result<Self, CronError> {
        Ok(Self {
            path: normalized(path.into())?,
            required,
        })
    }
    /// Returns the configured path, without resolving symlinks.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
    /// Whether absence fails the occurrence.
    #[must_use]
    pub const fn required(&self) -> bool {
        self.required
    }
}
impl fmt::Debug for DotenvSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DotenvSource")
            .field("required", &self.required)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Operation {
    Set(String),
    Reference(String),
    Clear,
}

/// A borrowed operation; Debug intentionally excludes values and locators.
#[derive(Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EnvOperationRef<'a> {
    /// Deliberately persisted plaintext value.
    Set(&'a str),
    /// Application-owned reference metadata, resolved only at execution.
    Reference(&'a str),
    /// Remove the name even when an earlier layer supplied it.
    Clear,
}
impl fmt::Debug for EnvOperationRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Set(_) => "Set([REDACTED])",
            Self::Reference(_) => "Reference([REDACTED])",
            Self::Clear => "Clear",
        })
    }
}
impl Operation {
    fn as_ref(&self) -> EnvOperationRef<'_> {
        match self {
            Self::Set(s) => EnvOperationRef::Set(s),
            Self::Reference(s) => EnvOperationRef::Reference(s),
            Self::Clear => EnvOperationRef::Clear,
        }
    }
}

/// Ordered dotenv sources followed by one final operation per variable name.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct HookEnvironment {
    sources: Vec<DotenvSource>,
    variables: BTreeMap<EnvName, Operation>,
}
impl fmt::Debug for HookEnvironment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HookEnvironment")
            .field("dotenv_sources", &self.sources.len())
            .field(
                "variables",
                &self
                    .variables
                    .iter()
                    .map(|(name, op)| (name, op.as_ref()))
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}
impl HookEnvironment {
    /// Creates an empty policy, capturing no ambient values.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Parses a dotenv document into explicit plaintext set operations.
    ///
    /// Uses the same syntax and byte, entry, value and snapshot limits as a
    /// dotenv file. Values are captured now and persisted with the policy.
    ///
    /// # Errors
    /// Malformed or oversized documents are InvalidSpec, without input values.
    pub fn from_document(text: impl AsRef<str>) -> Result<Self, CronError> {
        let variables = dotenv::parse(text.as_ref().as_bytes())
            .map_err(|_| invalid())?
            .into_iter()
            .map(|(name, value)| (name, Operation::Set(value)))
            .collect();
        let policy = Self {
            sources: Vec::new(),
            variables,
        };
        policy.validate()?;
        Ok(policy)
    }
    /// Appends an absolute dotenv source.
    ///
    /// # Errors
    /// Invalid/duplicate paths or policy limits are InvalidSpec.
    pub fn dotenv(mut self, path: impl Into<PathBuf>, required: bool) -> Result<Self, CronError> {
        let source = DotenvSource::new(path, required)?;
        if self.sources.len() >= MAX_ENV_DOTENV_SOURCES
            || self.sources.iter().any(|s| s.path == source.path)
        {
            return Err(invalid());
        }
        self.sources.push(source);
        self.validate()?;
        Ok(self)
    }
    /// Replaces the name's operation with an explicit plaintext value.
    ///
    /// # Errors
    /// Invalid names, NUL values, collisions or policy limits are InvalidSpec.
    pub fn set(self, name: impl AsRef<str>, value: impl Into<String>) -> Result<Self, CronError> {
        let value = value.into();
        if !text_valid(&value, MAX_ENV_VALUE_BYTES) {
            return Err(invalid());
        }
        self.insert(name.as_ref(), Operation::Set(value))
    }
    /// Replaces the name's operation with an opaque, nonempty reference.
    ///
    /// # Errors
    /// Invalid names/locators, collisions or policy limits are InvalidSpec.
    pub fn reference(
        self,
        name: impl AsRef<str>,
        reference: impl Into<String>,
    ) -> Result<Self, CronError> {
        let reference = reference.into();
        if reference.is_empty() || !text_valid(&reference, MAX_ENV_REFERENCE_BYTES) {
            return Err(invalid());
        }
        self.insert(name.as_ref(), Operation::Reference(reference))
    }
    /// Replaces the name's operation with removal.
    ///
    /// # Errors
    /// Invalid names, collisions or policy limits are InvalidSpec.
    pub fn clear(self, name: impl AsRef<str>) -> Result<Self, CronError> {
        self.insert(name.as_ref(), Operation::Clear)
    }
    fn insert(mut self, name: &str, operation: Operation) -> Result<Self, CronError> {
        let name = EnvName::new(name)?;
        if self
            .variables
            .keys()
            .any(|n| n != &name && n.same_name(&name))
        {
            return Err(invalid());
        }
        self.variables.insert(name, operation);
        self.validate()?;
        Ok(self)
    }
    /// True only when both variables and sources are empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty() && self.variables.is_empty()
    }
    /// Number of final variable operations, excluding sources.
    #[must_use]
    pub fn len(&self) -> usize {
        self.variables.len()
    }
    /// Sources in declaration order.
    pub fn dotenv_sources(&self) -> impl ExactSizeIterator<Item = &DotenvSource> {
        self.sources.iter()
    }
    /// Names sorted by UTF-8 bytes, preserving configured spelling.
    pub fn variable_names(&self) -> impl ExactSizeIterator<Item = &EnvName> {
        self.variables.keys()
    }
    /// Borrows the operation for `name`.
    #[must_use]
    pub fn operation(&self, name: &EnvName) -> Option<EnvOperationRef<'_>> {
        self.variables.get(name).map(Operation::as_ref)
    }
    pub(crate) fn validate(&self) -> Result<(), CronError> {
        if self.variables.len() > MAX_ENV_ENTRIES || self.sources.len() > MAX_ENV_DOTENV_SOURCES {
            return Err(invalid());
        }
        if self.encode()?.len() > MAX_ENV_DOCUMENT_BYTES {
            return Err(invalid());
        }
        Ok(())
    }
}
