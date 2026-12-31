//! Profiles reuse invocation launch settings and their redacted Debug representation.
use crate::BackendName;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    pub backend: BackendName,
    #[serde(default)]
    pub launch: sc_invoke::LaunchSpec,
    pub workspace: Option<String>,
}
