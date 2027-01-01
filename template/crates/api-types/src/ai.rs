//! AI operation names and CLI request bodies. These consumer-owned types keep
//! the generated CLI independent of the optional `sc-ai` dependency.

use serde::{Deserialize, Serialize};

pub const AI_CREATE: sc_command::OpName = sc_command::OpName::new("ai.create").unwrap();
pub const AI_SEND: sc_command::OpName = sc_command::OpName::new("ai.send").unwrap();
pub const AI_STOP: sc_command::OpName = sc_command::OpName::new("ai.stop").unwrap();
pub const AI_DECIDE: sc_command::OpName = sc_command::OpName::new("ai.decide").unwrap();
pub const AI_EVENTS_AFTER: sc_command::OpName =
    sc_command::OpName::new("ai.events_after").unwrap();
pub const AI_PROFILES: sc_command::OpName = sc_command::OpName::new("ai.profiles").unwrap();
pub const SYSTEM_DOCTOR: sc_command::OpName = sc_command::OpName::new("system.doctor").unwrap();

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct CreateRequest {
    #[cfg_attr(feature = "cli", arg(long))]
    pub request_id: String,
    #[cfg_attr(feature = "cli", arg(long))]
    pub profile: String,
    #[cfg_attr(feature = "cli", arg(long))]
    pub title: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct SendRequest {
    #[cfg_attr(feature = "cli", arg(long))]
    pub request_id: String,
    #[cfg_attr(feature = "cli", arg(long))]
    pub session_id: i64,
    #[cfg_attr(feature = "cli", arg(long))]
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct SessionRequest {
    #[cfg_attr(feature = "cli", arg(long))]
    pub session_id: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct DecideRequest {
    #[cfg_attr(feature = "cli", arg(long))]
    pub session_id: i64,
    #[cfg_attr(feature = "cli", arg(long))]
    pub approval_id: i64,
    #[cfg_attr(feature = "cli", arg(long))]
    pub decision_token: String,
    #[cfg_attr(feature = "cli", arg(long))]
    pub decision: Decision,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "cli", derive(clap::ValueEnum))]
pub enum Decision {
    Approve,
    Decline,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct EventsAfterRequest {
    #[cfg_attr(feature = "cli", arg(long))]
    pub session_id: i64,
    #[cfg_attr(feature = "cli", arg(long, default_value_t = 0))]
    pub cursor: u64,
    #[cfg_attr(feature = "cli", arg(long))]
    pub limit: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct DoctorRequest {
    #[cfg_attr(feature = "cli", arg(long, value_delimiter = ','))]
    pub skip: Vec<String>,
}
