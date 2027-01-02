//! Optional AI chat sessions for sc-runtime apps (ANC-019). Sessions, runs, events and
//! approvals live in `sc-storage` (ANC-012); backends plug in through [`AiAdapter`];
//! commands are `sc-command` operations (ANC-003). The application applies the per-backend SQL schema before constructing Ai.
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

mod adapter;
mod claude;
mod codex;
pub mod error;
#[cfg(any(test, feature = "test-util"))]
mod fixture;
mod model;
#[cfg(feature = "ollama")]
mod ollama;
mod ops;
mod pi;
mod profile;
mod session_id;
mod sse;
mod store;
mod version;

pub use adapter::{
    AiAdapter, AiSessionHandle, ApprovalResolution, BackendEvent, EVENT_CAPACITY, EventSink,
    EventStream, MAX_TEXT_BYTES, Opened, RunOutcome, RunStart, SessionBinding, event_channel,
};
pub use claude::{ClaudeAdapter, MIN_CLAUDE_VERSION};
pub use codex::CodexAdapter;
pub use error::AiError;
#[cfg(any(test, feature = "test-util"))]
pub use fixture::FixtureAdapter;
pub use model::{
    ApprovalId, ApprovalKind, ApprovalState, ApprovalView, BackendName, Capabilities,
    CreateRequest, DecideRequest, DecideResponse, Decision, DecisionToken, EVENT_VERSION,
    EventPayload, EventsAfterRequest, EventsPage, Message, ProfileView, RequestId, Role, RunId,
    RunState, RunView, SendRequest, SendResponse, SessionId, SessionSnapshot, StopRequest,
    StopResponse,
};
#[cfg(feature = "ollama")]
pub use ollama::OllamaAdapter;
pub use ops::{
    AI_CREATE, AI_DECIDE, AI_EVENTS_AFTER, AI_PROFILES, AI_SEND, AI_STOP, AdapterRegistry, Ai,
    AiHost, DEFAULT_PAGE, MAX_PAGE, describe, register,
};
pub use pi::{MIN_PI_VERSION, PiAdapter};
pub use profile::{PermissionMode, Profile};
pub use session_id::new_native_session_id;
pub use store::{AiStore, Approval, Event, Run, Session};

/// Job kind used to select AI session defaults in [`sc_invoke::EnvSources`].
pub const AI_JOB_KIND: &str = "ai-session";

/// SQLite schema; the application applies it on its existing writer.
pub const SQLITE_SCHEMA: &str = include_str!("../sql/sqlite.sql");
/// PostgreSQL schema; the application applies it on its existing writer.
pub const POSTGRES_SCHEMA: &str = include_str!("../sql/postgres.sql");
/// MySQL schema; the application applies it on its existing writer.
pub const MYSQL_SCHEMA: &str = include_str!("../sql/mysql.sql");
