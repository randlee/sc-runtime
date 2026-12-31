//! Launch profiles. Every launch setting is optional. [ANC-002, ANC-013, ANC-017, D3]

use std::{collections::BTreeMap, fmt};

use serde::Deserialize;

use crate::model::BackendKind;

/// A value that never appears in `Debug` output, logs or errors.
#[derive(Clone, Default, Deserialize)]
#[serde(transparent)]
pub struct SecretString(String);

impl SecretString {
    /// Wraps a secret value.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Exposes the value to the code that launches the child; callers must not log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

/// The name of an env source an app registered (D3).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
pub struct EnvSourceName(String);

impl EnvSourceName {
    /// Names a registered env source.
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    /// Returns the name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One configured backend profile. Only `backend` selects an adapter; every
/// other field is optional and an empty profile launches with the backend's defaults.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Which adapter serves sessions of this profile.
    pub backend: BackendKind,
    /// Child executable, for process backends. Backend default when absent.
    pub executable: Option<String>,
    /// Extra arguments, in order, appended at their exact positions.
    pub args: Vec<String>,
    /// Named env source (D3); the source's default option applies when absent.
    pub env_source: Option<EnvSourceName>,
    /// Parent variables passed through by name; never wholesale.
    pub env_passthrough: Vec<String>,
    /// Profile env map; values are secret and redacted everywhere.
    pub env: BTreeMap<String, SecretString>,
    /// Absolute working directory of the child.
    pub cwd: Option<String>,
    /// The only workspace sessions of this profile may bind to.
    pub workspace: Option<String>,
    /// Backend model name, for backends that need one.
    pub model: Option<String>,
    /// Backend endpoint, for network backends.
    pub endpoint: Option<String>,
}

/// The profiles the host resolved from sc-config, keyed by name.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(transparent)]
pub struct ProfileSet(BTreeMap<String, Profile>);

impl ProfileSet {
    /// Builds the set from resolved profiles.
    pub fn new(profiles: BTreeMap<String, Profile>) -> Self {
        Self(profiles)
    }

    /// Finds a profile by name.
    pub fn get(&self, name: &str) -> Option<&Profile> {
        self.0.get(name)
    }

    /// Lists configured profile names in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}
