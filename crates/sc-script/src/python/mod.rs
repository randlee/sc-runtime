//! The Python bridge: [`PythonEngine`] runs Python scripts in worker
//! processes and serves their host calls through [`GuardedHost::dispatch`].
//!
//! Python never runs inside the daemon (REQ-SCR-0007, ADR-RUN-0034). Each call
//! goes to a worker process, started per call or taken from a worker pool; one
//! worker handles one request at a time. A timeout, a cancel, or a dropped
//! call future kills the worker and a later call starts a fresh one
//! (REQ-SCR-0012). [`ScriptEngine::shutdown`] kills and reaps every worker and
//! returns when all have exited (REQ-SCR-0014).
//!
//! # Interpreter
//!
//! By default workers start as `uv run --project <project_dir> python -u -c
//! <worker>` with `<project_dir>` (default `scripts`) as the working directory,
//! so uv uses its `pyproject.toml` and `uv.lock` (REQ-SCR-0008).
//! [`PythonEngineBuilder::interpreter`] replaces the `uv run --project ... python`
//! prefix with a program and arguments; `-u -c <worker>` is still appended, so
//! the override must accept the interpreter's command line. The worker loop
//! (`worker.py`) is passed with `-c`; the daemon writes no files.
//!
//! # Pools
//!
//! An endpoint runs in an [`EndpointMode`]: a fresh process per call, the
//! shared pool, a named pool shared by several endpoints, or a dedicated pool.
//! Pools are separated by access mode: a read-only and a read-write endpoint
//! never share a worker, even in the same named pool. A pool starts workers on
//! demand up to its size; further calls wait for a free worker. When
//! `EngineCall.source.hash` differs from the version a pooled worker ran, that
//! worker is killed and replaced (hot reload).
//!
//! # Wire protocol
//!
//! JSON-RPC 2.0, one JSON object per line (UTF-8, `\n` terminated, no embedded
//! newlines), over the worker's stdin (host to worker) and stdout (worker to
//! host). stderr is inherited from the daemon and carries no protocol; the
//! worker must keep stdout for protocol lines only, and every stdout line must
//! parse as one object. A line over 16 MiB, a malformed line or an unexpected
//! message kills the worker and fails the call with [`ScriptError::Script`].
//!
//! Host to worker, the request to run one script (`id` is an integer, unique
//! per worker; `hash` is lowercase hex SHA-256 of `text`):
//!
//! ```json
//! {"jsonrpc":"2.0","id":1,"method":"run","params":{"endpoint":"widget.list",
//!  "source":{"path":"scripts/widget_list.py","hash":"ab..","text":"..."},"input":{}}}
//! ```
//!
//! Worker to host, a host call. `method` is one of [`crate::METHODS`] and
//! `params` the object [`GuardedHost::dispatch`] documents; `id` is any string
//! or integer and is echoed back:
//!
//! ```json
//! {"jsonrpc":"2.0","id":7,"method":"store_get","params":{"store":"main","table":"widgets","key":[1]}}
//! ```
//!
//! Host to worker, the reply. Success carries the dispatch result; failure an
//! error object whose `data.kind` is `access_denied`, `config_denied`,
//! `invalid_argument`, `not_found`, `storage`, `host` or `other` (codes:
//! -32001 access denied, -32002 config denied, -32602 invalid argument, -32004
//! not found, -32005 storage, -32000 anything else). A host error does not stop
//! the script; the script may handle it:
//!
//! ```json
//! {"jsonrpc":"2.0","id":7,"result":{"name":"a"}}
//! {"jsonrpc":"2.0","id":7,"error":{"code":-32001,"message":"...","data":{"kind":"access_denied","operation":"transaction"}}}
//! ```
//!
//! Worker to host, the `log` notification (no `id`, no reply; `level` defaults
//! to `info`). It maps to `dispatch("log", params)`; a failing log is dropped.
//! `log` is the only notification a worker may send:
//!
//! ```json
//! {"jsonrpc":"2.0","method":"log","params":{"level":"info","message":"hi","fields":{}}}
//! ```
//!
//! Worker to host, the end of the request, with the run `id`. `result` must be
//! a list of exactly one object, as for Monty scripts (anything else fails the
//! call with [`ScriptError::Script`] and the worker stays pooled); an
//! `error` makes the call fail with [`ScriptError::Script`] (`data.traceback`
//! is appended to the message when it is a string) and the worker stays
//! pooled. Host calls are served in arrival order while the request runs:
//!
//! ```json
//! {"jsonrpc":"2.0","id":1,"result":[{"count":2}]}
//! {"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"ValueError: bad","data":{"traceback":"..."}}}
//! ```
//!
//! A worker stops when its stdin closes or it is killed.

