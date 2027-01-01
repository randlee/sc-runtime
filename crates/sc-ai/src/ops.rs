//! Persisted AI commands and one live backend handle per session.
use crate::error::command_conflict as conflict;
use crate::{
    adapter::*,
    error::*,
    model::*,
    profile::Profile,
    store::{
        AiStore, Approval, Event, Run, Session, append_in, by_session, generated, get_or, key,
        session_in,
    },
};
use sc_command::{Doctor, DoctorLevel, Finding};
use sc_error::Error;
use sc_storage::{Dir, Filter, Query, Reader, StorageValue as V, Tx};
use std::{
    collections::{BTreeMap, HashMap},
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
};
use tokio::sync::{Mutex as AsyncMutex, Notify, broadcast, oneshot};

pub const AI_CREATE: &str = "ai.create";
pub const AI_SEND: &str = "ai.send";
pub const AI_STOP: &str = "ai.stop";
pub const AI_DECIDE: &str = "ai.decide";
pub const AI_EVENTS_AFTER: &str = "ai.events_after";
pub const AI_PROFILES: &str = "ai.profiles";
pub const DEFAULT_PAGE: u32 = 100;
pub const MAX_PAGE: u32 = 500;

pub trait AiHost: Send + Sync {
    fn now_ms(&self) -> i64;
    /// Supply a fresh unguessable token in production.
    fn new_token(&self) -> DecisionToken;
}
#[derive(Clone, Default)]
pub struct AdapterRegistry(HashMap<BackendName, Arc<dyn AiAdapter>>);
impl AdapterRegistry {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with(mut self, name: BackendName, adapter: Arc<dyn AiAdapter>) -> Self {
        self.0.insert(name, adapter);
        self
    }
    pub fn get(&self, name: &BackendName) -> Option<&Arc<dyn AiAdapter>> {
        self.0.get(name)
    }
}
#[derive(Default)]
struct Live {
    handle: Option<Box<dyn AiSessionHandle>>,
    run: Option<RunId>,
    stopping: bool,
    changed: Arc<Notify>,
}

