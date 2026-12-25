use sc_command::{AccessMode, OpName};
use std::{path::PathBuf, time::Duration};

/// Default timeout for one script call.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// The language and source path of an application script.
#[derive(Clone, Debug)]
pub enum Script {
    Monty(PathBuf),
    Python(PathBuf),
}

/// Registration data shared by script runners.
pub struct ScriptEndpoint {
    pub name: OpName,
    pub script: Script,
    pub access: AccessMode,
    pub timeout: Duration,
}

impl ScriptEndpoint {
    /// Declares an endpoint with read-only access and the default call timeout.
    pub fn new(name: OpName, script: Script) -> Self {
        Self {
            name,
            script,
            access: AccessMode::ReadOnly,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Selects the endpoint's access metadata.
    pub fn access(mut self, access: AccessMode) -> Self {
        self.access = access;
        self
    }

    /// Selects the call timeout without a registration-time limit.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_script_kinds_default_to_read_only_and_ten_seconds() {
        let name = OpName::new("example.script").unwrap();
        for script in [
            Script::Monty("monty.py".into()),
            Script::Python("python.py".into()),
        ] {
            let expected_path = match &script {
                Script::Monty(path) | Script::Python(path) => path.clone(),
            };
            let endpoint = ScriptEndpoint::new(name, script);
            assert_eq!(endpoint.name, name);
            assert_eq!(endpoint.access, AccessMode::ReadOnly);
            assert_eq!(endpoint.timeout, Duration::from_secs(10));
            match endpoint.script {
                Script::Monty(path) | Script::Python(path) => assert_eq!(path, expected_path),
            }
        }
    }

    #[test]
    fn builders_preserve_the_selected_access_and_unrestricted_timeout() {
        for timeout in [Duration::ZERO, Duration::MAX] {
            let endpoint = ScriptEndpoint::new(
                OpName::new("example.script").unwrap(),
                Script::Monty("example.py".into()),
            )
            .access(AccessMode::ReadWrite)
            .timeout(timeout);
            assert_eq!(endpoint.access, AccessMode::ReadWrite);
            assert_eq!(endpoint.timeout, timeout);
        }
    }
}
