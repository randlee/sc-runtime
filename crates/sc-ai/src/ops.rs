//! The `Ai` service and the sc-command operations over it (ANC-003, ANC-021).

use std::{collections::HashMap, sync::Arc};

use sc_command::OpName;
use sc_error::Error;
use sc_storage::{Dir, Filter, Query, Reader, StorageValue, Tx};

use crate::{
    adapter::AiAdapter,
    error::{invalid_cursor, no_backend, not_built, profile_not_found, session_not_found},
    model::*,
    profile::ProfileSet,
    store::{AiStore, Approval, Event, Run, Session},
};

/// `ai.create` operation name.
pub const AI_CREATE: OpName = OpName::new("ai.create").unwrap();
/// `ai.send` operation name.
pub const AI_SEND: OpName = OpName::new("ai.send").unwrap();
/// `ai.stop` operation name.
pub const AI_STOP: OpName = OpName::new("ai.stop").unwrap();
/// `ai.decide` operation name.
pub const AI_DECIDE: OpName = OpName::new("ai.decide").unwrap();
/// `ai.events_after` operation name.
pub const AI_EVENTS_AFTER: OpName = OpName::new("ai.events_after").unwrap();

/// Default and maximum `events_after` page sizes.
pub const DEFAULT_PAGE: u32 = 100;
/// Ceiling for `events_after` page size.
pub const MAX_PAGE: u32 = 500;
const RECENT_RUNS: u64 = 20;

/// Host-provided time and token source, so tests are deterministic and the daemon
/// supplies a CSPRNG for decision tokens.
pub trait AiHost: Send + Sync {
    /// Current time, unix milliseconds.
    fn now_ms(&self) -> i64;
    /// A fresh unguessable decision token.
    fn new_token(&self) -> DecisionToken;
}

/// Adapters by backend kind.
#[derive(Clone, Default)]
pub struct AdapterRegistry(HashMap<BackendKind, Arc<dyn AiAdapter>>);

impl AdapterRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the adapter for a backend, replacing any earlier one.
    pub fn with(mut self, kind: BackendKind, adapter: Arc<dyn AiAdapter>) -> Self {
        self.0.insert(kind, adapter);
        self
    }

    /// Finds the adapter for a backend.
    pub fn get(&self, kind: BackendKind) -> Option<&Arc<dyn AiAdapter>> {
        self.0.get(&kind)
    }
}

/// The chat service over one store.
pub struct Ai<S> {
    store: Arc<S>,
    profiles: Arc<ProfileSet>,
    adapters: AdapterRegistry,
    host: Arc<dyn AiHost>,
}

impl<S> Clone for Ai<S> {
    fn clone(&self) -> Self {
        Self {
            store: self.store.clone(),
            profiles: self.profiles.clone(),
            adapters: self.adapters.clone(),
            host: self.host.clone(),
        }
    }
}

impl<S: AiStore> Ai<S> {
    /// Builds the service.
    pub fn new(
        store: S,
        profiles: ProfileSet,
        adapters: AdapterRegistry,
        host: Arc<dyn AiHost>,
    ) -> Self {
        Self {
            store: Arc::new(store),
            profiles: Arc::new(profiles),
            adapters,
            host,
        }
    }

    /// Creates a session bound to a configured profile and its workspace.
    ///
    /// # Errors
    /// `AI.PROFILE_NOT_FOUND`, `AI.NO_BACKEND`, or a storage error.
    pub async fn create(&self, request: CreateRequest) -> Result<SessionSnapshot, Error> {
        let profile = self
            .profiles
            .get(&request.profile)
            .ok_or_else(|| profile_not_found(&request.profile))?;
        if self.adapters.get(profile.backend).is_none() {
            return Err(no_backend(profile.backend.as_str()));
        }
        let template = Session {
            id: SessionId(0),
            profile: request.profile,
            backend: profile.backend,
            workspace: profile.workspace.clone(),
            title: request.title,
            native_ref: None,
            decision_token: self.host.new_token(),
            last_seq: 0,
            created_ms: self.host.now_ms(),
        };
        let key = self
            .store
            .transaction(|tx| {
                let row = template.clone();
                Box::pin(async move { tx.insert(&row).await })
            })
            .await?;
        let [StorageValue::Integer(id)] = key.as_slice() else {
            return Err(sc_storage::codes::schema_mismatch(
                "generated session key must be one integer",
            ));
        };
        self.snapshot(SessionId(*id)).await
    }

