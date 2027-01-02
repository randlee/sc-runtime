//! Shared doctor operation and CLI request.

use serde::{Deserialize, Serialize};

/// Run registered diagnostic checks.
pub const SYSTEM_DOCTOR: sc_command::OpName = sc_command::OpName::new("system.doctor").unwrap();

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct DoctorRequest {
    #[cfg_attr(feature = "cli", arg(long, value_delimiter = ','))]
    pub skip: Vec<String>,
}
