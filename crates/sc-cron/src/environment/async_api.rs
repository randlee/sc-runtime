//! Async-only host resolution policy and request contract.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::*;
use crate::ScheduleName;

/// A resolver request; Debug includes the variable name and deadline only.
pub struct EnvironmentReferenceRequest<'a> {
    pub(super) schedule: &'a ScheduleName,
    pub(super) variable: &'a EnvName,
    pub(super) reference: &'a str,
    pub(super) deadline: Instant,
}
impl EnvironmentReferenceRequest<'_> {
    /// Schedule requesting authorization and resolution.
    #[must_use]
    pub fn schedule(&self) -> &ScheduleName {
        self.schedule
    }
    /// Variable to which the resolved value will be assigned.
    #[must_use]
    pub fn variable(&self) -> &EnvName {
        self.variable
    }
    /// Opaque application metadata. Never included in Debug or diagnostics.
    #[must_use]
    pub fn reference(&self) -> &str {
        self.reference
    }
    /// Shared row deadline.
    #[must_use]
    pub const fn deadline(&self) -> Instant {
        self.deadline
    }
}
impl fmt::Debug for EnvironmentReferenceRequest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EnvironmentReferenceRequest")
            .field("variable", self.variable)
            .field("deadline", &self.deadline)
            .finish_non_exhaustive()
    }
}

/// Value-free application resolver failures. Provider prose has no channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EnvironmentReferenceError {
    /// Application policy denied this request.
    Denied,
    /// Provider could not resolve this request now.
    Unavailable,
}
impl fmt::Display for EnvironmentReferenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Denied => "environment reference denied",
            Self::Unavailable => "environment reference unavailable",
        })
    }
}
impl std::error::Error for EnvironmentReferenceError {}

/// Object-safe, application-owned authorization and reference resolution.
#[async_trait::async_trait]
pub trait EnvironmentReferenceResolver: Send + Sync {
    /// Resolves one reference before its row deadline.
    ///
    /// # Errors
    /// Denied/unavailable results are recorded as fixed, value-free ENV_REFERENCE.
    async fn resolve(
        &self,
        request: EnvironmentReferenceRequest<'_>,
    ) -> Result<Option<String>, EnvironmentReferenceError>;
}

/// Immutable daemon policy. Defaults inherit nothing and authorize no files.
#[derive(Clone, Default)]
pub struct HookEnvironmentHost {
    pub(super) process: BTreeSet<EnvName>,
    pub(super) files: BTreeSet<PathBuf>,
    pub(super) roots: BTreeSet<PathBuf>,
    pub(super) resolver: Option<Arc<dyn EnvironmentReferenceResolver>>,
}
impl fmt::Debug for HookEnvironmentHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HookEnvironmentHost")
            .field("process_names", &self.process)
            .field("dotenv_files", &self.files.len())
            .field("dotenv_roots", &self.roots.len())
            .field("has_reference_resolver", &self.resolver.is_some())
            .finish()
    }
}
impl HookEnvironmentHost {
    /// Creates an empty policy.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Accumulates allowed daemon variable names. Values are read at execution.
    ///
    /// # Errors
    /// Invalid names or ASCII case collisions are InvalidSpec.
    pub fn allow_process(
        mut self,
        names: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<Self, CronError> {
        for name in names {
            let name = EnvName::new(name)?;
            if self
                .process
                .iter()
                .any(|n| n != &name && n.same_name(&name))
            {
                return Err(invalid());
            }
            self.process.insert(name);
        }
        if self.process.len() > MAX_ENV_ENTRIES {
            return Err(invalid());
        }
        Ok(self)
    }
    /// Accumulates an exact absolute file authorization.
    ///
    /// # Errors
    /// Invalid paths are InvalidSpec; existence is checked at execution.
    pub fn allow_dotenv_file(mut self, path: impl Into<PathBuf>) -> Result<Self, CronError> {
        self.files.insert(normalized(path.into())?);
        Ok(self)
    }
    /// Accumulates an absolute directory-root authorization.
    ///
    /// # Errors
    /// Invalid paths are InvalidSpec; existence is checked at execution.
    pub fn allow_dotenv_root(mut self, path: impl Into<PathBuf>) -> Result<Self, CronError> {
        self.roots.insert(normalized(path.into())?);
        Ok(self)
    }
    /// Attaches the application's resolver without changing the allowlists.
    #[must_use]
    pub fn with_reference_resolver(
        mut self,
        resolver: Arc<dyn EnvironmentReferenceResolver>,
    ) -> Self {
        self.resolver = Some(resolver);
        self
    }
    /// Allowed names in configured spelling.
    pub fn process_names(&self) -> impl ExactSizeIterator<Item = &EnvName> {
        self.process.iter()
    }
    /// Configured exact-file authorizations.
    pub fn dotenv_files(&self) -> impl ExactSizeIterator<Item = &Path> {
        self.files.iter().map(PathBuf::as_path)
    }
    /// Configured directory-root authorizations.
    pub fn dotenv_roots(&self) -> impl ExactSizeIterator<Item = &Path> {
        self.roots.iter().map(PathBuf::as_path)
    }
    /// Whether an application resolver is attached.
    #[must_use]
    pub fn has_reference_resolver(&self) -> bool {
        self.resolver.is_some()
    }
}
