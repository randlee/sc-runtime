//! Public ids, enums and wire types shared by the rows, adapters and operations.
//! Native backend ids and raw protocol payloads never appear here (PRD section 7).

use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[derive(schemars::JsonSchema, utoipa::ToSchema)]
        #[serde(transparent)]
        pub struct $name(pub(crate) i64);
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
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
    utoipa::ToSchema,
)]
#[serde(transparent)]
pub struct RequestId(pub(crate) String);
impl RequestId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Per-session secret a decision must carry; issued with the session snapshot (PRD section 7).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
#[serde(transparent)]
pub struct DecisionToken(pub(crate) String);
impl DecisionToken {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

impl fmt::Debug for DecisionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DecisionToken([redacted])")
    }
}

/// An open backend name registered by a consumer adapter.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
    utoipa::ToSchema,
)]
#[serde(transparent)]
pub struct BackendName(pub(crate) String);
impl BackendName {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Static profile capabilities exposed by the profiles operation.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
    utoipa::ToSchema,
)]
pub struct Capabilities {
    /// Whether the backend can stop an active run.
    pub stop: bool,
    /// Whether the backend supports approval requests.
    pub approvals: bool,
}

/// Lifecycle of one run.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
    utoipa::ToSchema,
)]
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

/// Approval prompts the backends report, classified by the requested tool.
///
/// Command means `Bash` (pi: `bash`). FileChange means `Write`, `Edit`,
/// `MultiEdit`, or `NotebookEdit` (pi: `write` or `edit`). Tool means every
/// other tool. In `PermissionMode::Auto`, an adapter approves a request itself
/// and does not emit `ApprovalRequested` or create a pending approval.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ApprovalKind {
    /// A command execution prompt.
    Command,
    /// A file change prompt.
    FileChange,
    /// Any tool request that is not a command or file change.
    Tool,
}

/// Lifecycle of one approval.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
    utoipa::ToSchema,
)]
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
    /// A failure left the native approval outcome ambiguous.
    Unknown,
}

/// A one-time decision.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// Allow this request once.
    Approve,
    /// Refuse this request once.
    Decline,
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
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct CreateRequest {
    /// Idempotency key.
    pub request_id: RequestId,
    /// Configured profile name; raw paths and unconfigured backends are rejected (ANC-002).
    pub profile: String,
    /// Optional display title.
    pub title: Option<String>,
}

/// A pending approval as shown in a snapshot.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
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
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct RunView {
    /// Public id.
    pub id: RunId,
    /// Current state.
    pub state: RunState,
}

/// Session snapshot: runs, pending approvals, capabilities and the last committed sequence.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct SessionSnapshot {
    /// Public id.
    pub session_id: SessionId,
    /// Bound profile name.
    pub profile: String,
    /// Bound backend.
    pub backend: BackendName,
    /// Bound workspace, if any.
    pub workspace: Option<String>,
    /// Display title.
    pub title: Option<String>,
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
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct SendRequest {
    /// Idempotency key; same id and payload yields one message and one dispatch.
    pub request_id: RequestId,
    /// Target session.
    pub session_id: SessionId,
    /// User text.
    pub text: String,
}

/// `ai.send` response.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct SendResponse {
    /// Run created for this turn.
    pub run_id: RunId,
    /// Sequence of the committed user message.
    pub accepted_seq: u64,
    /// True when the request id was seen before and nothing new was dispatched.
    pub replayed: bool,
}

/// `ai.stop` request.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct StopRequest {
    /// Target session.
    pub session_id: SessionId,
}

/// `ai.stop` response; repeated stops are accepted.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct StopResponse {
    /// The run that was active, if any.
    pub run_id: Option<RunId>,
    /// Its state after the request.
    pub state: Option<RunState>,
}

/// `ai.decide` request.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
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
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct DecideResponse {
    /// Resolved approval.
    pub approval_id: ApprovalId,
    /// Resulting state.
    pub state: ApprovalState,
}

/// `ai.events_after` request: events with `seq > cursor`, oldest first.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct EventsAfterRequest {
    /// Target session.
    pub session_id: SessionId,
    /// Last sequence the caller has; 0 for the start.
    pub cursor: u64,
    /// Page size; the service applies a default and a ceiling.
    pub limit: Option<u32>,
}

/// Typed public event payload. Native request, thread and turn ids stay private.
#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema,
)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum EventPayload {
    /// A message submitted by the user.
    UserMessage {
        /// Message text submitted to the session.
        text: String,
    },
    /// The backend started processing the turn.
    RunStarted,
    /// A fragment of the assistant response.
    TextDelta {
        /// Text to append to the response.
        text: String,
    },
    /// A tool invocation started.
    ToolStarted {
        /// Identifier used to match the tool result.
        tool_id: u64,
        /// Name of the invoked tool.
        name: String,
        /// Input supplied to the tool.
        input: String,
    },
    /// A tool invocation returned a result.
    ToolFinished {
        /// Identifier from the corresponding tool start.
        tool_id: u64,
        /// Whether the invocation succeeded.
        ok: bool,
        /// Bounded output from the tool.
        #[serde(default)]
        output: String,
    },
    /// An action requires a decision from the user.
    ApprovalRequested {
        /// Identifier to include in the decision.
        approval_id: ApprovalId,
        /// Category of action awaiting approval.
        kind: ApprovalKind,
        /// Description of the proposed action.
        summary: String,
    },
    /// A pending approval received a decision.
    ApprovalResolved {
        /// Identifier of the resolved approval.
        approval_id: ApprovalId,
        /// Decision recorded for the action.
        decision: Decision,
    },
    /// The run reached a terminal state.
    RunFinished {
        /// Final state of the run.
        state: RunState,
        /// Error code when the run ended with an error.
        code: Option<String>,
    },
    /// The backend outcome could not be confirmed.
    OutcomeUnknown,
}

/// One configured profile and its static adapter capabilities.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct ProfileView {
    /// Profile identifier to select when creating a session.
    pub id: String,
    /// Backend that handles the session.
    pub backend: BackendName,
    /// Operations supported by this profile.
    pub capabilities: Capabilities,
}

/// `ai.events_after` response page.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema)]
pub struct EventsPage {
    /// Events in sequence order.
    pub events: Vec<crate::store::Event>,
    /// Wire format version of the events in this page.
    pub version: u32,
    /// Cursor for the next call.
    pub next_cursor: u64,
    /// True when more committed events exist beyond this page.
    pub has_more: bool,
}
