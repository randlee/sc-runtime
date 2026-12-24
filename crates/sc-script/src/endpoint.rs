//! Endpoint descriptors, registration and the runtime that runs script calls.
//!
//! A [`ScriptEndpoint`] is plain data (name, script, access mode, timeout,
//! surfaces). The daemon reads it when it calls `Ops::add`; the handler of that
//! op calls a service function, which calls [`ScriptHandle::call`] (R21).
//!
//! [`ScriptRuntime`] owns what is shared between calls: the consumer's
//! [`ScriptHost`], the engines per script kind, the shutdown state and the
//! content-hash hot reload switch. Each call gets a concurrency permit, a
//! deadline, a cancellation token that fires when the caller's future is
//! dropped, and a [`Timing`] record.

use crate::error::ScriptError;
use crate::host::{CallContext, CallInfo, ConfigAccess, GuardedHost, ScriptHost};
use crate::monty::MontyEngine;
use sc_command::{AccessMode, OpName, Surfaces};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::marker::PhantomData;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

/// The timeout of an endpoint that does not set one.
///
/// Well below the daemon's handler timeout so the default always registers;
/// a script that needs longer says so explicitly.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// The concurrent-call cap of an endpoint that does not set one.
///
/// Four keeps a slow script from starving the host's store pool while still
/// serving parallel requests; raise it per endpoint with
/// [`ScriptEndpoint::concurrency`].
pub const DEFAULT_CONCURRENCY: NonZeroUsize = NonZeroUsize::new(4).unwrap();

/// Which engine runs a script.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScriptKind {
    /// An embedded Monty script.
    Monty,
    /// A Python script in a separate worker process (wave 3).
    Python,
}

impl ScriptKind {
    /// `monty` or `python`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Monty => "monty",
            Self::Python => "python",
        }
    }
}

/// A script file and the engine kind that runs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    kind: ScriptKind,
    path: PathBuf,
}

impl Script {
    /// A Monty script at `path`.
    pub fn monty(path: impl Into<PathBuf>) -> Self {
        Self {
            kind: ScriptKind::Monty,
            path: path.into(),
        }
    }

    /// A Python script at `path`.
    pub fn python(path: impl Into<PathBuf>) -> Self {
        Self {
            kind: ScriptKind::Python,
            path: path.into(),
        }
    }

    /// The script kind.
    pub fn kind(&self) -> ScriptKind {
        self.kind
    }

    /// The script file.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// The text of a script file and its content hash.
#[derive(Clone, Debug)]
pub struct ScriptSource {
    /// The file the text was read from.
    pub path: PathBuf,
    /// The file content.
    pub text: String,
    /// SHA-256 of the content; a changed hash means the script was edited.
    pub hash: [u8; 32],
}

impl ScriptSource {
    fn from_text(path: PathBuf, text: String) -> Self {
        let hash = Sha256::digest(text.as_bytes()).into();
        Self { path, text, hash }
    }

    fn error(path: &Path, error: &std::io::Error) -> ScriptError {
        ScriptError::Source {
            path: path.display().to_string(),
            message: error.to_string(),
        }
    }

    async fn read(path: &Path) -> Result<Self, ScriptError> {
        let text = tokio::fs::read_to_string(path)
            .await
            .map_err(|error| Self::error(path, &error))?;
        Ok(Self::from_text(path.to_owned(), text))
    }
}

/// Describes one script endpoint; registration and the daemon read it.
///
/// `Req` and `Resp` are the request and response types of the op; the
/// descriptor holds no value of either.
///
/// # Examples
/// ```
/// use sc_command::{AccessMode, OpName};
/// use sc_script::{Script, ScriptEndpoint};
/// use std::time::Duration;
///
/// const NAME: OpName = match OpName::new("widget.count") {
///     Some(name) => name,
///     None => panic!("invalid op name"),
/// };
/// let endpoint: ScriptEndpoint<(), ()> = ScriptEndpoint::new(NAME, Script::monty("count.py"))
///     .access(AccessMode::ReadWrite)
///     .timeout(Duration::from_secs(5));
/// assert_eq!(endpoint.access_mode(), AccessMode::ReadWrite);
/// ```
pub struct ScriptEndpoint<Req, Resp> {
    name: OpName,
    script: Script,
    access: AccessMode,
    timeout: Duration,
    surfaces: Surfaces,
    config: ConfigAccess,
    secrets: bool,
    concurrency: NonZeroUsize,
    types: PhantomData<fn(Req) -> Resp>,
}

impl<Req, Resp> Clone for ScriptEndpoint<Req, Resp> {
    fn clone(&self) -> Self {
        Self {
            name: self.name,
            script: self.script.clone(),
            access: self.access,
            timeout: self.timeout,
            surfaces: self.surfaces,
            config: self.config,
            secrets: self.secrets,
            concurrency: self.concurrency,
            types: PhantomData,
        }
    }
}

impl<Req, Resp> std::fmt::Debug for ScriptEndpoint<Req, Resp> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptEndpoint")
            .field("name", &self.name)
            .field("script", &self.script)
            .field("access", &self.access)
            .field("timeout", &self.timeout)
            .field("surfaces", &self.surfaces)
            .field("config", &self.config)
            .field("secrets", &self.secrets)
            .field("concurrency", &self.concurrency)
            .finish()
    }
}

