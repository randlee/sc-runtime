//! The Monty engine: runs a script over monty-invoke's async host functions.
//!
//! One [`MontyInvoker`] serves every endpoint. Its host functions are the
//! vocabulary of [`crate::host::METHODS`]; each looks up the running call by an
//! id carried in the invocation's env, so one compiled-script cache (keyed by
//! content hash, which is what makes hot reload free) serves all calls.
//!
//! A failing host call aborts the script. The typed [`ScriptError`] is parked
//! in the call's slot and returned in place of monty-invoke's string error.

use crate::endpoint::{EngineCall, ScriptEngine};
use crate::error::ScriptError;
use crate::host::{GuardedHost, METHODS};
use monty_invoke::{
    Env, ErrorKind, HostCtx, HostFuture, InvokeError, Invoker, Job, JobKind, MontyInvoker,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Env key carrying the call id from the engine to its host functions.
const CALL_ENV: &str = "SC_SCRIPT_CALL";

/// monty-invoke rejects timeouts below one millisecond.
const MIN_TIMEOUT: Duration = Duration::from_millis(1);

struct Slot {
    host: GuardedHost,
    failure: Mutex<Option<ScriptError>>,
}

#[derive(Default)]
struct Calls {
    next: AtomicU64,
    live: Mutex<HashMap<u64, Arc<Slot>>>,
}

impl Calls {
    fn live(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Arc<Slot>>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lookup(&self, env: &Env) -> Option<Arc<Slot>> {
        let id = env.get(CALL_ENV)?.parse().ok()?;
        self.live().get(&id).cloned()
    }
}

/// Removes a call's slot when the call ends, however it ends.
struct Registered<'a> {
    calls: &'a Calls,
    id: u64,
}

impl Drop for Registered<'_> {
    fn drop(&mut self) {
        self.calls.live().remove(&self.id);
    }
}

/// Runs Monty scripts; see the module docs.
pub struct MontyEngine {
    invoker: MontyInvoker,
    calls: Arc<Calls>,
}

impl std::fmt::Debug for MontyEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MontyEngine").finish_non_exhaustive()
    }
}

impl MontyEngine {
    /// Builds the engine with default Monty resource limits.
    ///
    /// # Errors
    /// [`ScriptError::Host`] if a host function cannot be registered.
    pub fn new() -> Result<Self, ScriptError> {
        let calls = Arc::new(Calls::default());
        let mut invoker = MontyInvoker::new(Default::default());
        for method in METHODS {
            invoker = host_fn(invoker, &calls, method).map_err(|error| ScriptError::Host {
                message: error.to_string(),
            })?;
        }
        Ok(Self { invoker, calls })
    }
}

fn host_fn(
    invoker: MontyInvoker,
    calls: &Arc<Calls>,
    method: &'static str,
) -> Result<MontyInvoker, InvokeError> {
    let calls = calls.clone();
    invoker.with_async_host_fn(
        method,
        move |ctx: HostCtx<'_>, arg: Value| -> HostFuture<'_> {
            let calls = calls.clone();
            Box::pin(async move {
                let slot = calls.lookup(ctx.env).ok_or_else(|| InvokeError {
                    kind: ErrorKind::Panicked,
                    message: "host call outside a script call".to_owned(),
                })?;
                slot.host.dispatch(method, arg).await.map_err(|error| {
                    let message = error.to_string();
                    *slot.failure.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
                    InvokeError {
                        kind: ErrorKind::Panicked,
                        message,
                    }
                })
            })
        },
    )
}

fn script_error(error: InvokeError) -> ScriptError {
    match error.kind {
        ErrorKind::TimedOut => ScriptError::Timeout,
        ErrorKind::Cancelled => ScriptError::Cancelled,
        _ => ScriptError::Script {
            message: error.message,
        },
    }
}

#[async_trait::async_trait]
impl ScriptEngine for MontyEngine {
    async fn run(&self, call: EngineCall) -> Result<Value, ScriptError> {
        let slot = Arc::new(Slot {
            host: call.host,
            failure: Mutex::new(None),
        });
        let id = self.calls.next.fetch_add(1, Ordering::Relaxed);
        self.calls.live().insert(id, slot.clone());
        let _registered = Registered {
            calls: &self.calls,
            id,
        };
        let job = Job {
            kind: JobKind::new("monty").map_err(script_error)?,
            spec: json!({ "source": call.source.text }),
            timeout: call.timeout.max(MIN_TIMEOUT),
        };
        let env = Env::from([(CALL_ENV.to_owned(), id.to_string())]);
        let result = self
            .invoker
            .invoke(&job, &call.input, &env, call.cancel)
            .await;
        match result {
            Ok(mut output) if output.len() == 1 => Ok(output.remove(0)),
            Ok(output) => Err(ScriptError::Script {
                message: format!(
                    "script must return a list of exactly one object, got {} items",
                    output.len()
                ),
            }),
            Err(error) => {
                let typed = slot
                    .failure
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                Err(typed.unwrap_or_else(|| script_error(error)))
            }
        }
    }
}
