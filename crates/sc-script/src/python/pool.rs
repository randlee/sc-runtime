//! Worker processes and the pools that hold them.

use super::wire::{self, MAX_LINE};
use crate::endpoint::ScriptSource;
use crate::error::ScriptError;
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_util::task::TaskTracker;

type Hash = [u8; 32];

/// How worker processes are started.
#[derive(Debug)]
pub(super) struct Launch {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
}

/// State every worker shares with its engine: the tracker that owns reaper
/// tasks and the process counters.
#[derive(Debug, Default)]
pub(super) struct Shared {
    pub tracker: TaskTracker,
    live: AtomicUsize,
    spawned: AtomicU64,
}

impl Shared {
    pub fn live(&self) -> usize {
        self.live.load(Ordering::SeqCst)
    }

    pub fn spawned(&self) -> u64 {
        self.spawned.load(Ordering::SeqCst)
    }
}

struct Proc {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

/// One worker process. Dropping a worker never leaks the process: it is killed
/// and reaped by a task on the engine's tracker, which `shutdown` awaits.
pub(super) struct Worker {
    proc: Option<Proc>,
    permit: Option<OwnedSemaphorePermit>,
    seen: HashMap<PathBuf, Hash>,
    shared: Arc<Shared>,
}

impl Worker {
    pub fn spawn(
        shared: &Arc<Shared>,
        launch: &Launch,
        permit: Option<OwnedSemaphorePermit>,
    ) -> Result<Self, ScriptError> {
        let fail = |what: &str| ScriptError::Script {
            message: format!(
                "cannot start python worker `{}`: {what}",
                launch.program.to_string_lossy()
            ),
        };
        let mut child = Command::new(&launch.program)
            .args(&launch.args)
            .current_dir(&launch.cwd)
            .env("PYTHONIOENCODING", "utf-8")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Tracebacks and stray prints reach the daemon's stderr.
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| fail(&e.to_string()))?;
        let stdin = child.stdin.take().ok_or_else(|| fail("no stdin pipe"))?;
        let stdout = child.stdout.take().ok_or_else(|| fail("no stdout pipe"))?;
        shared.live.fetch_add(1, Ordering::SeqCst);
        shared.spawned.fetch_add(1, Ordering::SeqCst);
        Ok(Self {
            proc: Some(Proc {
                child,
                stdin,
                stdout: BufReader::new(stdout),
                next_id: 0,
            }),
            permit,
            seen: HashMap::new(),
            shared: Arc::clone(shared),
        })
    }