impl<Req, Resp> ScriptEndpoint<Req, Resp> {
    /// A `read-only` endpoint on all surfaces with the default timeout and
    /// concurrency cap, config access `none` and no secrets (REQ-SCR-0011).
    pub fn new(name: OpName, script: Script) -> Self {
        Self {
            name,
            script,
            access: AccessMode::ReadOnly,
            timeout: DEFAULT_TIMEOUT,
            surfaces: Surfaces::ALL,
            config: ConfigAccess::None,
            secrets: false,
            concurrency: DEFAULT_CONCURRENCY,
            types: PhantomData,
        }
    }

    /// Sets the access mode.
    #[must_use]
    pub fn access(mut self, access: AccessMode) -> Self {
        self.access = access;
        self
    }

    /// Sets the call timeout.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Sets the surfaces the daemon registers the op on.
    #[must_use]
    pub fn surfaces(mut self, surfaces: Surfaces) -> Self {
        self.surfaces = surfaces;
        self
    }

    /// Sets the config access level.
    #[must_use]
    pub fn config_access(mut self, config: ConfigAccess) -> Self {
        self.config = config;
        self
    }

    /// Opts in to secret config values.
    #[must_use]
    pub fn secrets(mut self, allowed: bool) -> Self {
        self.secrets = allowed;
        self
    }

    /// Sets the cap on simultaneous calls of this endpoint.
    #[must_use]
    pub fn concurrency(mut self, cap: NonZeroUsize) -> Self {
        self.concurrency = cap;
        self
    }

    /// The op name.
    pub fn name(&self) -> OpName {
        self.name
    }

    /// The script.
    pub fn script(&self) -> &Script {
        &self.script
    }

    /// The access mode, for `Ops::add_with_access`.
    pub fn access_mode(&self) -> AccessMode {
        self.access
    }

    /// The call timeout.
    pub fn call_timeout(&self) -> Duration {
        self.timeout
    }

    /// The surfaces, for `Ops::add`.
    pub fn surfaces_value(&self) -> Surfaces {
        self.surfaces
    }
}

/// One finished call's elapsed time, labelled with its endpoint (REQ-SCR-0005).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timing {
    /// The endpoint name.
    pub endpoint: &'static str,
    /// Time from call start, including queueing for a concurrency permit.
    pub elapsed: Duration,
    /// Whether the call returned `Ok`.
    pub ok: bool,
}

/// Everything an engine needs to run one script call.
#[derive(Debug)]
pub struct EngineCall {
    /// Endpoint name.
    pub endpoint: &'static str,
    /// The script text as of the start of the call.
    pub source: Arc<ScriptSource>,
    /// The request as JSON, bound to `input` in the script.
    pub input: Value,
    /// The access-enforcing host; every host call must go through it.
    pub host: GuardedHost,
    /// Time left for the call; the runtime also enforces it.
    pub timeout: Duration,
    /// Fires when the caller cancels or drops the call, or on shutdown.
    pub cancel: CancellationToken,
}

/// The seam a script engine plugs into: Monty today, the Python bridge in wave 3.
///
/// The runtime owns timing, the concurrency cap, the timeout, cancellation and
/// hot reload detection; an engine only runs the script and stops promptly
/// when `cancel` fires.
#[async_trait::async_trait]
pub trait ScriptEngine: Send + Sync {
    /// Runs one call and returns the response object.
    async fn run(&self, call: EngineCall) -> Result<Value, ScriptError>;

