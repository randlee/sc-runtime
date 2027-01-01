//! Profiles reuse invocation launch settings and their redacted Debug representation.
use crate::BackendName;
use serde::{Deserialize, Serialize};

/// How a backend harness treats tool approvals for every session of a profile.
/// [REQ-AI-0036, ANC-004]
///
/// `Ask` sends each approval to the panel and waits for the `decide` operation.
/// `Auto` approves every tool call with no human decision.
///
/// # Examples
/// ```
/// use sc_ai::PermissionMode;
/// assert_eq!(PermissionMode::default(), PermissionMode::Ask);
/// assert_eq!(serde_json::from_str::<PermissionMode>("\"auto\"").unwrap(), PermissionMode::Auto);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Each approval waits for a human decision. The default when the profile sets none.
    #[default]
    Ask,
    /// No tool call waits for a human decision.
    Auto,
}

/// One configured backend harness; the profile id is its key in the `ai.profiles` config map.
#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    pub backend: BackendName,
    /// Model selected by backends that require one.
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub launch: sc_invoke::LaunchSpec,
    pub workspace: Option<String>,
    /// Approval handling applied to new and resumed sessions; `ask` when unset.
    #[serde(default)]
    pub permission: PermissionMode,
}
impl Profile {
    pub(crate) fn effective_cwd(&self) -> Option<&std::path::Path> {
        let workspace = self.workspace.as_deref().map(std::path::Path::new);
        self.launch.cwd.as_deref().or(workspace)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn permission_defaults_to_ask_and_reads_both_modes() {
        let base = json!({"backend": "codex"});
        let unset: Profile = serde_json::from_value(base.clone()).unwrap();
        assert_eq!(unset.permission, PermissionMode::Ask);
        for (text, mode) in [("ask", PermissionMode::Ask), ("auto", PermissionMode::Auto)] {
            let mut value = base.clone();
            value["permission"] = json!(text);
            let profile: Profile = serde_json::from_value(value).unwrap();
            assert_eq!(profile.permission, mode);
        }
        let mut bad = base;
        bad["permission"] = json!("yolo");
        assert!(serde_json::from_value::<Profile>(bad).is_err());
    }
}