    /// Reads a session snapshot.
    ///
    /// # Errors
    /// `AI.SESSION_NOT_FOUND` or a storage error.
    pub async fn snapshot(&self, id: SessionId) -> Result<SessionSnapshot, Error> {
        let session = <S as Reader<Session>>::get(&*self.store, &[StorageValue::Integer(id.0)])
            .await?
            .ok_or_else(|| session_not_found(id.0))?;
        let by_session = || Filter::all().eq("session_id", StorageValue::Integer(id.0));
        let mut runs: Vec<Run> = <S as Reader<Run>>::select(
            &*self.store,
            &Query::new(by_session())
                .order("id", Dir::Desc)
                .limit(RECENT_RUNS),
        )
        .await?;
        runs.reverse();
        let approvals: Vec<Approval> = <S as Reader<Approval>>::select(
            &*self.store,
            &Query::new(by_session()).order("id", Dir::Asc),
        )
        .await?;
        let capabilities = self
            .adapters
            .get(session.backend)
            .map(|adapter| adapter.capabilities())
            .unwrap_or_default();
        Ok(SessionSnapshot {
            session_id: id,
            profile: session.profile,
            backend: session.backend,
            workspace: session.workspace,
            title: session.title,
            capabilities,
            runs: runs
                .into_iter()
                .map(|run| RunView {
                    id: run.id,
                    state: run.state,
                })
                .collect(),
            pending_approvals: approvals
                .into_iter()
                .filter(|approval| approval.state == ApprovalState::Pending)
                .map(|approval| ApprovalView {
                    id: approval.id,
                    run_id: approval.run_id,
                    kind: approval.kind,
                    summary: approval.summary,
                    state: approval.state,
                })
                .collect(),
            last_seq: session.last_seq,
            decision_token: session.decision_token,
        })
    }

    /// Accepts a user message, persists it, then dispatches. Not built in wave 1.
    ///
    /// # Errors
    /// `AI.NOT_BUILT` until the session runner lands.
    pub async fn send(&self, _request: SendRequest) -> Result<SendResponse, Error> {
        Err(not_built("ai.send"))
    }

    /// Stops the active run. Not built in wave 1.
    ///
    /// # Errors
    /// `AI.NOT_BUILT` until the session runner lands.
    pub async fn stop(&self, _request: StopRequest) -> Result<StopResponse, Error> {
        Err(not_built("ai.stop"))
    }

    /// Resolves an approval. Not built in wave 1.
    ///
    /// # Errors
    /// `AI.NOT_BUILT` until approvals land.
    pub async fn decide(&self, _request: DecideRequest) -> Result<DecideResponse, Error> {
        Err(not_built("ai.decide"))
    }

    /// Returns committed events with `seq > cursor`, oldest first.
    ///
    /// # Errors
    /// `AI.SESSION_NOT_FOUND`, `AI.INVALID_CURSOR`, or a storage error.
    pub async fn events_after(&self, request: EventsAfterRequest) -> Result<EventsPage, Error> {
        let cursor = i64::try_from(request.cursor)
            .map_err(|_| invalid_cursor(request.cursor.to_string()))?;
        let id = request.session_id;
        if <S as Reader<Session>>::get(&*self.store, &[StorageValue::Integer(id.0)])
            .await?
            .is_none()
        {
            return Err(session_not_found(id.0));
        }
        let limit = u64::from(request.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE));
        let filter = Filter::all()
            .eq("session_id", StorageValue::Integer(id.0))
            .gt("seq", StorageValue::Integer(cursor));
        let mut rows: Vec<Event> = <S as Reader<Event>>::select(
            &*self.store,
            &Query::new(filter).order("seq", Dir::Asc).limit(limit + 1),
        )
        .await?;
        let has_more = rows.len() as u64 > limit;
        rows.truncate(limit as usize);
        let next_cursor = rows.last().map_or(request.cursor, |row| row.seq);
        Ok(EventsPage {
            events: rows
                .into_iter()
                .map(|row| EventView {
                    version: EVENT_VERSION,
                    session_id: row.session_id,
                    run_id: row.run_id,
                    seq: row.seq,
                    at_ms: row.at_ms,
                    kind: row.kind,
                    data: row.data,
                })
                .collect(),
            next_cursor,
            has_more,
        })
    }
}

/// Adds `ai.create`, `ai.send`, `ai.stop`, `ai.decide` and `ai.events_after` to `ops`.
/// `ai.events_after` is read-only; the rest are read-write.
#[cfg(feature = "server")]
pub fn register<X, S>(ops: &mut sc_command::Ops<X>, surfaces: sc_command::Surfaces, ai: Ai<S>)
where
    X: Send + Sync + 'static,
    S: AiStore,
{
    use sc_command::AccessMode::{ReadOnly, ReadWrite};
    macro_rules! bind {
        ($name:expr, $mode:expr, $req:ty, $method:ident) => {{
            let ai = ai.clone();
            ops.add_with_access($name, surfaces, $mode, move |request: $req| {
                let ai = ai.clone();
                async move { ai.$method(request).await }
            });
        }};
    }
    bind!(AI_CREATE, ReadWrite, CreateRequest, create);
    bind!(AI_SEND, ReadWrite, SendRequest, send);
    bind!(AI_STOP, ReadWrite, StopRequest, stop);
    bind!(AI_DECIDE, ReadWrite, DecideRequest, decide);
    bind!(AI_EVENTS_AFTER, ReadOnly, EventsAfterRequest, events_after);
}
