//! The backend adapter contract that Ollama, Codex and the fixture adapter implement
//! (PRD section 7, "Rust adapters"). Native ids and raw protocol payloads stay inside
//! the adapter; only the typed items below cross this boundary.

use async_trait::async_trait;
use sc_error::Error;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

use crate::{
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
    /// Resolved environment; Debug lists names only.
    pub env: sc_invoke::JobEnv,
}

/// Result of `open`.
pub struct Opened {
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
    /// Child or daemon failure left side effects ambiguous.
    Unknown,
    /// Ended by `interrupt`.
    Interrupted,
    /// Backend failure; `code` is a wire error code, never a raw payload.
    Failed {
        /// Wire code such as `AI.BACKEND_UNAVAILABLE`.
        code: sc_error::Code,
    },
}

impl RunOutcome {
    pub(crate) fn terminal(self) -> (crate::RunState, Option<String>) {
        match self {
            Self::Completed => (crate::RunState::Completed, None),
            Self::Interrupted => (crate::RunState::Interrupted, None),
            Self::Unknown => (crate::RunState::Unknown, None),
            Self::Failed { code } if code == crate::error::OUTCOME_UNKNOWN => {
                (crate::RunState::Unknown, None)
            }
            Self::Failed { code } => (crate::RunState::Failed, Some(code.wire().into())),
        }
    }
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
        input: String,
    },
    /// A tool ended.
    ToolFinished {
        /// Adapter-local tool call id.
        tool_id: String,
        /// Whether it succeeded.
        ok: bool,
        /// Bounded native tool output, without the native wire envelope.
        output: String,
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

/// Maximum accepted message or accumulated text size in bytes.
pub const MAX_TEXT_BYTES: usize = 64 * 1024;
/// Bound on undelivered backend events.
pub const EVENT_CAPACITY: usize = 64;
const TEXT_BATCH_BYTES: usize = 4096;

/// Nonblocking bounded event sink. Adjacent text is batched before queueing.
#[derive(Clone, Debug)]
pub struct EventSink(Arc<Mutex<SinkState>>);
#[derive(Debug)]
struct SinkState {
    tx: mpsc::Sender<BackendEvent>,
    text: String,
}
#[derive(Debug)]
pub struct EventStream(mpsc::Receiver<BackendEvent>);

pub fn event_channel() -> (EventSink, EventStream) {
    let (tx, rx) = mpsc::channel(EVENT_CAPACITY);
    (
        EventSink(Arc::new(Mutex::new(SinkState {
            tx,
            text: String::new(),
        }))),
        EventStream(rx),
    )
}
impl SinkState {
    fn queue(&self, event: BackendEvent) -> Result<(), Error> {
        self.tx.try_send(event).map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => crate::error::backpressure(),
            mpsc::error::TrySendError::Closed(_) => {
                crate::error::backend_unavailable("event receiver")
            }
        })
    }
    fn flush(&mut self) -> Result<(), Error> {
        if !self.text.is_empty() {
            let text = std::mem::take(&mut self.text);
            self.queue(BackendEvent::TextDelta { text })?;
        }
        Ok(())
    }
}
impl EventSink {
    /// Queue progress without awaiting the writer. A full queue returns AI.BACKPRESSURE.
    pub fn send(&self, event: BackendEvent) -> Result<(), Error> {
        let mut state = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let BackendEvent::TextDelta { text } = event {
            if state.text.len().saturating_add(text.len()) > MAX_TEXT_BYTES {
                return Err(crate::error::text_too_long());
            }
            state.text.push_str(&text);
            if state.text.len() >= TEXT_BATCH_BYTES {
                state.flush()?;
            }
            Ok(())
        } else {
            state.flush()?;
            state.queue(event)
        }
    }
}
impl EventStream {
    pub async fn recv(&mut self) -> Option<BackendEvent> {
        self.0.recv().await
    }
}

/// A backend that can bind logical sessions.
#[async_trait]
pub trait AiAdapter: Send + Sync {
    /// Validate local profile settings before a session is persisted.
    fn validate_profile(&self, _profile: &Profile) -> Result<(), Error> {
        Ok(())
    }

    /// What sessions of this backend can do, without opening one.
    fn capabilities(&self) -> Capabilities;

    /// Check backend reachability without opening a chat session.
    async fn check(&self, profile: &Profile, env: &sc_invoke::Env) -> Result<(), Error>;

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

pub(crate) fn bounded(text: &str) -> String {
    const MARKER: &str = "\n[truncated]";
    if text.len() <= MAX_TEXT_BYTES {
        return text.into();
    }
    let mut end = MAX_TEXT_BYTES - MARKER.len();
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{MARKER}", &text[..end])
}
