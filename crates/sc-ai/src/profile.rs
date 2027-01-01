//! Profiles reuse invocation launch settings and their redacted Debug representation.
use crate::BackendName;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    pub backend: BackendName,
    /// Model selected by backends that require one.
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub launch: sc_invoke::LaunchSpec,
    pub workspace: Option<String>,
}
impl Profile {
    pub(crate) fn effective_cwd(&self) -> Option<&std::path::Path> {
        let workspace = self.workspace.as_deref().map(std::path::Path::new);
        self.launch.cwd.as_deref().or(workspace)
    }
}
