//! Interactive processes. [REQ-INV-0012..0015]
use crate::{EnvSourceName, JobEnv};
use serde::{Deserialize, Serialize};
use std::{fmt, path::PathBuf};

/// Shared launch settings. Profiles can supply defaults before spawning.
/// Serialization retains environment values. Debug omits values and arguments.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaunchSpec {
    /// Absolute executable path or bare launch PATH name. Required at spawn.
    pub program: Option<String>,
    /// Arguments following the program name.
    pub args: Vec<String>,
    /// Absolute existing directory. Required at spawn.
    pub cwd: Option<PathBuf>,
    /// Named environment source for [crate::EnvSources::resolve].
    pub env_source: Option<EnvSourceName>,
    /// Names to copy from the caller's process environment.
    pub env_passthrough: Vec<String>,
    /// Explicit job environment overrides.
    pub env: JobEnv,
}

impl fmt::Debug for LaunchSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LaunchSpec")
            .field("program", &self.program)
            .field("cwd", &self.cwd)
            .field("env_source", &self.env_source)
            .field("env_passthrough", &self.env_passthrough)
            .field("env", &self.env)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod launch_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn launch_defaults_and_round_trips_with_redacted_debug() {
        assert_eq!(
            serde_json::from_value::<LaunchSpec>(json!({})).unwrap(),
            LaunchSpec::default()
        );
        let value = json!({"program":"tool", "args":["private-arg"], "cwd":"work", "env_source":"local",
            "env_passthrough":["LANG"], "env":{"TOKEN":"private-value"}});
        let spec: LaunchSpec = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&spec).unwrap(), value);
        let debug = format!("{spec:?}");
        assert!(debug.contains("TOKEN"));
        assert!(!debug.contains("private-"));
    }
}
