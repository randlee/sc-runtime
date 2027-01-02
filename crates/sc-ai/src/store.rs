//! Storage rows use indexed columns plus a checked JSON body on every backend.
use crate::error::session_not_found;
use crate::model::*;
use sc_error::Error;
use sc_storage::{Filter, Tx};
use sc_storage::{StorageRow, StorageValue as V, Transactional, Writer};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::future::Future;

pub trait AiStore:
    Writer<Session> + Writer<Run> + Writer<Event> + Writer<Approval> + Transactional + 'static
{
}
impl<S> AiStore for S where
    S: Writer<Session> + Writer<Run> + Writer<Event> + Writer<Approval> + Transactional + 'static
{
}

fn invalid() -> Error {
    sc_storage::codes::schema_mismatch("invalid AI storage row")
}
pub(crate) fn text(value: &impl Serialize) -> Result<V, Error> {
    serde_json::to_string(value)
        .map(V::Text)
        .map_err(|_| invalid())
}
fn decode_row<T: StorageRow + DeserializeOwned>(
    values: Vec<V>,
    fix: impl FnOnce(&mut T, &[V]) -> Result<(), Error>,
) -> Result<T, Error> {
    let Some(V::Text(body)) = values.last() else {
        return Err(invalid());
    };
    let mut row: T = serde_json::from_str(body).map_err(|_| invalid())?;
    fix(&mut row, &values)?;
    let mut indexed = row.encode()?;
    indexed.pop();
    let mut supplied = values;
    supplied.pop();
    if indexed != supplied {
        return Err(invalid());
    }
    Ok(row)
}
macro_rules! row {
    ($ty:ty, $table:literal, [$($column:literal),+], [$($key:literal),+], $generated:literal, $this:ident => [$($value:expr),+], $row:ident, $values:ident => $set_id:block) => {
        impl StorageRow for $ty {
            const TABLE: &'static str = $table;
            const COLUMNS: &'static [&'static str] = &[$($column,)+ "body"];
            const KEY_COLUMNS: &'static [&'static str] = &[$($key),+];
            const GENERATED_KEY: bool = $generated;
            fn encode(&self) -> Result<Vec<V>, Error> {
                let $this = self;
                Ok(vec![$($value,)+ text(self)?])
            }
            fn decode($values: Vec<V>) -> Result<Self, Error> {
                decode_row($values, |$row: &mut Self, $values| { $set_id Ok(()) })
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub id: SessionId,
    pub request_id: RequestId,
    pub profile: String,
    pub backend: BackendName,
    pub workspace: Option<String>,
    pub title: Option<String>,
    pub native_ref: Option<String>,
    pub decision_token: DecisionToken,
    pub last_seq: u64,
    pub created_ms: i64,
}
row!(Session, "sc_ai_sessions", ["id", "request_id", "profile"], ["id"], true,
    row => [V::Integer(row.id.0), V::Text(row.request_id.0.clone()), V::Text(row.profile.clone())],
    row, values => { let Some(V::Integer(id)) = values.first() else { return Err(invalid()); }; row.id = SessionId(*id); });

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    pub id: RunId,
    pub session_id: SessionId,
    pub request_id: RequestId,
    pub input: String,
    pub accepted_seq: u64,
    pub state: RunState,
    pub started_ms: i64,
    pub ended_ms: Option<i64>,
}
row!(Run, "sc_ai_runs", ["id", "session_id", "request_id", "state"], ["id"], true,
    row => [V::Integer(row.id.0), V::Integer(row.session_id.0), V::Text(row.request_id.0.clone()), text(&row.state)?],
    row, values => { let Some(V::Integer(id)) = values.first() else { return Err(invalid()); }; row.id = RunId(*id); });

// Serde creates the adjacent tag, so there is no Rust field to document.
struct PayloadSchema;