    /// Stops and reaps everything the engine started (Python workers); called
    /// once every call has stopped. The default has nothing to stop.
    async fn shutdown(&self) {}
}

type TimingSink = Arc<dyn Fn(&Timing) + Send + Sync>;

/// Builds a [`ScriptRuntime`].
pub struct RuntimeBuilder {
    host: Arc<dyn ScriptHost>,
    reload: bool,
    python: Option<Arc<dyn ScriptEngine>>,
    timing: Option<TimingSink>,
}

impl std::fmt::Debug for RuntimeBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeBuilder")
            .field("reload", &self.reload)
            .field("python", &self.python.is_some())
            .finish_non_exhaustive()
    }
}

impl RuntimeBuilder {
    /// Starts a builder over the consumer's host.
    pub fn new(host: Arc<dyn ScriptHost>) -> Self {
        Self {
            host,
            reload: cfg!(debug_assertions),
            python: None,
            timing: None,
        }
    }

    /// Sets `scripts.reload`; defaults to on in debug builds, off in release
    /// builds (REQ-SCR-0006).
    #[must_use]
    pub fn reload(mut self, reload: bool) -> Self {
        self.reload = reload;
        self
    }

    /// Installs the engine that runs Python endpoints.
    #[must_use]
    pub fn python_engine(mut self, engine: Arc<dyn ScriptEngine>) -> Self {
        self.python = Some(engine);
        self
    }

    /// Receives one [`Timing`] per finished call.
    #[must_use]
    pub fn on_timing(mut self, sink: impl Fn(&Timing) + Send + Sync + 'static) -> Self {
        self.timing = Some(Arc::new(sink));
        self
    }

    /// Builds the runtime with the Monty engine.
    ///
    /// # Errors
    /// [`ScriptError::Host`] if the Monty engine cannot register its host
    /// functions.
    pub fn build(self) -> Result<ScriptRuntime, ScriptError> {
        Ok(ScriptRuntime {
            inner: Arc::new(Inner {
                host: self.host,
                reload: self.reload,
                monty: Arc::new(MontyEngine::new()?),
                python: self.python,
                timing: self.timing,
                registry: Mutex::new(Registry::default()),
                tracker: TaskTracker::new(),
                stop: CancellationToken::new(),
            }),
        })
    }
}

#[derive(Default)]
struct Registry {
    closed: bool,
    names: HashSet<&'static str>,
}

struct Inner {
    host: Arc<dyn ScriptHost>,
    reload: bool,
    monty: Arc<dyn ScriptEngine>,
    python: Option<Arc<dyn ScriptEngine>>,
    timing: Option<TimingSink>,
    registry: Mutex<Registry>,
    tracker: TaskTracker,
    stop: CancellationToken,
}

/// Runs script endpoints for one consumer host.
///
/// Cheap to clone; clones share all state.
#[derive(Clone)]
pub struct ScriptRuntime {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for ScriptRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptRuntime")
            .field("reload", &self.inner.reload)
            .finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // The guarded data stays consistent across a panic: every update is one assignment.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ScriptRuntime {
    /// Registers an endpoint and returns the handle that calls it.
    ///
    /// `max_timeout` is the largest call timeout the caller can honour; the
    /// daemon passes its handler timeout, so sc-script needs no transport
    /// dependency (R15). A rejected registration registers nothing. The script
    /// file is read here, so a missing file fails at startup.
    ///
    /// # Errors
    /// [`ScriptError::TimeoutExceedsMax`] if the endpoint's timeout is above
    /// `max_timeout`; [`ScriptError::InvalidArgument`] for a zero timeout;
    /// [`ScriptError::NoEngine`] for a Python endpoint without an engine;
    /// [`ScriptError::DuplicateEndpoint`]; [`ScriptError::Source`];
    /// [`ScriptError::ShutDown`].
    pub fn register<Req, Resp>(
        &self,
        endpoint: ScriptEndpoint<Req, Resp>,
        max_timeout: Duration,
    ) -> Result<ScriptHandle<Req, Resp>, ScriptError> {
        if endpoint.timeout > max_timeout {
            return Err(ScriptError::TimeoutExceedsMax {
                requested: endpoint.timeout,
                max: max_timeout,
            });
        }
        if endpoint.timeout.is_zero() {
            return Err(ScriptError::invalid("timeout must be above zero"));
        }
        let kind = endpoint.script.kind;
        self.inner.engine(kind)?;
        let path = endpoint.script.path;
        // Startup-only blocking read; calls re-read the file asynchronously.
        let text = std::fs::read_to_string(&path).map_err(|e| ScriptSource::error(&path, &e))?;
        let name = endpoint.name.as_str();
        {
            let mut registry = lock(&self.inner.registry);
            if registry.closed {
                return Err(ScriptError::ShutDown);
            }
            if !registry.names.insert(name) {
                return Err(ScriptError::DuplicateEndpoint {
                    name: name.to_owned(),
                });
            }
        }
        let state = EndpointState {
            name,
            kind,
            path: path.clone(),
            access: endpoint.access,
            config: endpoint.config,
            secrets: endpoint.secrets,
            timeout: endpoint.timeout,
            permits: Arc::new(Semaphore::new(endpoint.concurrency.get())),
            queued: AtomicUsize::new(0),
            source: Mutex::new(Arc::new(ScriptSource::from_text(path, text))),
        };
        Ok(ScriptHandle {
            runtime: self.inner.clone(),
            state: Arc::new(state),
            types: PhantomData,
        })
    }