mod pool;
mod wire;

use crate::endpoint::{EngineCall, ScriptEngine};
use crate::error::ScriptError;
use async_trait::async_trait;
use pool::{Launch, Pool, Shared, Worker};
use sc_command::AccessMode;
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::OsString;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use tokio_util::sync::CancellationToken;
use wire::Incoming;

/// The embedded minimal worker loop, passed to the interpreter with `-c`.
const WORKER: &str = include_str!("worker.py");

/// Size of the shared pool unless configured.
pub const DEFAULT_POOL_SIZE: NonZeroUsize = NonZeroUsize::new(4).unwrap();

/// How an endpoint's calls reach Python processes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndpointMode {
    /// A new process for each call, killed when the call ends.
    PerCall,
    /// The engine's shared default pool.
    Shared,
    /// A pool declared with [`PythonEngineBuilder::pool`], shared by every
    /// endpoint that names it.
    Named(String),
    /// A pool of this size used by this endpoint alone.
    Dedicated(NonZeroUsize),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum PoolId {
    Shared,
    Named(String),
    Endpoint(String),
}

/// Pools are separated by access mode: `writes` is `true` for read-write.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PoolKey {
    id: PoolId,
    writes: bool,
}

/// Builds a [`PythonEngine`].
#[derive(Debug)]
pub struct PythonEngineBuilder {
    project_dir: PathBuf,
    interpreter: Option<(OsString, Vec<OsString>)>,
    default_mode: EndpointMode,
    shared_size: NonZeroUsize,
    pools: HashMap<String, NonZeroUsize>,
    endpoints: HashMap<String, EndpointMode>,
}

impl PythonEngineBuilder {
    /// The uv project directory and the workers' working directory (default `scripts`).
    #[must_use]
    pub fn project_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.project_dir = dir.into();
        self
    }

    /// Starts workers with `program args... -u -c <worker>` instead of uv.
    #[must_use]
    pub fn interpreter<I, S>(mut self, program: impl Into<OsString>, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.interpreter = Some((program.into(), args.into_iter().map(Into::into).collect()));
        self
    }

    /// The mode of endpoints without their own (default [`EndpointMode::Shared`]).
    #[must_use]
    pub fn default_mode(mut self, mode: EndpointMode) -> Self {
        self.default_mode = mode;
        self
    }

    /// The size of the shared pool (default [`DEFAULT_POOL_SIZE`]).
    #[must_use]
    pub fn shared_pool_size(mut self, size: NonZeroUsize) -> Self {
        self.shared_size = size;
        self
    }

    /// Declares a named pool, selected with [`EndpointMode::Named`].
    #[must_use]
    pub fn pool(mut self, name: impl Into<String>, size: NonZeroUsize) -> Self {
        self.pools.insert(name.into(), size);
        self
    }

    /// Sets the mode of one endpoint, by endpoint name.
    #[must_use]
    pub fn endpoint(mut self, name: impl Into<String>, mode: EndpointMode) -> Self {
        self.endpoints.insert(name.into(), mode);
        self
    }

    /// Builds the engine. Starts no process.
    ///
    /// # Errors
    /// [`ScriptError::InvalidArgument`] when an endpoint or the default mode
    /// names a pool that was not declared, or the interpreter program is empty.
    pub fn build(self) -> Result<PythonEngine, ScriptError> {
        for mode in self.endpoints.values().chain([&self.default_mode]) {
            if let EndpointMode::Named(name) = mode
                && !self.pools.contains_key(name)
            {
                return Err(ScriptError::invalid(format!(
                    "unknown python pool `{name}`"
                )));
            }
        }
        let (program, mut args) = match self.interpreter {
            Some((program, _)) if program.is_empty() => {
                return Err(ScriptError::invalid("empty python interpreter program"));
            }
            Some(command) => command,
            None => (
                OsString::from("uv"),
                vec![
                    "run".into(),
                    "--project".into(),
                    self.project_dir.clone().into_os_string(),
                    "python".into(),
                ],
            ),
        };
        args.extend(["-u".into(), "-c".into(), WORKER.into()]);
        Ok(PythonEngine {
            inner: Arc::new(Inner {
                launch: Launch {
                    program,
                    args,
                    cwd: self.project_dir,
                },
                default_mode: self.default_mode,
                shared_size: self.shared_size,
                pools_cfg: self.pools,
                endpoints: self.endpoints,
                pools: Mutex::default(),
                shared: Arc::new(Shared::default()),
                stop: CancellationToken::new(),
            }),
        })
    }
}