pub struct Ai<S> {
    store: Arc<S>,
    pub(crate) events: broadcast::Sender<SessionId>,
    profiles: Arc<BTreeMap<String, Profile>>,
    adapters: AdapterRegistry,
    sources: sc_invoke::EnvSources,
    host: Arc<dyn AiHost>,
    live: Arc<Mutex<HashMap<SessionId, Arc<AsyncMutex<Live>>>>>,
}
impl<S> Clone for Ai<S> {
    fn clone(&self) -> Self {
        Self {
            store: Arc::clone(&self.store),
            events: self.events.clone(),
            profiles: Arc::clone(&self.profiles),
            adapters: self.adapters.clone(),
            sources: self.sources.clone(),
            host: Arc::clone(&self.host),
            live: Arc::clone(&self.live),
        }
    }
}
/// Accepted mutations finish even when the transport drops its reply future.
async fn command<R: Send + 'static>(
    run: impl Future<Output = Result<R, Error>> + Send + 'static,
) -> Result<R, Error> {
    let (reply, received) = oneshot::channel();
    tokio::spawn(async move {
        let _ = reply.send(run.await);
    });
    received.await.map_err(|_| outcome_unknown())?
}
type TxResult<'a, R> = Pin<Box<dyn Future<Output = Result<R, Error>> + Send + 'a>>;
impl<S: AiStore> Ai<S> {
    async fn tx<D: Clone + Send + 'static, R: Send>(
        &self,
        session: Option<SessionId>,
        data: D,
        mut produce: impl for<'t> FnMut(&'t mut S::Tx, D) -> TxResult<'t, R> + Send,
    ) -> Result<R, Error> {
        let result = self
            .store
            .transaction(move |tx| produce(tx, data.clone()))
            .await?;
        if let Some(session) = session {
            let _ = self.events.send(session);
        }
        Ok(result)
    }
    /// Validate profiles and recover unfinished work without redispatching it.
    pub async fn new(
        store: S,
        profiles: BTreeMap<String, Profile>,
        adapters: AdapterRegistry,
        sources: sc_invoke::EnvSources,
        host: Arc<dyn AiHost>,
    ) -> Result<Self, Error> {
        for profile in profiles.values() {
            if let Some(name) = profile.launch.env_source.as_ref()
                && name.as_str() != "map"
                && sources.get(name).is_none()
            {
                return Err(sc_invoke::codes::unknown_env_source(name.as_str()));
            }
        }
        let ai = Self {
            store: Arc::new(store),
            events: broadcast::channel(256).0,
            profiles: Arc::new(profiles),
            adapters,
            sources,
            host,
            live: Default::default(),
        };
        ai.recover().await?;
        Ok(ai)
    }
    fn slot(&self, id: SessionId) -> Arc<AsyncMutex<Live>> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(id)
            .or_default()
            .clone()
    }
    pub async fn profiles(&self, (): ()) -> Result<Vec<ProfileView>, Error> {
        Ok(self
            .profiles
            .iter()
            .map(|(id, profile)| ProfileView {
                id: id.clone(),
                backend: profile.backend.clone(),
                capabilities: self
                    .adapters
                    .get(&profile.backend)
                    .map_or_else(Capabilities::default, |adapter| adapter.capabilities()),
            })
            .collect())
    }
    pub async fn create(&self, request: CreateRequest) -> Result<SessionSnapshot, Error> {
        if let Some(existing) = self.find_create(&request).await? {
            return self.snapshot(existing).await;
        }
        let profile = self
            .profiles
            .get(&request.profile)
            .ok_or_else(|| profile_not_found(&request.profile))?;
        self.check_profile(profile).await?;
        let template = Session {
            id: SessionId(0),
            request_id: request.request_id.clone(),
            profile: request.profile.clone(),
            backend: profile.backend.clone(),
            workspace: profile.workspace.clone(),
            title: request.title.clone(),
            native_ref: None,
            decision_token: self.host.new_token(),
            last_seq: 0,
            created_ms: self.host.now_ms(),
        };
        let result = self
            .tx(None, template, |tx, template| {
                Box::pin(async move {
                    let filter =
                        Filter::all().eq("request_id", V::Text(template.request_id.0.clone()));
                    if let Some(existing) = tx
                        .select::<Session>(&Query::new(filter))
                        .await?
                        .into_iter()
                        .next()
                    {
                        if existing.profile != template.profile || existing.title != template.title
                        {
                            return Err(conflict());
                        }
                        return Ok(existing.id);
                    }
                    Ok(SessionId(generated(&tx.insert(&template).await?)?))
                })
            })
            .await;
        let id = match result {
            Ok(id) => id,
            Err(error) if error.is(sc_storage::codes::CONSTRAINT) => {
                self.find_create(&request).await?.ok_or(error)?
            }
            Err(error) => return Err(error),
        };
        self.snapshot(id).await
    }
    async fn find_create(&self, request: &CreateRequest) -> Result<Option<SessionId>, Error> {
        let filter = Filter::all().eq("request_id", V::Text(request.request_id.0.clone()));
        match Reader::<Session>::select(&*self.store, &Query::new(filter))
            .await?
            .into_iter()
            .next()
        {
            Some(row) if row.profile != request.profile || row.title != request.title => {
                Err(conflict())
            }
            row => Ok(row.map(|row| row.id)),
        }
    }
    pub async fn snapshot(&self, id: SessionId) -> Result<SessionSnapshot, Error> {
        let session = Reader::<Session>::get(&*self.store, &key(id.0))
            .await?
            .ok_or_else(|| session_not_found(id.0))?;
        let runs = Reader::<Run>::select(
            &*self.store,
            &Query::new(by_session(id)).order("id", Dir::Asc),
        )
        .await?;
        let pending = by_session(id).eq("state", crate::store::text(&ApprovalState::Pending)?);
        let approvals =
            Reader::<Approval>::select(&*self.store, &Query::new(pending).order("id", Dir::Asc))
                .await?;
        Ok(SessionSnapshot {
            session_id: id,
            profile: session.profile,
            backend: session.backend,
            workspace: session.workspace,
            title: session.title,
            runs: runs
                .into_iter()
                .map(|run| RunView {
                    id: run.id,
                    state: run.state,
                })
                .collect(),
            pending_approvals: approvals
                .into_iter()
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
    /// Accepted work is detached from the requesting client's future.
    pub async fn send(&self, request: SendRequest) -> Result<SendResponse, Error> {
        if request.text.len() > MAX_TEXT_BYTES {
            return Err(text_too_long());
        }
        let ai = self.clone();
        command(async move { ai.send_owned(request).await }).await
    }
    async fn accept(&self, request: SendRequest) -> Result<(SendResponse, Session), Error> {
        let now = self.host.now_ms();
        self.tx(Some(request.session_id), request, |tx, request| {
            Box::pin(async move {
                let session = session_in(tx, request.session_id).await?;
                let repeated =
                    by_session(session.id).eq("request_id", V::Text(request.request_id.0.clone()));
                if let Some(run) = tx
                    .select::<Run>(&Query::new(repeated))
                    .await?
                    .into_iter()
                    .next()
                {
                    if run.input != request.text {
                        return Err(conflict());
                    }
                    return Ok((
                        SendResponse {
                            run_id: run.id,
                            accepted_seq: run.accepted_seq,
                            replayed: true,
                        },
                        session,
                    ));
                }
                let unknown =
                    by_session(session.id).eq("state", crate::store::text(&RunState::Unknown)?);
                if tx.count::<Run>(&unknown).await? > 0 {
                    return Err(outcome_unknown());
                }
                let active = by_session(session.id).r#in(
                    "state",
                    vec![
                        crate::store::text(&RunState::Accepted)?,
                        crate::store::text(&RunState::Running)?,
                    ],
                );
                if tx.count::<Run>(&active).await? > 0 {
                    return Err(conflict());
                }
                let accepted_seq = session
                    .last_seq
                    .checked_add(1)
                    .ok_or_else(|| sc_storage::codes::schema_mismatch("AI sequence exhausted"))?;
                let mut run = Run {
                    id: RunId(0),
                    session_id: session.id,
                    request_id: request.request_id,
                    input: request.text.clone(),
                    accepted_seq,
                    state: RunState::Accepted,
                    started_ms: now,
                    ended_ms: None,
                };
                run.id = RunId(generated(&tx.insert(&run).await?)?);
                append_in(
                    tx,
                    session.id,
                    Some(run.id),
                    EventPayload::UserMessage { text: request.text },
                    now,
                )
                .await?;
                Ok((
                    SendResponse {
                        run_id: run.id,
                        accepted_seq,
                        replayed: false,
                    },
                    session,
                ))
            })
        })
        .await
    }
    async fn send_owned(&self, request: SendRequest) -> Result<SendResponse, Error> {
        let slot = self.slot(request.session_id);
        let mut live = slot.lock().await;
        let (response, session) = self.accept(request.clone()).await?;
        if response.replayed {
            return Ok(response);
        }
        let dispatched = self
            .dispatch(&mut live, &session, response.run_id, request.text)
            .await;
        match dispatched {
            Ok(stream) => {
                let ai = self.clone();
                let id = session.id;
                let run = response.run_id;
                tokio::spawn(async move {
                    ai.drive(id, run, stream).await;
                });
            }
            Err(error) => {
                let code = if AiError::of(&error).is_some() {
                    error.code()
                } else {
                    crate::error::BACKEND_UNAVAILABLE
                };
                let (state, code) = RunOutcome::Failed { code }.terminal();
                if let Some(handle) = live.handle.as_mut() {
                    let _ = handle.close().await;
                }
                live.handle = None;
                self.finish(session.id, response.run_id, state, code)
                    .await?;
                live.run = None;
            }
        }
        Ok(response)
    }
    async fn profile_env(&self, profile: &Profile) -> Result<sc_invoke::Env, Error> {
        let kind = sc_invoke::JobKind::new("process")?;
        let caller = sc_invoke::Env::new();
        let launch = &profile.launch;
        Ok(self
            .sources
            .resolve(
                &kind,
                profile.effective_cwd(),
                launch.env_source.as_ref(),
                &launch.env_passthrough,
                &launch.env,
                &caller,
            )
            .await?
            .into_owned())
    }
    async fn check_profile(&self, profile: &Profile) -> Result<(), Error> {
        let adapter = self
            .adapters
            .get(&profile.backend)
            .ok_or_else(|| backend_unavailable(profile.backend.as_str()))?;
        adapter.validate_profile(profile)?;
        let env = self.profile_env(profile).await?;
        adapter.check(profile, &env).await
    }
    async fn open_handle(&self, session: &Session) -> Result<Box<dyn AiSessionHandle>, Error> {
        let mut profile = self
            .profiles
            .get(&session.profile)
            .ok_or_else(|| profile_not_found(&session.profile))?
            .clone();
        profile.backend = session.backend.clone();
        profile.workspace = session.workspace.clone();
        let env = self.profile_env(&profile).await?;
        let adapter = self
            .adapters
            .get(&session.backend)
            .ok_or_else(|| backend_unavailable(session.backend.as_str()))?;
        let opened = adapter
            .open(SessionBinding {
                session_id: session.id,
                profile,
                native_ref: session.native_ref.clone(),
                env: sc_invoke::JobEnv::new(env),
            })
            .await?;
        let native_ref = opened.native_ref.clone();
        let id = session.id;
        self.tx(Some(id), native_ref, |tx, native_ref| {
            Box::pin(async move {
                let mut session = session_in(tx, id).await?;
                session.native_ref = native_ref;
                tx.upsert(&session).await
            })
        })
        .await?;
        Ok(opened.handle)
    }
    async fn dispatch(
        &self,
        live: &mut Live,
        session: &Session,
        run_id: RunId,
        input: String,
    ) -> Result<EventStream, Error> {
        if live.handle.is_none() {
            live.handle = Some(self.open_handle(session).await?);
        }
        let now = self.host.now_ms();
        let id = session.id;
        self.tx(Some(id), (), |tx, ()| {
            Box::pin(async move {
                let mut run = get_or(tx.get::<Run>(&key(run_id.0)), || {
                    sc_storage::codes::schema_mismatch("AI run is missing")
                })
                .await?;
                if !run.state.is_active() {
                    return Err(conflict());
                }
                run.state = RunState::Running;
                tx.upsert(&run).await?;
                append_in(tx, id, Some(run_id), EventPayload::RunStarted, now)
                    .await
                    .map(|_| ())
            })
        })
        .await?;
        let history = self.history(session.id).await?;
        let (sink, stream) = event_channel();
        live.run = Some(run_id);
        live.stopping = false;
        let handle = live
            .handle
            .as_mut()
            .ok_or_else(|| backend_unavailable(session.backend.as_str()))?;
        handle
            .start_run(
                RunStart {
                    run_id,
                    history,
                    input,
                },
                sink,
            )
            .await?;
        Ok(stream)
    }
    pub async fn events_after(&self, request: EventsAfterRequest) -> Result<EventsPage, Error> {
        let cursor = i64::try_from(request.cursor)
            .map_err(|_| invalid_cursor(request.cursor.to_string()))?;
        if Reader::<Session>::get(&*self.store, &key(request.session_id.0))
            .await?
            .is_none()
        {
            return Err(session_not_found(request.session_id.0));
        }
        let limit = u64::from(request.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE));
        let filter = by_session(request.session_id).gt("seq", V::Integer(cursor));
        let mut events = Reader::<Event>::select(
            &*self.store,
            &Query::new(filter).order("seq", Dir::Asc).limit(limit + 1),
        )
        .await?;
        let has_more = events.len() as u64 > limit;
        events.truncate(limit as usize);
        let next_cursor = events.last().map_or(request.cursor, |event| event.seq);
        Ok(EventsPage {
            events,
            version: EVENT_VERSION,
            next_cursor,
            has_more,
        })
    }
}

