//! Profiles reuse invocation launch settings and their redacted Debug representation.
use crate::BackendName;
use serde::{Deserialize, Serialize};

/// Permission policy applied by an AI backend to tool calls.
///
/// `Ask` is the default. `Auto` is never selected by default and applies only
/// when the operator explicitly sets it. Adapters in `Auto` mode approve an
/// approval request themselves; they do not emit `ApprovalRequested` or add a
/// pending approval.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Require the operator to approve each tool request.
    #[default]
    Ask,
    /// Let the backend approve tool requests when explicitly configured.
    Auto,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    pub backend: BackendName,
    /// Model selected by backends that require one.
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub launch: sc_invoke::LaunchSpec,
    pub workspace: Option<String>,
    /// Permission policy for sessions created with this profile.
    #[serde(default)]
    pub permission: PermissionMode,
}
impl Profile {
    pub(crate) fn effective_cwd(&self) -> Option<&std::path::Path> {
        let workspace = self.workspace.as_deref().map(std::path::Path::new);
        self.launch.cwd.as_deref().or(workspace)
    }
}