struct Inner {
    launch: Launch,
    default_mode: EndpointMode,
    shared_size: NonZeroUsize,
    pools_cfg: HashMap<String, NonZeroUsize>,
    endpoints: HashMap<String, EndpointMode>,
    pools: Mutex<HashMap<PoolKey, Arc<Pool>>>,
    shared: Arc<Shared>,
    stop: CancellationToken,
}

impl Inner {
    /// The pool for a call, created on first use; `None` is process-per-call.
    fn pool_for(&self, endpoint: &str, access: AccessMode) -> Option<Arc<Pool>> {
        let mode = self.endpoints.get(endpoint).unwrap_or(&self.default_mode);
        let (id, size) = match mode {
            EndpointMode::PerCall => return None,
            EndpointMode::Shared => (PoolId::Shared, self.shared_size),
            EndpointMode::Named(name) => (
                PoolId::Named(name.clone()),
                self.pools_cfg
                    .get(name)
                    .copied()
                    .unwrap_or(self.shared_size),
            ),
            EndpointMode::Dedicated(size) => (PoolId::Endpoint(endpoint.to_owned()), *size),
        };
        let key = PoolKey {
            id,
            writes: access == AccessMode::ReadWrite,
        };
        let mut pools = self.pools.lock().unwrap_or_else(PoisonError::into_inner);
        Some(Arc::clone(
            pools
                .entry(key)
                .or_insert_with(|| Arc::new(Pool::new(size.get()))),
        ))
    }
}

/// Runs Python endpoints in worker processes over the JSON-lines protocol
/// described in the [module docs](self).
#[derive(Clone)]
pub struct PythonEngine {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for PythonEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PythonEngine")
            .field("live_workers", &self.live_workers())
            .finish_non_exhaustive()
    }
}

impl PythonEngine {
    /// A builder with uv in `scripts`, a shared pool of [`DEFAULT_POOL_SIZE`]
    /// and every endpoint on the shared pool.
    #[must_use]
    pub fn builder() -> PythonEngineBuilder {
        PythonEngineBuilder {
            project_dir: PathBuf::from("scripts"),
            interpreter: None,
            default_mode: EndpointMode::Shared,
            shared_size: DEFAULT_POOL_SIZE,
            pools: HashMap::new(),
            endpoints: HashMap::new(),
        }
    }

    /// Worker processes started and not yet reaped.
    #[must_use]
    pub fn live_workers(&self) -> usize {
        self.inner.shared.live()
    }

    /// Worker processes started over the engine's lifetime.
    #[must_use]
    pub fn spawned_workers(&self) -> u64 {
        self.inner.shared.spawned()
    }
}

/// Why a conversation with a worker ended without a result.
struct Failure {
    error: ScriptError,
    /// The worker is back at its read loop and may serve another request.
    reusable: bool,
}

fn broken(message: impl Into<String>) -> Failure {
    Failure {
        error: ScriptError::Script {
            message: message.into(),
        },
        reusable: false,
    }
}

/// The response of a script is a list of exactly one object (as for Monty);
/// the engine returns the object.
fn one_object(result: Value) -> Result<Value, Failure> {
    let refuse = |message: String| Failure {
        error: ScriptError::Script { message },
        reusable: true,
    };
    match result {
        Value::Array(mut items) if items.len() == 1 && items[0].is_object() => Ok(items.remove(0)),
        Value::Array(items) => Err(refuse(format!(
            "script must return a list of exactly one object, got {} items",
            items.len()
        ))),
        _ => Err(refuse(
            "script must return a list of exactly one object, got a non-list `result`".to_owned(),
        )),
    }
}

async fn converse(worker: &mut Worker, call: &EngineCall) -> Result<Value, Failure> {
    worker.note_script(&call.source);
    let run_id = worker.next_id().map_err(broken)?;
    let request = wire::run_request(run_id, call.endpoint, &call.source, &call.input);
    worker.send(&request).await.map_err(broken)?;
    let mut buf = Vec::new();
    loop {
        if !worker.read_line(&mut buf).await.map_err(broken)? {
            return Err(broken("python worker exited before finishing the call"));
        }
        match wire::parse(&buf).map_err(|e| broken(format!("python worker protocol error: {e}")))? {
            Incoming::Notify { method, params } if method == "log" => {
                // A notification has no reply channel; a failed log is dropped.
                let _ = call.host.dispatch("log", params).await;
            }
            Incoming::Notify { method, .. } => {
                return Err(broken(format!(
                    "python worker sent the unsupported notification `{method}`"
                )));
            }
            Incoming::Call { id, method, params } => {
                let reply = match call.host.dispatch(&method, params).await {
                    Ok(result) => wire::ok_reply(id, result),
                    Err(error) => wire::err_reply(id, &error),
                };
                worker.send(&reply).await.map_err(broken)?;
            }
            Incoming::Done { id, outcome } => {
                if id != run_id {
                    return Err(broken(format!(
                        "python worker answered request {id}, expected {run_id}"
                    )));
                }
                let result = outcome.map_err(|e| {
                    let mut message = e.message;
                    let traceback = e
                        .data
                        .as_ref()
                        .and_then(|d| d.get("traceback"))
                        .and_then(Value::as_str);
                    if let Some(traceback) = traceback {
                        message.push('\n');
                        message.push_str(traceback);
                    }
                    Failure {
                        error: ScriptError::Script { message },
                        reusable: true,
                    }
                })?;
                return one_object(result);
            }
        }
    }
}