impl<S: AiStore> Ai<S> {
    async fn append(&self, id: SessionId, run: RunId, payload: EventPayload) -> Result<(), Error> {
        let now = self.host.now_ms();
        self.tx(Some(id), payload, |tx, payload| {
            Box::pin(async move {
                let current = get_or(tx.get::<Run>(&key(run.0)), outcome_unknown).await?;
                if !current.state.is_active() {
                    return Ok(());
                }
                append_in(tx, id, Some(run), payload, now).await.map(|_| ())
            })
        })
        .await
    }
    async fn history(&self, id: SessionId) -> Result<Vec<Message>, Error> {
        let completed = by_session(id).eq("state", crate::store::text(&RunState::Completed)?);
        let runs =
            Reader::<Run>::select(&*self.store, &Query::new(completed).order("id", Dir::Asc))
                .await?;
        let events = Reader::<Event>::select(
            &*self.store,
            &Query::new(by_session(id)).order("seq", Dir::Asc),
        )
        .await?;
        let mut history = Vec::new();
        for run in runs {
            history.push(Message {
                role: Role::User,
                text: run.input,
            });
            let mut text = String::new();
            for event in events.iter().filter(|event| event.run_id == Some(run.id)) {
                if let EventPayload::TextDelta { text: delta } = &event.payload {
                    text.push_str(delta);
                }
            }
            history.push(Message {
                role: Role::Assistant,
                text,
            });
        }
        Ok(history)
    }
    async fn finish(
        &self,
        id: SessionId,
        run_id: RunId,
        state: RunState,
        code: Option<String>,
    ) -> Result<(), Error> {
        let now = self.host.now_ms();
        self.tx(Some(id), code, |tx, code| {
            Box::pin(async move {
                let mut run = get_or(tx.get::<Run>(&key(run_id.0)), || {
                    sc_storage::codes::schema_mismatch("AI run is missing")
                })
                .await?;
                if !run.state.is_active() {
                    return Ok(());
                }
                run.state = state;
                run.ended_ms = Some(now);
                tx.upsert(&run).await?;
                let filter = by_session(id)
                    .eq("run_id", V::Integer(run_id.0))
                    .eq("state", crate::store::text(&ApprovalState::Pending)?);
                for mut approval in tx.select::<Approval>(&Query::new(filter)).await? {
                    approval.state = if state == RunState::Unknown {
                        ApprovalState::Unknown
                    } else {
                        ApprovalState::Expired
                    };
                    approval.resolved_ms = Some(now);
                    tx.upsert(&approval).await?;
                }
                let payload = if state == RunState::Unknown {
                    EventPayload::OutcomeUnknown
                } else {
                    EventPayload::RunFinished { state, code }
                };
                append_in(tx, id, Some(run_id), payload, now)
                    .await
                    .map(|_| ())
            })
        })
        .await
    }
    async fn recover(&self) -> Result<(), Error> {
        let now = self.host.now_ms();
        self.tx(None, (), |tx, ()| {
            Box::pin(async move {
                let active = Filter::all().r#in(
                    "state",
                    vec![
                        crate::store::text(&RunState::Accepted)?,
                        crate::store::text(&RunState::Running)?,
                    ],
                );
                for mut run in tx.select::<Run>(&Query::new(active)).await? {
                    run.state = RunState::Unknown;
                    run.ended_ms = Some(now);
                    tx.upsert(&run).await?;
                    append_in(
                        tx,
                        run.session_id,
                        Some(run.id),
                        EventPayload::OutcomeUnknown,
                        now,
                    )
                    .await?;
                }
                let pending =
                    Filter::all().eq("state", crate::store::text(&ApprovalState::Pending)?);
                for mut approval in tx.select::<Approval>(&Query::new(pending)).await? {
                    approval.state = ApprovalState::Unknown;
                    approval.resolved_ms = Some(now);
                    tx.upsert(&approval).await?;
                }
                Ok(())
            })
        })
        .await
    }
    async fn approval(
        &self,
        id: SessionId,
        run: RunId,
        native_request: String,
        kind: ApprovalKind,
        summary: String,
    ) -> Result<(), Error> {
        let now = self.host.now_ms();
        self.tx(
            Some(id),
            (native_request, summary),
            |tx, (native_request, summary)| {
                Box::pin(async move {
                    let current = get_or(tx.get::<Run>(&key(run.0)), outcome_unknown).await?;
                    if !current.state.is_active() {
                        return Ok(());
                    }
                    let mut approval = Approval {
                        id: ApprovalId(0),
                        session_id: id,
                        run_id: run,
                        native_request,
                        kind,
                        summary: summary.clone(),
                        state: ApprovalState::Pending,
                        requested_ms: now,
                        resolved_ms: None,
                    };
                    approval.id = ApprovalId(generated(&tx.insert(&approval).await?)?);
                    append_in(
                        tx,
                        id,
                        Some(run),
                        EventPayload::ApprovalRequested {
                            approval_id: approval.id,
                            kind,
                            summary,
                        },
                        now,
                    )
                    .await
                    .map(|_| ())
                })
            },
        )
        .await
    }
    async fn record_backend(
        &self,
        id: SessionId,
        run: RunId,
        event: BackendEvent,
        tools: &mut HashMap<String, u64>,
    ) -> Result<bool, Error> {
        let payload = match event {
            BackendEvent::TextDelta { text } => EventPayload::TextDelta { text },
            BackendEvent::ToolStarted {
                tool_id,
                name,
                input,
            } => {
                let next = tools.len() as u64 + 1;
                EventPayload::ToolStarted {
                    tool_id: *tools.entry(tool_id).or_insert(next),
                    name,
                    input,
                }
            }
            BackendEvent::ToolFinished {
                tool_id,
                ok,
                output,
            } => {
                let next = tools.len() as u64 + 1;
                EventPayload::ToolFinished {
                    tool_id: *tools.entry(tool_id).or_insert(next),
                    ok,
                    output,
                }
            }
            BackendEvent::ApprovalRequested {
                native_request,
                kind,
                summary,
            } => {
                self.approval(id, run, native_request, kind, summary)
                    .await?;
                return Ok(false);
            }
            BackendEvent::Finished(outcome) => {
                let (state, code) = outcome.terminal();
                let slot = self.slot(id);
                let _live = slot.lock().await;
                self.finish(id, run, state, code).await?;
                return Ok(true);
            }
        };
        self.append(id, run, payload).await?;
        Ok(false)
    }
    async fn drive(&self, id: SessionId, run: RunId, mut stream: EventStream) {
        let mut tools = HashMap::new();
        let mut terminal = false;
        while let Some(event) = stream.recv().await {
            match self.record_backend(id, run, event, &mut tools).await {
                Ok(finished) => {
                    self.slot(id).lock().await.changed.notify_one();
                    if finished {
                        terminal = true;
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let slot = self.slot(id);
        let mut live = slot.lock().await;
        if !terminal {
            let _ = self.finish(id, run, RunState::Unknown, None).await;
        }
        if live.run == Some(run) {
            live.run = None;
            live.stopping = false;
        }
        live.changed.notify_one();
    }
    pub async fn stop(&self, request: StopRequest) -> Result<StopResponse, Error> {
        let ai = self.clone();
        command(async move { ai.stop_owned(request).await }).await
    }
    async fn stop_owned(&self, request: StopRequest) -> Result<StopResponse, Error> {
        if let Some(run_id) = self.cancel_accepted(request.session_id).await? {
            return Ok(StopResponse {
                run_id: Some(run_id),
                state: Some(RunState::Interrupted),
            });
        }
        let slot = self.slot(request.session_id);
        let mut live = slot.lock().await;
        let Some(run_id) = live.run else {
            return Ok(StopResponse {
                run_id: None,
                state: None,
            });
        };
        let current = get_or(
            Reader::<Run>::get(&*self.store, &key(run_id.0)),
            outcome_unknown,
        )
        .await?;
        if !current.state.is_active() {
            live.run = None;
            return Ok(StopResponse {
                run_id: Some(run_id),
                state: Some(current.state),
            });
        }
        if !live.stopping {
            live.stopping = true;
            if let Some(handle) = live.handle.as_mut()
                && handle.interrupt(run_id).await.is_err()
            {
                self.finish(request.session_id, run_id, RunState::Unknown, None)
                    .await?;
                live.run = None;
            }
        }
        let run = Reader::<Run>::get(&*self.store, &key(run_id.0))
            .await?
            .ok_or_else(|| sc_storage::codes::schema_mismatch("AI run is missing"))?;
        Ok(StopResponse {
            run_id: Some(run_id),
            state: Some(run.state),
        })
    }
    async fn cancel_accepted(&self, id: SessionId) -> Result<Option<RunId>, Error> {
        let now = self.host.now_ms();
        self.tx(Some(id), (), |tx, ()| {
            Box::pin(async move {
                session_in(tx, id).await?;
                let accepted = by_session(id).eq("state", crate::store::text(&RunState::Accepted)?);
                let Some(mut run) = tx
                    .select::<Run>(&Query::new(accepted).limit(1))
                    .await?
                    .into_iter()
                    .next()
                else {
                    return Ok(None);
                };
                run.state = RunState::Interrupted;
                run.ended_ms = Some(now);
                tx.upsert(&run).await?;
                append_in(
                    tx,
                    id,
                    Some(run.id),
                    EventPayload::RunFinished {
                        state: RunState::Interrupted,
                        code: None,
                    },
                    now,
                )
                .await?;
                Ok(Some(run.id))
            })
        })
        .await
    }
    async fn reserve_decision(&self, request: DecideRequest) -> Result<Approval, Error> {
        self.tx(Some(request.session_id), request, |tx, request| {
            Box::pin(async move {
                let session = session_in(tx, request.session_id).await?;
                if session.decision_token != request.decision_token {
                    return Err(decision_token_invalid());
                }
                let mut approval = get_or(tx.get::<Approval>(&key(request.approval_id.0)), || {
                    approval_not_found(request.approval_id.0)
                })
                .await?;
                if approval.session_id != session.id || approval.state != ApprovalState::Pending {
                    return Err(approval_stale(approval.id.0));
                }
                // Persist uncertainty before forwarding: a crash must never resend a decision.
                approval.state = ApprovalState::Unknown;
                tx.upsert(&approval).await?;
                Ok(approval)
            })
        })
        .await
    }
    pub async fn decide(&self, request: DecideRequest) -> Result<DecideResponse, Error> {
        let ai = self.clone();
        command(async move { ai.decide_owned(request).await }).await
    }
    async fn decide_owned(&self, request: DecideRequest) -> Result<DecideResponse, Error> {
        let slot = self.slot(request.session_id);
        let mut live = slot.lock().await;
        let mut approval = self.reserve_decision(request.clone()).await?;
        let handle = live.handle.as_mut().ok_or_else(outcome_unknown)?;
        let resolution = ApprovalResolution {
            native_request: approval.native_request.clone(),
            decision: request.decision,
        };
        if handle.decide(resolution).await.is_err() {
            let _ = handle.close().await;
            live.handle = None;
            live.run = None;
            self.finish(request.session_id, approval.run_id, RunState::Unknown, None)
                .await?;
            return Err(outcome_unknown());
        }
        approval.state = match request.decision {
            Decision::Approve => ApprovalState::Approved,
            Decision::Decline => ApprovalState::Declined,
        };
        approval.resolved_ms = Some(self.host.now_ms());
        self.tx(
            Some(approval.session_id),
            approval.clone(),
            |tx, approval| {
                Box::pin(async move {
                    tx.upsert(&approval).await?;
                    append_in(
                        tx,
                        approval.session_id,
                        Some(approval.run_id),
                        EventPayload::ApprovalResolved {
                            approval_id: approval.id,
                            decision: request.decision,
                        },
                        approval.resolved_ms.unwrap_or(approval.requested_ms),
                    )
                    .await
                    .map(|_| ())
                })
            },
        )
        .await?;
        Ok(DecideResponse {
            approval_id: approval.id,
            state: approval.state,
        })
    }
}

impl<S: AiStore> Doctor for Ai<S> {
    fn name(&self) -> &str {
        "ai"
    }
    fn check(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<Finding>> + Send + '_>> {
        Box::pin(async move {
            let mut findings = Vec::new();
            for (id, profile) in self.profiles.iter() {
                let result = self.check_profile(profile).await;
                findings.push(match result {
                    Ok(()) => Finding {
                        level: DoctorLevel::Ok,
                        message: format!(
                            "Profile {id}: backend {} reachable",
                            profile.backend.as_str()
                        ),
                        hint: String::new(),
                    },
                    Err(error) => {
                        let fields = error.fields();
                        Finding {
                            level: DoctorLevel::Error,
                            message: if error.code() == crate::error::BACKEND_UNAVAILABLE {
                                format!(
                                    "Profile {id}: backend {} not reachable",
                                    profile.backend.as_str()
                                )
                            } else {
                                format!("Profile {id}: {}", fields.message)
                            },
                            hint: fields.hints.join("\n"),
                        }
                    }
                });
            }
            findings
        })
    }
}

macro_rules! ai_operations {
    ($bind:ident) => {
        $bind!(AI_CREATE, ReadWrite, CreateRequest, SessionSnapshot, create);
        $bind!(AI_SEND, ReadWrite, SendRequest, SendResponse, send);
        $bind!(AI_STOP, ReadWrite, StopRequest, StopResponse, stop);
        $bind!(AI_DECIDE, ReadWrite, DecideRequest, DecideResponse, decide);
        $bind!(
            AI_EVENTS_AFTER,
            ReadOnly,
            EventsAfterRequest,
            EventsPage,
            events_after
        );
        $bind!(AI_PROFILES, ReadOnly, (), Vec<ProfileView>, profiles);
    };
}

pub fn register<X: Send + Sync + 'static, S: AiStore>(
    ops: &mut sc_command::Ops<X>,
    surfaces: sc_command::Surfaces,
    ai: Ai<S>,
) -> Result<(), Error> {
    use sc_command::AccessMode::{ReadOnly, ReadWrite};
    macro_rules! bind {
        ($name:expr, $mode:expr, $req:ty, $response:ty, $method:ident) => {{
            let ai = ai.clone();
            let name = sc_command::OpName::new($name)
                .ok_or_else(|| sc_command::codes::input_invalid("invalid AI operation name"))?;
            ops.add_with_access(name, surfaces, $mode, move |request: $req| {
                let ai = ai.clone();
                async move { ai.$method(request).await }
            });
        }};
    }
    ai_operations!(bind);
    Ok(())
}

/// Registers the AI operation schemas without opening a store or backend.
///
/// # Errors
/// Returns an input error if an operation name is invalid. Registered handlers
/// return a typed unavailable error if invoked.
pub fn describe<X: Send + Sync + 'static>(
    ops: &mut sc_command::Ops<X>,
    surfaces: sc_command::Surfaces,
) -> Result<(), Error> {
    use sc_command::AccessMode::{ReadOnly, ReadWrite};
    macro_rules! bind {
        ($name:expr, $mode:expr, $req:ty, $response:ty, $method:ident) => {{
            let name = sc_command::OpName::new($name)
                .ok_or_else(|| sc_command::codes::input_invalid("invalid AI operation name"))?;
            ops.add_with_access(name, surfaces, $mode, |_: $req| async {
                Err::<$response, Error>(crate::error::backend_unavailable("describe-only"))
            });
        }};
    }
    ai_operations!(bind);
    Ok(())
}

#[cfg(test)]
#[path = "../tests/core/mod.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/live_sql/mod.rs"]
mod live_sql;
