//! The backend adapter contract that Ollama, Codex and the fixture adapter implement
//! (PRD section 7, "Rust adapters"). Native ids and raw protocol payloads stay inside
//! the adapter; only the typed items below cross this boundary.

use async_trait::async_trait;
use sc_error::Error;
use tokio::sync::mpsc;

use crate::{
    error::sink_closed,
    model::{ApprovalKind, Capabilities, Decision, Message, RunId, SessionId},
    profile::Profile,
};

/// What `open` binds a logical session to.
#[derive(Clone, Debug)]
pub struct SessionBinding {
    /// Public session id.
    pub session_id: SessionId,
    /// The resolved profile; the adapter may only use its launch settings.
    pub profile: Profile,
    /// Backend thread reference saved from an earlier open, to resume (ANC-005).
    pub native_ref: Option<String>,
}

/// Result of `open`.
pub struct Opened {
    /// What the bound session supports.
    pub capabilities: Capabilities,
    /// Backend thread reference to save on the session row, when it changed.
    pub native_ref: Option<String>,
    /// The live handle.
    pub handle: Box<dyn AiSessionHandle>,
}

/// One turn to dispatch.
#[derive(Clone, Debug)]
pub struct RunStart {
    /// Public run id.
    pub run_id: RunId,
    /// Completed history the extension chooses to replay (Ollama uses it; Codex ignores it).
    pub history: Vec<Message>,
    /// The accepted user message.
    pub input: String,
}

/// How a run ended, as the backend reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    /// Normal completion.
    Completed,
    /// Ended by `interrupt`.
    Interrupted,
    /// Backend failure; `code` is a wire error code, never a raw payload.
    Failed {
        /// Wire code such as `AI.BACKEND_UNAVAILABLE`.
        code: String,
    },
}

/// Progress the adapter reports; the service commits each as an event.
#[derive(Clone, Debug, PartialEq)]
pub enum BackendEvent {
    /// Assistant text.
    TextDelta {
        /// Text chunk.
        text: String,
    },
    /// A tool began.
    ToolStarted {
        /// Adapter-local tool call id.
        tool_id: String,
        /// Tool name.
        name: String,
        /// Typed, redacted input summary.
        input: serde_json::Value,
    },
    /// A tool ended.
    ToolFinished {
        /// Adapter-local tool call id.
        tool_id: String,
        /// Whether it succeeded.
        ok: bool,
    },
    /// The backend asks for a decision.
    ApprovalRequested {
        /// Native request id; stays private to the daemon.
        native_request: String,
        /// Prompt kind.
        kind: ApprovalKind,
        /// Human-readable summary.
        summary: String,
    },
    /// Terminal event of a run; exactly one per run.
    Finished(RunOutcome),
}

/// A decision forwarded to the matching native request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalResolution {
    /// Native request id from `ApprovalRequested`.
    pub native_request: String,
    /// One-time decision.
    pub decision: Decision,
}

/// Sending half of a run's progress stream. Unbounded so adapters never wait on the
/// service; the service batches text deltas before it commits them.
#[derive(Clone, Debug)]
pub struct EventSink(mpsc::UnboundedSender<BackendEvent>);

/// Receiving half of a run's progress stream.
#[derive(Debug)]
pub struct EventStream(mpsc::UnboundedReceiver<BackendEvent>);

/// Creates a connected sink and stream.
pub fn event_channel() -> (EventSink, EventStream) {
    let (tx, rx) = mpsc::unbounded_channel();
    (EventSink(tx), EventStream(rx))
}

impl EventSink {
    /// Reports one event.
    ///
    /// # Errors
    /// Returns `AI.SINK_CLOSED` when the service dropped the stream.
    pub fn send(&self, event: BackendEvent) -> Result<(), Error> {
        self.0.send(event).map_err(|_| sink_closed())
    }
}

impl EventStream {
    /// Waits for the next event; `None` once every sink is dropped and the queue is empty.
    pub async fn recv(&mut self) -> Option<BackendEvent> {
        self.0.recv().await
    }
}

/// A backend that can bind logical sessions.
#[async_trait]
pub trait AiAdapter: Send + Sync {
    /// What sessions of this backend can do, without opening one.
    fn capabilities(&self) -> Capabilities;

    /// Binds a logical session; spawns or connects as the backend needs.
    ///
    /// # Errors
    /// `AI.BACKEND_UNAVAILABLE`, `AI.MODEL_MISSING`, `AI.CODEX_UNAUTHENTICATED` or
    /// `AI.WORKSPACE_REFUSED`.
    async fn open(&self, binding: SessionBinding) -> Result<Opened, Error>;
}

/// A bound session. Commands return when accepted; progress arrives on the sink.
#[async_trait]
pub trait AiSessionHandle: Send {
    /// Dispatches one turn; events for it flow to `sink`, ending in exactly one `Finished`.
    async fn start_run(&mut self, start: RunStart, sink: EventSink) -> Result<(), Error>;

    /// Interrupts the active run; the backend's terminal result still arrives as `Finished`.
    async fn interrupt(&mut self, run_id: RunId) -> Result<(), Error>;

    /// Forwards a decision to the matching native request.
    async fn decide(&mut self, resolution: ApprovalResolution) -> Result<(), Error>;

    /// Releases the backend's resources.
    async fn close(&mut self) -> Result<(), Error>;
}
