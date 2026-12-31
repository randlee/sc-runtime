//! Optional AI chat sessions for sc-runtime apps (ANC-019). Sessions, runs, events and
//! approvals live in `sc-storage` (ANC-012); backends plug in through [`AiAdapter`];
//! commands are `sc-command` operations (ANC-003). See DESIGN.md for the item map.
#![forbid(unsafe_code)]

pub mod adapter;
pub mod error;
pub mod fixture;
pub mod model;
pub mod ops;
pub mod profile;
pub mod store;

pub use adapter::{
    AiAdapter, AiSessionHandle, ApprovalResolution, BackendEvent, EventSink, EventStream, Opened,
    RunOutcome, RunStart, SessionBinding, event_channel,
};
pub use error::AiError;
pub use fixture::FixtureAdapter;
pub use model::*;
#[cfg(feature = "server")]
pub use ops::register;
pub use ops::{AdapterRegistry, Ai, AiHost};
pub use profile::{EnvSourceName, Profile, ProfileSet, SecretString};
pub use store::{AiStore, Approval, Event, Run, Session};