/// What ended a call before the worker answered.
async fn interrupted(inner: &Inner, call: &EngineCall) -> ScriptError {
    tokio::select! {
        biased;
        () = call.cancel.cancelled() => ScriptError::Cancelled,
        () = inner.stop.cancelled() => ScriptError::ShutDown,
        () = tokio::time::sleep(call.timeout) => ScriptError::Timeout,
    }
}

#[async_trait]
impl ScriptEngine for PythonEngine {
    async fn run(&self, call: EngineCall) -> Result<Value, ScriptError> {
        let inner = &self.inner;
        // Take the token before the closed check so `shutdown` cannot miss this call.
        let _token = inner.shared.tracker.token();
        if inner.shared.tracker.is_closed() {
            return Err(ScriptError::ShutDown);
        }
        let pool = inner.pool_for(call.endpoint, call.host.context().access);
        let acquire = async {
            match &pool {
                Some(pool) => {
                    pool.checkout(&inner.shared, &inner.launch, &call.source)
                        .await
                }
                None => Worker::spawn(&inner.shared, &inner.launch, None),
            }
        };
        let mut worker = tokio::select! {
            biased;
            error = interrupted(inner, &call) => return Err(error),
            worker = acquire => worker?,
        };
        let outcome = tokio::select! {
            biased;
            error = interrupted(inner, &call) => Err(Failure { error, reusable: false }),
            result = converse(&mut worker, &call) => result,
        };
        let closed = inner.shared.tracker.is_closed();
        match (outcome, &pool) {
            (Ok(value), Some(pool)) => {
                pool.release(worker, closed).await;
                Ok(value)
            }
            (Err(failure), Some(pool)) if failure.reusable => {
                pool.release(worker, closed).await;
                Err(failure.error)
            }
            (Ok(value), None) => {
                worker.kill().await;
                Ok(value)
            }
            (Err(failure), _) => {
                worker.kill().await;
                Err(failure.error)
            }
        }
    }

    async fn shutdown(&self) {
        let inner = &self.inner;
        inner.shared.tracker.close();
        inner.stop.cancel();
        inner.shared.tracker.wait().await;
        let pools: Vec<Arc<Pool>> = inner
            .pools
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        for pool in pools {
            pool.drain().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn args(engine: &PythonEngine) -> Vec<&OsStr> {
        engine
            .inner
            .launch
            .args
            .iter()
            .map(OsString::as_os_str)
            .collect()
    }

    #[test]
    fn default_launch_is_uv_run_with_the_scripts_project() {
        let engine = PythonEngine::builder().build().unwrap();
        let launch = &engine.inner.launch;
        assert_eq!(launch.program, "uv");
        assert_eq!(launch.cwd, PathBuf::from("scripts"));
        let args = args(&engine);
        assert_eq!(
            &args[..6],
            ["run", "--project", "scripts", "python", "-u", "-c"].map(OsStr::new)
        );
        assert_eq!(args[6], WORKER);
    }

    #[test]
    fn an_interpreter_override_replaces_uv() {
        let engine = PythonEngine::builder()
            .project_dir("proj")
            .interpreter("python3.13", ["-X", "utf8"])
            .build()
            .unwrap();
        assert_eq!(engine.inner.launch.program, "python3.13");
        assert_eq!(engine.inner.launch.cwd, PathBuf::from("proj"));
        let args = args(&engine);
        assert_eq!(
            &args[..5],
            ["-X", "utf8", "-u", "-c", WORKER].map(OsStr::new)
        );
        assert!(!args.contains(&OsStr::new("uv")));
    }

    #[test]
    fn an_empty_interpreter_program_is_refused() {
        let err = PythonEngine::builder()
            .interpreter("", Vec::<&str>::new())
            .build()
            .unwrap_err();
        assert!(matches!(err, ScriptError::InvalidArgument { .. }));
    }
}