    /// Stops every script call and returns once they have all stopped.
    ///
    /// New calls fail with [`ScriptError::ShutDown`] from the moment this is
    /// called; in-flight calls are cancelled and also end with `ShutDown`. The
    /// engines are then shut down (Python workers killed and reaped, wave 3).
    /// Safe to call more than once.
    pub async fn shutdown(&self) {
        lock(&self.inner.registry).closed = true;
        self.inner.stop.cancel();
        self.inner.tracker.close();
        self.inner.tracker.wait().await;
        self.inner.monty.shutdown().await;
        if let Some(python) = &self.inner.python {
            python.shutdown().await;
        }
    }
}

struct EndpointState {
    name: &'static str,
    kind: ScriptKind,
    path: PathBuf,
    access: AccessMode,
    config: ConfigAccess,
    secrets: bool,
    timeout: Duration,
    permits: Arc<Semaphore>,
    queued: AtomicUsize,
    source: Mutex<Arc<ScriptSource>>,
}

struct Queued<'a>(&'a AtomicUsize);
impl<'a> Queued<'a> {
    fn new(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(counter)
    }
}
impl Drop for Queued<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl EndpointState {
    /// The script as of now: re-read and compared by content hash when reload
    /// is on, else the text loaded at registration (REQ-SCR-0006).
    async fn current_source(&self, reload: bool) -> Result<Arc<ScriptSource>, ScriptError> {
        if reload {
            let fresh = ScriptSource::read(&self.path).await?;
            let mut loaded = lock(&self.source);
            if loaded.hash != fresh.hash {
                *loaded = Arc::new(fresh);
            }
            return Ok(loaded.clone());
        }
        Ok(lock(&self.source).clone())
    }

    async fn acquire(
        &self,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<OwnedSemaphorePermit, ScriptError> {
        let _queued = Queued::new(&self.queued);
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(ScriptError::Cancelled),
            permit = self.permits.clone().acquire_owned() => {
                permit.map_err(|_| ScriptError::ShutDown)
            }
            () = tokio::time::sleep_until(deadline) => Err(ScriptError::Timeout),
        }
    }
}

impl Inner {
    fn engine(&self, kind: ScriptKind) -> Result<&Arc<dyn ScriptEngine>, ScriptError> {
        match kind {
            ScriptKind::Monty => Ok(&self.monty),
            ScriptKind::Python => self.python.as_ref().ok_or(ScriptError::NoEngine {
                kind: kind.as_str(),
            }),
        }
    }

    async fn run(
        self: &Arc<Self>,
        endpoint: Arc<EndpointState>,
        input: Value,
        info: CallInfo,
    ) -> Result<Value, ScriptError> {
        let cancel = self.stop.child_token();
        // Dropping this future (caller cancel, handler timeout) cancels the call.
        let _cancel_on_drop = cancel.clone().drop_guard();
        let (reply, result) = oneshot::channel();
        {
            // Spawn while holding the lock so no call starts after shutdown closed it.
            let registry = lock(&self.registry);
            if registry.closed {
                return Err(ScriptError::ShutDown);
            }
            let inner = self.clone();
            self.tracker.spawn(async move {
                let outcome = inner.execute(&endpoint, input, info, cancel).await;
                // The receiver is gone when the caller dropped the call.
                reply.send(outcome).ok();
            });
        }
        result.await.map_err(|_| ScriptError::Host {
            message: "script call task ended without a result".to_owned(),
        })?
    }