impl utoipa::PartialSchema for PayloadSchema {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::Schema> {
        use utoipa::openapi::{RefOr::T, Schema};
        let mut payload = EventPayload::schema();
        if let T(Schema::OneOf(variants)) = &mut payload {
            for variant in &mut variants.items {
                if let T(Schema::Object(event)) = variant
                    && let Some(T(Schema::Object(kind))) = event.properties.get_mut("kind")
                {
                    kind.description =
                        Some("Identifies the event and the shape of its data.".into());
                }
            }
        }
        payload
    }
}

impl utoipa::ToSchema for PayloadSchema {
    fn name() -> std::borrow::Cow<'static, str> {
        EventPayload::name()
    }

    fn schemas(schemas: &mut Vec<(String, utoipa::openapi::RefOr<utoipa::openapi::Schema>)>) {
        EventPayload::schemas(schemas);
    }
}

/// A committed event in the ordered history of an AI session.
#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema,
)]
pub struct Event {
    /// Session whose history contains this event.
    pub session_id: SessionId,
    /// Sequence number within the session.
    pub seq: u64,
    /// Associated run, if any.
    pub run_id: Option<RunId>,
    /// Event timestamp in milliseconds since the Unix epoch.
    pub at_ms: i64,
    #[serde(flatten)]
    #[schema(value_type = PayloadSchema)]
    pub payload: EventPayload,
}
row!(Event, "sc_ai_events", ["session_id", "seq"], ["session_id", "seq"], false,
    row => [V::Integer(row.session_id.0), V::Integer(i64::try_from(row.seq).map_err(|_| invalid())?)],
    _row, _values => {});

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Approval {
    pub id: ApprovalId,
    pub session_id: SessionId,
    pub run_id: RunId,
    pub native_request: String,
    pub kind: ApprovalKind,
    pub summary: String,
    pub state: ApprovalState,
    pub requested_ms: i64,
    pub resolved_ms: Option<i64>,
}
row!(Approval, "sc_ai_approvals", ["id", "session_id", "run_id", "state"], ["id"], true,
    row => [V::Integer(row.id.0), V::Integer(row.session_id.0), V::Integer(row.run_id.0), text(&row.state)?],
    row, values => { let Some(V::Integer(id)) = values.first() else { return Err(invalid()); }; row.id = ApprovalId(*id); });

pub(crate) async fn get_or<T>(
    read: impl Future<Output = Result<Option<T>, Error>>,
    missing: impl FnOnce() -> Error,
) -> Result<T, Error> {
    read.await?.ok_or_else(missing)
}
pub(crate) fn key(id: i64) -> [V; 1] {
    [V::Integer(id)]
}
pub(crate) fn by_session(id: SessionId) -> Filter {
    Filter::all().eq("session_id", V::Integer(id.0))
}
pub(crate) fn generated(values: &[V]) -> Result<i64, Error> {
    match values {
        [V::Integer(id)] => Ok(*id),
        _ => Err(sc_storage::codes::schema_mismatch(
            "AI key must be one integer",
        )),
    }
}
pub(crate) async fn session_in(tx: &mut impl Tx, id: SessionId) -> Result<Session, Error> {
    get_or(tx.get::<Session>(&key(id.0)), || session_not_found(id.0)).await
}
/// Every retry reads last_seq inside the same transaction as event and projection writes.
pub(crate) async fn append_in(
    tx: &mut impl Tx,
    id: SessionId,
    run_id: Option<RunId>,
    payload: EventPayload,
    at_ms: i64,
) -> Result<u64, Error> {
    let mut session = session_in(tx, id).await?;
    session.last_seq = session
        .last_seq
        .checked_add(1)
        .filter(|seq| i64::try_from(*seq).is_ok())
        .ok_or_else(|| sc_storage::codes::schema_mismatch("AI sequence exhausted"))?;
    tx.insert(&Event {
        session_id: id,
        seq: session.last_seq,
        run_id,
        at_ms,
        payload,
    })
    .await
    .map_err(|error| {
        // Event's only constraint is its generated sequence PK: a collision is allocation contention.
        if error.code() == sc_storage::codes::CONSTRAINT {
            sc_storage::codes::write_conflict("AI event sequence allocation").with_source(error)
        } else {
            error
        }
    })?;
    tx.upsert(&session).await?;
    Ok(session.last_seq)
}