    /// Kills the process and waits for it to exit. If this future is dropped
    /// before the wait ends, `Drop` finishes the reaping.
    pub async fn kill(mut self) {
        if let Some(proc) = self.proc.as_mut() {
            // An already exited process makes `start_kill` fail; `wait` still reaps it.
            let _ = proc.child.start_kill();
            let _ = proc.child.wait().await;
        }
        if self.proc.take().is_some() {
            self.shared.live.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Whether the process has already exited (a crashed idle worker).
    fn exited(&mut self) -> bool {
        self.proc
            .as_mut()
            .is_none_or(|p| !matches!(p.child.try_wait(), Ok(None)))
    }

    pub fn note_script(&mut self, source: &ScriptSource) {
        self.seen.insert(source.path.clone(), source.hash);
    }

    fn stale(&self, latest: &HashMap<PathBuf, Hash>) -> bool {
        self.seen
            .iter()
            .any(|(path, hash)| latest.get(path).is_some_and(|now| now != hash))
    }

    /// Allocates the id of the next `run` request.
    pub fn next_id(&mut self) -> Result<u64, String> {
        let proc = self.proc.as_mut().ok_or("worker already stopped")?;
        proc.next_id += 1;
        Ok(proc.next_id)
    }

    pub async fn send(&mut self, message: &Value) -> Result<(), String> {
        let proc = self.proc.as_mut().ok_or("worker already stopped")?;
        let bytes = wire::line(message);
        proc.stdin
            .write_all(&bytes)
            .await
            .map_err(|e| format!("cannot write to python worker: {e}"))?;
        proc.stdin
            .flush()
            .await
            .map_err(|e| format!("cannot write to python worker: {e}"))
    }

    /// Reads one line into `buf`; `Ok(false)` is end of file.
    pub async fn read_line(&mut self, buf: &mut Vec<u8>) -> Result<bool, String> {
        let proc = self.proc.as_mut().ok_or("worker already stopped")?;
        buf.clear();
        let mut limited = (&mut proc.stdout).take(MAX_LINE as u64 + 1);
        let n = limited
            .read_until(b'\n', buf)
            .await
            .map_err(|e| format!("cannot read from python worker: {e}"))?;
        if n == 0 {
            return Ok(false);
        }
        if buf.last() != Some(&b'\n') {
            return Err(if buf.len() > MAX_LINE {
                "python worker wrote a line over the size limit".to_owned()
            } else {
                "python worker exited in the middle of a message".to_owned()
            });
        }
        Ok(true)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let Some(mut proc) = self.proc.take() else {
            return;
        };
        if tokio::runtime::Handle::try_current().is_err() {
            // No runtime to reap on; `kill_on_drop` still kills the process.
            return;
        }
        let permit = self.permit.take();
        let shared = Arc::clone(&self.shared);
        self.shared.tracker.spawn(async move {
            let _ = proc.child.start_kill();
            let _ = proc.child.wait().await;
            shared.live.fetch_sub(1, Ordering::SeqCst);
            drop(permit);
        });
    }
}

/// A set of workers sharing one concurrency limit.
pub(super) struct Pool {
    slots: Arc<Semaphore>,
    idle: Mutex<Vec<Worker>>,
    latest: Mutex<HashMap<PathBuf, Hash>>,
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Pool {
    pub fn new(size: usize) -> Self {
        Self {
            slots: Arc::new(Semaphore::new(size)),
            idle: Mutex::default(),
            latest: Mutex::default(),
        }
    }

    /// Waits for a free slot, then returns an idle worker that has not run an
    /// older version of the script, or starts one. Workers of an older version
    /// (hot reload) and workers that exited are killed and reaped first.
    pub async fn checkout(
        &self,
        shared: &Arc<Shared>,
        launch: &Launch,
        source: &ScriptSource,
    ) -> Result<Worker, ScriptError> {
        let permit = Arc::clone(&self.slots)
            .acquire_owned()
            .await
            .map_err(|_| ScriptError::ShutDown)?;
        let (chosen, doomed) = {
            let mut latest = locked(&self.latest);
            latest.insert(source.path.clone(), source.hash);
            let mut idle = locked(&self.idle);
            let mut keep = Vec::new();
            let mut doomed = Vec::new();
            for mut worker in idle.drain(..) {
                if worker.exited() || worker.stale(&latest) {
                    doomed.push(worker);
                } else {
                    keep.push(worker);
                }
            }
            let chosen = keep.pop();
            *idle = keep;
            (chosen, doomed)
        };
        for worker in doomed {
            worker.kill().await;
        }
        match chosen {
            Some(mut worker) => {
                worker.permit = Some(permit);
                Ok(worker)
            }
            None => Worker::spawn(shared, launch, Some(permit)),
        }
    }

    /// Returns a healthy worker; one that ran a superseded script version, or
    /// any worker after shutdown began, is killed instead.
    pub async fn release(&self, mut worker: Worker, closed: bool) {
        let stale = worker.stale(&locked(&self.latest));
        if closed || stale {
            worker.kill().await;
            return;
        }
        // Push before the permit drops so a waiter finds the worker.
        let permit = worker.permit.take();
        locked(&self.idle).push(worker);
        drop(permit);
    }

    /// Kills and reaps every idle worker.
    pub async fn drain(&self) {
        let idle = std::mem::take(&mut *locked(&self.idle));
        for worker in idle {
            worker.kill().await;
        }
    }
}