    async fn execute(
        &self,
        endpoint: &EndpointState,
        input: Value,
        info: CallInfo,
        cancel: CancellationToken,
    ) -> Result<Value, ScriptError> {
        let started = Instant::now();
        let outcome = self
            .attempt(endpoint, input, info, &cancel, started + endpoint.timeout)
            .await;
        let outcome = match outcome {
            Err(ScriptError::Cancelled) if self.stop.is_cancelled() => Err(ScriptError::ShutDown),
            other => other,
        };
        if let Some(sink) = &self.timing {
            sink(&Timing {
                endpoint: endpoint.name,
                elapsed: started.elapsed(),
                ok: outcome.is_ok(),
            });
        }
        outcome
    }

    async fn attempt(
        &self,
        endpoint: &EndpointState,
        input: Value,
        info: CallInfo,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<Value, ScriptError> {
        let _permit = endpoint.acquire(cancel, deadline).await?;
        let source = endpoint.current_source(self.reload).await?;
        let engine = self.engine(endpoint.kind)?;
        let host = GuardedHost::new(
            self.host.clone(),
            CallContext {
                endpoint: endpoint.name,
                request_id: info.request_id,
                trace: info.trace,
                access: endpoint.access,
                config: endpoint.config,
                secrets: endpoint.secrets,
            },
        );
        let run = engine.run(EngineCall {
            endpoint: endpoint.name,
            source,
            input,
            host,
            timeout: deadline.saturating_duration_since(Instant::now()),
            cancel: cancel.clone(),
        });
        tokio::pin!(run);
        tokio::select! {
            biased;
            result = &mut run => result,
            () = tokio::time::sleep_until(deadline) => {
                // Cancel, then wait for the engine to stop so nothing outlives the call.
                cancel.cancel();
                drop(run.await);
                Err(ScriptError::Timeout)
            }
        }
    }
}

/// Calls a registered endpoint; cheap to clone.
pub struct ScriptHandle<Req, Resp> {
    runtime: Arc<Inner>,
    state: Arc<EndpointState>,
    types: PhantomData<fn(Req) -> Resp>,
}

impl<Req, Resp> Clone for ScriptHandle<Req, Resp> {
    fn clone(&self) -> Self {
        Self {
            runtime: self.runtime.clone(),
            state: self.state.clone(),
            types: PhantomData,
        }
    }
}

impl<Req, Resp> std::fmt::Debug for ScriptHandle<Req, Resp> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptHandle")
            .field("endpoint", &self.state.name)
            .finish_non_exhaustive()
    }
}

impl<Req: Serialize, Resp: DeserializeOwned> ScriptHandle<Req, Resp> {
    /// Runs the endpoint's script on `request`.
    ///
    /// The script sees the request as `input`, and returns a list holding one
    /// object, which decodes as `Resp`. Dropping the returned future cancels
    /// the call: the script stops at its next step or host call.
    ///
    /// # Errors
    /// Any [`ScriptError`]: typed access failures, [`ScriptError::Timeout`],
    /// [`ScriptError::ShutDown`], script and host failures.
    pub async fn call(&self, request: &Req, info: CallInfo) -> Result<Resp, ScriptError> {
        let input =
            serde_json::to_value(request).map_err(|error| ScriptError::InvalidArgument {
                message: format!("request does not encode as JSON: {error}"),
            })?;
        let output = self.runtime.run(self.state.clone(), input, info).await?;
        serde_json::from_value(output).map_err(|error| ScriptError::Response {
            message: error.to_string(),
        })
    }
}

impl<Req, Resp> ScriptHandle<Req, Resp> {
    /// The endpoint name.
    pub fn name(&self) -> &'static str {
        self.state.name
    }

    /// Calls waiting for a concurrency permit right now.
    pub fn queued(&self) -> usize {
        self.state.queued.load(Ordering::SeqCst)
    }
}
