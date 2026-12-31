//! Public ids, enums and wire types shared by the rows, adapters and operations.
//! Native backend ids and raw protocol payloads never appear here (PRD section 7).

use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
        #[serde(transparent)]
        pub struct $name(pub i64);
        impl $name {
            /// Returns the numeric id.
            pub fn get(self) -> i64 {
                self.0
            }
        }
        impl From<i64> for $name {
            fn from(id: i64) -> Self {
                Self(id)
            }
        }
    };
}

id_type!(
    /// Public session id; stable across reloads and independent of any native thread id.
    SessionId
);
id_type!(
    /// Public run id (one user turn).
    RunId
);
id_type!(
    /// Public approval id.
    ApprovalId
);

/// Client-chosen idempotency key for a command (ANC-003).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
#[serde(transparent)]
pub struct RequestId(pub String);

/// Per-session secret a decision must carry; issued with the session snapshot (PRD section 7).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
#[serde(transparent)]
pub struct DecisionToken(pub String);

impl fmt::Debug for DecisionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DecisionToken([redacted])")
    }
}

/// Which adapter serves a profile.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum BackendKind {
    /// Ollama native chat endpoint.
    Ollama,
    /// Codex app-server child.
    Codex,
    /// Deterministic scripted adapter for tests and fixture mode.
    #[default]
    Fixture,
}

impl BackendKind {
    /// Stable lowercase name used in errors and logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::Codex => "codex",
            Self::Fixture => "fixture",
        }
    }
}

/// What a bound session supports; reported by `AiAdapter::open`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct Capabilities {
    /// Text arrives as deltas.
    pub streaming_text: bool,
    /// The backend runs tools and reports them.
    pub tools: bool,
    /// The backend asks for approvals that `decide` can resolve.
    pub approvals: bool,
    /// `interrupt` acts on the active run.
    pub interrupt: bool,
    /// The backend keeps its own history and resumes it.
    pub native_resume: bool,
}

/// Lifecycle of one run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    /// Accepted and persisted; not yet dispatched.
    Accepted,
    /// Dispatched to the backend.
    Running,
    /// Backend reported completion.
    Completed,
    /// Stopped on request; transcript kept.
    Interrupted,
    /// Backend reported failure.
    Failed,
    /// A crash left the outcome ambiguous; never redispatched automatically (ANC-009).
    Unknown,
}

impl RunState {
    /// True while the run blocks further turns in its session.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Accepted | Self::Running)
    }
}

/// Approval prompts the prototype supports (PRD section 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ApprovalKind {
    /// A command execution prompt.
    Command,
    /// A file change prompt.
    FileChange,
}

/// Lifecycle of one approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ApprovalState {
    /// Waiting for a decision.
    Pending,
    /// Approved once.
    Approved,
    /// Declined once.
    Declined,
    /// The run ended or the backend withdrew the request.
    Expired,
}

/// A one-time decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// Allow this request once.
    Approve,
    /// Refuse this request once.
    Decline,
}

/// Kinds of committed event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// Accepted user message.
    UserMessage,
    /// Run dispatched.
    RunStarted,
    /// Assistant text delta.
    TextDelta,
    /// Tool began.
    ToolStarted,
    /// Tool ended.
    ToolFinished,
    /// Approval requested.
    ApprovalRequested,
    /// Approval resolved.
    ApprovalResolved,
    /// Run reached a terminal state.
    RunFinished,
    /// Recovery marked the outcome unknown.
    OutcomeUnknown,
}

/// Current event wire version.
pub const EVENT_VERSION: u32 = 1;

/// Author of a transcript message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The human.
    User,
    /// The model.
    Assistant,
}

/// One completed transcript message replayed to a backend as history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Author.
    pub role: Role,
    /// Text.
    pub text: String,
}

// ---- Operation request and response types (ANC-003, ANC-021) ----

/// `ai.create` request.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct CreateRequest {
    /// Idempotency key.
    pub request_id: RequestId,
    /// Configured profile name; raw paths and unconfigured backends are rejected (ANC-002).
    pub profile: String,
    /// Optional display title.
    pub title: Option<String>,
}

