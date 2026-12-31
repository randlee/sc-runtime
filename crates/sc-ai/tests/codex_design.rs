//! Scratch-only Codex adapter signatures; no session or protocol implementation.
//! The `codex_resume_request` example below is copied from AgentSight,
//! collector/src/server/session_runtime.rs at a29637c2317fa21465c3898c7266663bf9d9cd2e.
//! Its MIT license is in scratchpad/phase-n-codex/AGENTSIGHT-LICENSE.
use sc_ai::{
    ApprovalId, ApprovalKind, DecideRequest, Decision, EventSink, RunId, SessionBinding, SessionId,
};
use sc_error::Error;
use serde_json::{Value, json};
use std::future::Future;

// Copied working code, kept as a protocol reference rather than a final id allocator.
fn codex_resume_request(thread_id: &str) -> Value {
    json!({"method":"thread/resume","id":2,"params":{
        "threadId":thread_id,
        "excludeTurns":true
    }})
}

/// Native request IDs may be string or integer. Never expose them in the UI.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NativeRequestId {
    Integer(i64),
    Text(String),
}

/// Identity of one live app-server process; a restart invalidates its requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ServerGeneration(pub u64);

/// Private route held by the daemon, bound to the originating live server and turn.
#[derive(Clone, Debug)]
pub struct ApprovalRoute {
    pub session_id: SessionId,
    pub run_id: RunId,
    pub approval_id: ApprovalId,
    pub generation: ServerGeneration,
    pub native_request: NativeRequestId,
    /// Optional native callback id; multiple callbacks can share one item.
    pub native_callback: Option<String>,
    pub thread_id: String,
    pub turn_id: String,
    pub item_id: String,
    pub kind: ApprovalKind,
    /// Only one-time choices actually supported by this request.
    pub allowed: Vec<Decision>,
}

/// Marker returned only after session token validation and an atomic pending claim.
/// Its private field intentionally prevents callers from fabricating a permit.
pub struct DecisionPermit {
    approval: ApprovalId,
    generation: ServerGeneration,
    decision: Decision,
}
impl DecisionPermit {
    pub fn approval(&self) -> ApprovalId {
        self.approval
    }
    pub fn generation(&self) -> ServerGeneration {
        self.generation
    }
    pub fn decision(&self) -> Decision {
        self.decision
    }
}

/// Service boundary: verify the per-session token and claim the exact live request.
pub trait DecisionGate: Send + Sync {
    fn authorize_and_claim(
        &self,
        request: &DecideRequest,
        current: ServerGeneration,
    ) -> impl Future<Output = Result<DecisionPermit, Error>> + Send;
}

/// A dispatch write is not proof of an approval's outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DispatchOutcome {
    AwaitingResolution,
    Confirmed,
    Expired,
    Unknown,
}

/// Protocol traffic translated at the adapter boundary, never raw JSON to the UI.
pub enum CodexEvent {
    TextDelta {
        run_id: RunId,
        text: String,
    },
    ToolStarted {
        run_id: RunId,
        /// Extension-owned id, not a native item id.
        tool_id: String,
        name: String,
        summary: String,
    },
    ToolFinished {
        run_id: RunId,
        /// Matches the extension-owned id from ToolStarted.
        tool_id: String,
        result: ToolResult,
    },
    ApprovalRequested(ApprovalRoute),
    ApprovalResolved {
        generation: ServerGeneration,
        native_request: NativeRequestId,
    },
    TurnFinished {
        run_id: RunId,
        status: TerminalStatus,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolResult {
    Succeeded,
    Failed,
    Declined,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalStatus {
    Completed,
    Interrupted,
    Failed,
}

/// One owner drains stdout and dispatches replies, notifications and server requests.
pub trait ServerEvents: Send {
    fn recv(&mut self) -> impl Future<Output = Result<Option<CodexEvent>, Error>> + Send;
}

/// Writer/control half. It is distinct from the reader so approvals do not block reads.
pub trait AppServerClient: Send + Sync {
    fn resume(&self, native_thread: &str) -> impl Future<Output = Result<(), Error>> + Send;
    fn start_turn(
        &self,
        run: RunId,
        text: &str,
        sink: EventSink,
    ) -> impl Future<Output = Result<(), Error>> + Send;
    fn interrupt(&self, run: RunId) -> impl Future<Output = Result<(), Error>> + Send;
    fn decide(
        &self,
        permit: DecisionPermit,
    ) -> impl Future<Output = Result<DispatchOutcome, Error>> + Send;
    fn close(&self) -> impl Future<Output = Result<(), Error>> + Send;
}

/// `S` stands for D9's concrete sc_invoke::Session, not yet present at the base commit.
/// A production connector consumes it and does the initialize/initialized handshake.
pub trait CodexConnector<S>: Send + Sync {
    type Client: AppServerClient;
    type Events: ServerEvents;
    fn connect(
        &self,
        session: S,
        binding: SessionBinding,
    ) -> impl Future<Output = Result<(Self::Client, Self::Events), Error>> + Send;
}

/// Recovery may restore a thread for later work but must not redispatch an ambiguous run.
pub enum RecoveryAction {
    ResumeThread { native_thread: String },
    MarkRunUnknown { run_id: RunId },
    MarkApprovalUnknown { approval_id: ApprovalId },
}

/// Persist unknown state and committed events before exposing the recovered snapshot.
pub trait RecoveryStore: Send + Sync {
    fn recover(
        &self,
        session: SessionId,
    ) -> impl Future<Output = Result<Vec<RecoveryAction>, Error>> + Send;
}

#[test]
fn copied_resume_shape_uses_the_saved_thread() {
    assert_eq!(
        codex_resume_request("thread-1"),
        json!({"method":"thread/resume","id":2,"params":{"threadId":"thread-1","excludeTurns":true}})
    );
}
