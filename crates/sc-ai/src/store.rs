//! `StorageRow` types and the store bound. Schema SQL per backend is applied by the app
//! (ANC-012, ANC-020).

use sc_error::Error;
use sc_storage::{StorageRow, StorageValue, Transactional, Writer};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::model::{
    ApprovalId, ApprovalKind, ApprovalState, BackendKind, DecisionToken, EventKind, RequestId,
    RunId, RunState, SessionId,
};

/// A storage adapter that can hold every AI row and run transactions across them.
pub trait AiStore:
    Writer<Session> + Writer<Run> + Writer<Event> + Writer<Approval> + Transactional + 'static
{
}
impl<S> AiStore for S where
    S: Writer<Session> + Writer<Run> + Writer<Event> + Writer<Approval> + Transactional + 'static
{
}

fn codec_error(e: impl std::fmt::Display) -> Error {
    sc_storage::codes::schema_mismatch(e.to_string())
}

fn body<T: Serialize>(row: &T) -> Result<StorageValue, Error> {
    serde_json::to_string(row)
        .map(StorageValue::Text)
        .map_err(codec_error)
}

fn from_body<T: DeserializeOwned>(text: &str) -> Result<T, Error> {
    serde_json::from_str(text).map_err(codec_error)
}

/// A logical chat session bound to a profile and workspace.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    /// Generated key; `SessionId(0)` before insert.
    pub id: SessionId,
    /// Bound profile name.
    pub profile: String,
    /// Bound backend.
    pub backend: BackendKind,
    /// Bound workspace.
    pub workspace: Option<String>,
    /// Display title.
    pub title: Option<String>,
    /// Backend thread reference; private to the daemon.
    pub native_ref: Option<String>,
    /// Token `decide` requires.
    pub decision_token: DecisionToken,
    /// Last committed event sequence.
    pub last_seq: u64,
    /// Creation time, unix milliseconds.
    pub created_ms: i64,
}

impl StorageRow for Session {
    const TABLE: &'static str = "sc_ai_sessions";
    const COLUMNS: &'static [&'static str] = &["id", "profile", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    const GENERATED_KEY: bool = true;
    fn encode(&self) -> Result<Vec<StorageValue>, Error> {
        Ok(vec![
            StorageValue::Integer(self.id.0),
            StorageValue::Text(self.profile.clone()),
            body(self)?,
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, Error> {
        match values.as_slice() {
            [
                StorageValue::Integer(id),
                StorageValue::Text(profile),
                StorageValue::Text(text),
            ] => {
                let mut row: Self = from_body(text)?;
                if row.profile != *profile {
                    return Err(codec_error("session profile mismatch"));
                }
                row.id = SessionId(*id);
                Ok(row)
            }
            _ => Err(codec_error("invalid session row")),
        }
    }
}

/// One user turn and its backend run.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    /// Generated key.
    pub id: RunId,
    /// Owning session.
    pub session_id: SessionId,
    /// Idempotency key of the `send` that created it.
    pub request_id: RequestId,
    /// Digest of the payload, to detect id reuse with a different message.
    pub payload_digest: String,
    /// Lifecycle state.
    pub state: RunState,
    /// Accept time, unix milliseconds.
    pub started_ms: i64,
    /// Terminal time, unix milliseconds.
    pub ended_ms: Option<i64>,
}

impl StorageRow for Run {
    const TABLE: &'static str = "sc_ai_runs";
    const COLUMNS: &'static [&'static str] = &["id", "session_id", "request_id", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    const GENERATED_KEY: bool = true;
    fn encode(&self) -> Result<Vec<StorageValue>, Error> {
        Ok(vec![
            StorageValue::Integer(self.id.0),
            StorageValue::Integer(self.session_id.0),
            StorageValue::Text(self.request_id.0.clone()),
            body(self)?,
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, Error> {
        match values.as_slice() {
            [
                StorageValue::Integer(id),
                StorageValue::Integer(session),
                StorageValue::Text(request),
                StorageValue::Text(text),
            ] => {
                let mut row: Self = from_body(text)?;
                if row.session_id.0 != *session || row.request_id.0 != *request {
                    return Err(codec_error("run column mismatch"));
                }
                row.id = RunId(*id);
                Ok(row)
            }
            _ => Err(codec_error("invalid run row")),
        }
    }
}

/// One committed event; the append-only source of replay (ANC-008, ANC-012).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    /// Session.
    pub session_id: SessionId,
    /// Per-session sequence from 1.
    pub seq: u64,
    /// Run, when any.
    pub run_id: Option<RunId>,
    /// Commit time, unix milliseconds.
    pub at_ms: i64,
    /// Type tag.
    pub kind: EventKind,
    /// Typed payload.
    pub data: serde_json::Value,
}

impl StorageRow for Event {
    const TABLE: &'static str = "sc_ai_events";
    const COLUMNS: &'static [&'static str] = &["session_id", "seq", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["session_id", "seq"];
    fn encode(&self) -> Result<Vec<StorageValue>, Error> {
        let seq = i64::try_from(self.seq).map_err(codec_error)?;
        Ok(vec![
            StorageValue::Integer(self.session_id.0),
            StorageValue::Integer(seq),
            body(self)?,
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, Error> {
        match values.as_slice() {
            [
                StorageValue::Integer(session),
                StorageValue::Integer(seq),
                StorageValue::Text(text),
            ] => {
                let row: Self = from_body(text)?;
                if row.session_id.0 != *session || i64::try_from(row.seq).ok() != Some(*seq) {
                    return Err(codec_error("event key mismatch"));
                }
                Ok(row)
            }
            _ => Err(codec_error("invalid event row")),
        }
    }
}

/// A backend approval request and its resolution.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Approval {
    /// Generated key.
    pub id: ApprovalId,
    /// Owning session.
    pub session_id: SessionId,
    /// Owning run.
    pub run_id: RunId,
    /// Native request id; private to the daemon.
    pub native_request: String,
    /// Prompt kind.
    pub kind: ApprovalKind,
    /// Human-readable summary.
    pub summary: String,
    /// Lifecycle state.
    pub state: ApprovalState,
    /// Request time, unix milliseconds.
    pub requested_ms: i64,
    /// Resolution time, unix milliseconds.
    pub resolved_ms: Option<i64>,
}

impl StorageRow for Approval {
    const TABLE: &'static str = "sc_ai_approvals";
    const COLUMNS: &'static [&'static str] = &["id", "session_id", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    const GENERATED_KEY: bool = true;
    fn encode(&self) -> Result<Vec<StorageValue>, Error> {
        Ok(vec![
            StorageValue::Integer(self.id.0),
            StorageValue::Integer(self.session_id.0),
            body(self)?,
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, Error> {
        match values.as_slice() {
            [
                StorageValue::Integer(id),
                StorageValue::Integer(session),
                StorageValue::Text(text),
            ] => {
                let mut row: Self = from_body(text)?;
                if row.session_id.0 != *session {
                    return Err(codec_error("approval session mismatch"));
                }
                row.id = ApprovalId(*id);
                Ok(row)
            }
            _ => Err(codec_error("invalid approval row")),
        }
    }
}