/// A pending approval as shown in a snapshot.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct ApprovalView {
    /// Public id.
    pub id: ApprovalId,
    /// Owning run.
    pub run_id: RunId,
    /// Prompt kind.
    pub kind: ApprovalKind,
    /// Human-readable summary.
    pub summary: String,
    /// Current state.
    pub state: ApprovalState,
}

/// A run as shown in a snapshot.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct RunView {
    /// Public id.
    pub id: RunId,
    /// Current state.
    pub state: RunState,
}

/// Session snapshot: runs, pending approvals, capabilities and the last committed sequence.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct SessionSnapshot {
    /// Public id.
    pub session_id: SessionId,
    /// Bound profile name.
    pub profile: String,
    /// Bound backend.
    pub backend: BackendKind,
    /// Bound workspace, if any.
    pub workspace: Option<String>,
    /// Display title.
    pub title: Option<String>,
    /// What the backend supports.
    pub capabilities: Capabilities,
    /// Recent runs.
    pub runs: Vec<RunView>,
    /// Approvals awaiting a decision.
    pub pending_approvals: Vec<ApprovalView>,
    /// Last committed event sequence; resume with this as the cursor.
    pub last_seq: u64,
    /// Token `ai.decide` requires.
    pub decision_token: DecisionToken,
}

/// `ai.send` request.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct SendRequest {
    /// Idempotency key; same id and payload yields one message and one dispatch.
    pub request_id: RequestId,
    /// Target session.
    pub session_id: SessionId,
    /// User text.
    pub text: String,
}

/// `ai.send` response.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct SendResponse {
    /// Run created for this turn.
    pub run_id: RunId,
    /// Sequence of the committed user message.
    pub accepted_seq: u64,
    /// True when the request id was seen before and nothing new was dispatched.
    pub replayed: bool,
}

/// `ai.stop` request.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct StopRequest {
    /// Target session.
    pub session_id: SessionId,
}

/// `ai.stop` response; repeated stops are accepted.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct StopResponse {
    /// The run that was active, if any.
    pub run_id: Option<RunId>,
    /// Its state after the request.
    pub state: Option<RunState>,
}

/// `ai.decide` request.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct DecideRequest {
    /// Target session.
    pub session_id: SessionId,
    /// Approval to resolve.
    pub approval_id: ApprovalId,
    /// Token from the session snapshot.
    pub decision_token: DecisionToken,
    /// One-time decision.
    pub decision: Decision,
}

/// `ai.decide` response.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct DecideResponse {
    /// Resolved approval.
    pub approval_id: ApprovalId,
    /// Resulting state.
    pub state: ApprovalState,
}

/// `ai.events_after` request: events with `seq > cursor`, oldest first.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct EventsAfterRequest {
    /// Target session.
    pub session_id: SessionId,
    /// Last sequence the caller has; 0 for the start.
    pub cursor: u64,
    /// Page size; the service applies a default and a ceiling.
    pub limit: Option<u32>,
}

/// One committed event as replayed to clients.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct EventView {
    /// Wire version, [`EVENT_VERSION`].
    pub version: u32,
    /// Session.
    pub session_id: SessionId,
    /// Run, when the event belongs to one.
    pub run_id: Option<RunId>,
    /// Per-session sequence, gap-free from 1.
    pub seq: u64,
    /// Unix milliseconds.
    pub at_ms: i64,
    /// Type tag.
    pub kind: EventKind,
    /// Typed payload for `kind`.
    #[cfg_attr(feature = "server", schema(value_type = Object))]
    pub data: serde_json::Value,
}

/// `ai.events_after` response page.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema, utoipa::ToSchema))]
pub struct EventsPage {
    /// Events in sequence order.
    pub events: Vec<EventView>,
    /// Cursor for the next call.
    pub next_cursor: u64,
    /// True when more committed events exist beyond this page.
    pub has_more: bool,
}
