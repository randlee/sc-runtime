//! In-process daemon fixture. Present only with the `test-util` feature.
//!
//! [`DaemonFixture`] calls [`crate::Daemon::builder`] and [`crate::DaemonBuilder::run`].
//! It does not spawn a daemon process and it does not send a process signal.
//! Endpoint text stays with `sc-transport`. This module does not choose an
//! address or a port.
//!
//! Startup is an explicit serving handshake: the daemon thread signals the
//! caller only after `GET /health` succeeds on that same runtime. Drop and
//! [`shutdown`](DaemonFixture::shutdown) join the daemon thread until `run`
//! returns. They do not detach it. [`shutdown`](DaemonFixture::shutdown)
//! returns [`RuntimeError`] when `run` fails or the thread panics.

use crate::constants::{SERVING_PROBE, STARTUP_BUDGET};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use sc_transport::{Client, Endpoint};
use serde::Deserialize;
use tokio::sync::oneshot;
use utoipa_axum::router::OpenApiRouter;

use crate::Ready;
use crate::builder::DaemonBuilder;
use crate::error::{RuntimeError, TransportStep};
use crate::shutdown::RunControl;

type Serving = Result<Endpoint, RuntimeError>;

/// A daemon started through the production builder on a private instance root.
///
/// Drop stops the daemon and joins `run` until it returns. It does not panic
/// and it does not detach the daemon thread. [`shutdown`](Self::shutdown) does
/// the same and returns the `run` result.
pub struct DaemonFixture {
    client: Client,
    endpoint: Endpoint,
    instance_root: PathBuf,
    shutdown_tx: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<Result<(), RuntimeError>>>,
    _temp: tempfile::TempDir,
}

impl DaemonFixture {
    /// Starts a ready builder on a private temporary instance root.
    ///
    /// The builder retains its logger, routes, stores and optional MCP service.
    /// Cleanup runs once before the daemon thread is joined.
    ///
    /// # Errors
    /// Returns the startup or serving error, or a thread join fault.
    pub async fn start_with<S, FStores, Fut, FRoutes, FCleanup, Cleanup>(
        builder: DaemonBuilder<Ready, S, FStores, FRoutes>,
        cleanup: FCleanup,
    ) -> Result<Self, RuntimeError>
    where
        S: Clone + Send + Sync + 'static,
        FStores: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<S, RuntimeError>> + Send + 'static,
        FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
        FCleanup: FnOnce() -> Cleanup + Send + 'static,
        Cleanup: Future<Output = ()> + Send + 'static,
    {
        let temp = match tempfile::tempdir() {
            Ok(temp) => temp,
            Err(error) => {
                drop(builder);
                cleanup().await;
                return Err(RuntimeError::instance_failed(error.to_string()));
            }
        };
        let builder = builder.with_instance_root(temp.path().to_path_buf());
        spawn(builder, temp, cleanup).await
    }

    /// Connected client for this daemon's bound endpoint.
    #[must_use]
    pub fn client(&self) -> &Client {
        &self.client
    }

    /// Bound endpoint. Its [`Display`](Endpoint) text is the `--endpoint` form.
    #[must_use]
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Endpoint text from [`Endpoint`]'s `Display` implementation.
    ///
    /// This is the value accepted by `--endpoint` and the endpoint environment variable.
    #[must_use]
    pub fn endpoint_str(&self) -> String {
        self.endpoint.to_string()
    }

    /// Instance root that holds `daemon.lock`.
    #[must_use]
    pub fn instance_root(&self) -> &Path {
        &self.instance_root
    }

    /// Stops the daemon and waits until the listener has closed.
    ///
    /// The wait joins the daemon thread unconditionally. The thread is not
    /// detached; the test harness detects a hang.
    ///
    /// # Errors
    ///
    /// Returns the error from `run`, or a serve failure if the thread panicked.
    pub async fn shutdown(mut self) -> Result<(), RuntimeError> {
        self.signal_stop();
        self.join().await
    }

    fn signal_stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }

    async fn join(&mut self) -> Result<(), RuntimeError> {
        let Some(thread) = self.thread.take() else {
            return Ok(());
        };
        match join_async(thread).await {
            Ok(result) => result,
            Err(fault) => Err(fault.into_error()),
        }
    }
}

impl Drop for DaemonFixture {
    fn drop(&mut self) {
        self.signal_stop();
        let Some(thread) = self.thread.take() else {
            return;
        };
        // `JoinHandle`'s destructor detaches. Join on this thread instead, and
        // do not panic: the listener is closed only after `run` returns.
        join_quietly(thread);
    }
}

async fn spawn<S, FStores, Fut, FRoutes, FCleanup, Cleanup>(
    builder: DaemonBuilder<Ready, S, FStores, FRoutes>,
    temp: tempfile::TempDir,
    cleanup: FCleanup,
) -> Result<DaemonFixture, RuntimeError>
where
    S: Clone + Send + Sync + 'static,
    FStores: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<S, RuntimeError>> + Send + 'static,
    FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
    FCleanup: FnOnce() -> Cleanup + Send + 'static,
    Cleanup: Future<Output = ()> + Send + 'static,
{
    let root = temp.path().to_path_buf();
    let (serving_tx, serving_rx) = oneshot::channel();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            drop(builder);
            cleanup().await;
            return Err(RuntimeError::serve_failed_io(error));
        }
    };
    let thread = std::thread::spawn(move || {
        drive_on_thread(builder, shutdown_rx, serving_tx, cleanup, runtime)
    });
    let mut owner = StartupOwner {
        shutdown: Some(shutdown_tx),
        thread: Some(thread),
    };
    let endpoint = match tokio::time::timeout(STARTUP_BUDGET, serving_rx).await {
        Ok(Ok(Ok(endpoint))) => endpoint,
        Ok(Ok(Err(err))) => {
            let _ = owner.stop_and_join().await;
            return Err(err);
        }
        Ok(Err(_)) => {
            return Err(match owner.stop_and_join().await {
                Err(err) => err,
                Ok(()) => RuntimeError::serve_failed("daemon exited before it was ready"),
            });
        }
        Err(_) => {
            let _ = owner.stop_and_join().await;
            return Err(RuntimeError::serve_failed(format!(
                "daemon did not become ready within {STARTUP_BUDGET:?}"
            )));
        }
    };
    let client = match Client::new(endpoint.clone()) {
        Ok(client) => client,
        Err(err) => {
            let _ = owner.stop_and_join().await;
            return Err(RuntimeError::from_transport(TransportStep::Bind, err));
        }
    };
    Ok(DaemonFixture {
        client,
        endpoint,
        instance_root: root,
        shutdown_tx: owner.shutdown.take(),
        thread: owner.thread.take(),
        _temp: temp,
    })
}

/// Owns startup until the complete fixture is transferred to the caller.
struct StartupOwner {
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<Result<(), RuntimeError>>>,
}

impl StartupOwner {
    async fn stop_and_join(&mut self) -> Result<(), RuntimeError> {
        drop(self.shutdown.take());
        let Some(thread) = self.thread.take() else {
            return Ok(());
        };
        match join_async(thread).await {
            Ok(result) => result,
            Err(fault) => Err(fault.into_error()),
        }
    }
}

impl Drop for StartupOwner {
    fn drop(&mut self) {
        drop(self.shutdown.take());
        if let Some(thread) = self.thread.take() {
            join_quietly(thread);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum JoinFault {
    Panicked,
}

impl JoinFault {
    fn into_error(self) -> RuntimeError {
        let cause = match self {
            Self::Panicked => "daemon thread panicked".to_owned(),
        };
        RuntimeError::serve_failed(cause)
    }
}

/// Owns a daemon thread until [`join_quietly`] has run.
///
/// Dropping a [`JoinHandle`] detaches the thread. This guard joins instead.
struct JoinGuard {
    thread: Option<JoinHandle<Result<(), RuntimeError>>>,
}

impl JoinGuard {
    fn new(thread: JoinHandle<Result<(), RuntimeError>>) -> Self {
        Self {
            thread: Some(thread),
        }
    }

    /// Joins the thread without detaching it.
    fn join(mut self) -> Result<Result<(), RuntimeError>, JoinFault> {
        let Some(thread) = self.thread.take() else {
            return Ok(Ok(()));
        };
        thread.join().map_err(|_| JoinFault::Panicked)
    }
}

impl Drop for JoinGuard {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            join_quietly(thread);
        }
    }
}

fn join_quietly(thread: JoinHandle<Result<(), RuntimeError>>) {
    let _ = thread.join();
}

async fn join_async(
    thread: JoinHandle<Result<(), RuntimeError>>,
) -> Result<Result<(), RuntimeError>, JoinFault> {
    // Construct before queuing: cancellation of a queued blocking task must
    // drop the owner, which physically joins rather than detaching its thread.
    let guard = JoinGuard::new(thread);
    match tokio::task::spawn_blocking(move || guard.join()).await {
        Ok(result) => result,
        Err(_) => Err(JoinFault::Panicked),
    }
}

#[derive(Debug, Deserialize)]
struct ReadyProbe {
    ok: bool,
}

enum ProbeFailure {
    /// The serve task is still running.
    StillRunning(RuntimeError),
    /// `serve` was polled to completion while waiting for `/health`.
    ServeFinished(RuntimeError),
}

fn drive_on_thread<S, FStores, Fut, FRoutes, FCleanup, Cleanup>(
    builder: DaemonBuilder<Ready, S, FStores, FRoutes>,
    shutdown_rx: oneshot::Receiver<()>,
    serving_tx: oneshot::Sender<Serving>,
    cleanup: FCleanup,
    runtime: tokio::runtime::Runtime,
) -> Result<(), RuntimeError>
where
    S: Clone + Send + Sync + 'static,
    FStores: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<S, RuntimeError>> + Send + 'static,
    FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
    FCleanup: FnOnce() -> Cleanup + Send + 'static,
    Cleanup: Future<Output = ()> + Send + 'static,
{
    runtime.block_on(run_until_stopped(builder, shutdown_rx, serving_tx, cleanup)) // allow: NFR-RUN-0002 fixture thread
}

async fn run_until_stopped<S, FStores, Fut, FRoutes, FCleanup, Cleanup>(
    builder: DaemonBuilder<Ready, S, FStores, FRoutes>,
    shutdown_rx: oneshot::Receiver<()>,
    serving_tx: oneshot::Sender<Serving>,
    cleanup: FCleanup,
) -> Result<(), RuntimeError>
where
    S: Clone + Send + Sync + 'static,
    FStores: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<S, RuntimeError>> + Send + 'static,
    FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
    FCleanup: FnOnce() -> Cleanup + Send + 'static,
    Cleanup: Future<Output = ()> + Send + 'static,
{
    let (bound_tx, bound_rx) = oneshot::channel();
    let builder = builder.with_control(RunControl::detached(Some(shutdown_rx)));
    let mut serve = tokio::spawn(builder.run_with_cleanup_and_bound(
        move |endpoint| {
            let _ = bound_tx.send(endpoint);
        },
        cleanup,
    ));
    let endpoint = match bound_rx.await {
        Ok(endpoint) => endpoint,
        Err(_) => {
            let err = exited_early(serve.await);
            let _ = serving_tx.send(Err(err.clone()));
            return Err(err);
        }
    };
    let client = match Client::new(endpoint.clone()) {
        Ok(client) => client,
        Err(err) => {
            let err = RuntimeError::from_transport(TransportStep::Bind, err);
            let _ = serving_tx.send(Err(err.clone()));
            let _ = serve.await;
            return Err(err);
        }
    };
    match confirm_serving(&client, &mut serve).await {
        Ok(()) => {
            let _ = serving_tx.send(Ok(endpoint));
            task_result(serve.await)
        }
        Err(ProbeFailure::StillRunning(err)) => {
            let _ = serving_tx.send(Err(err.clone()));
            let _ = serve.await;
            Err(err)
        }
        Err(ProbeFailure::ServeFinished(err)) => {
            let _ = serving_tx.send(Err(err.clone()));
            Err(err)
        }
    }
}

async fn confirm_serving(
    client: &Client,
    serve: &mut tokio::task::JoinHandle<Result<(), RuntimeError>>,
) -> Result<(), ProbeFailure> {
    let probe = async {
        tokio::select! {
            biased;
            result = &mut *serve => Err(ProbeFailure::ServeFinished(exited_early(result))),
            probe = client.get::<ReadyProbe>("/health") => match probe {
                Ok(body) if body.ok => Ok(()),
                Ok(_) => Err(ProbeFailure::StillRunning(RuntimeError::serve_failed(
                    "daemon /health reported not ok",
                ))),
                Err(error) => Err(ProbeFailure::StillRunning(RuntimeError::serve_failed(error.to_string()))),
            },
        }
    };
    match tokio::time::timeout(SERVING_PROBE, probe).await {
        Ok(result) => result,
        Err(_) => Err(ProbeFailure::StillRunning(RuntimeError::serve_failed(
            format!("daemon did not answer /health within {SERVING_PROBE:?}"),
        ))),
    }
}

fn task_result(
    result: Result<Result<(), RuntimeError>, tokio::task::JoinError>,
) -> Result<(), RuntimeError> {
    match result {
        Ok(result) => result,
        Err(err) if err.is_panic() => Err(RuntimeError::serve_failed("daemon task panicked")),
        Err(err) => Err(RuntimeError::serve_failed(err.to_string())),
    }
}

fn exited_early(result: Result<Result<(), RuntimeError>, tokio::task::JoinError>) -> RuntimeError {
    match task_result(result) {
        Ok(()) => RuntimeError::serve_failed("daemon exited before it was ready"),
        Err(err) => err,
    }
}

#[cfg(test)]
mod join_tests {
    use super::{JoinFault, JoinGuard, RuntimeError};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn join_preserves_the_actual_thread_error_after_physical_completion() {
        let error = RuntimeError::serve_failed("joined worker's primary error");
        let expected = error.clone();
        let finished = Arc::new(AtomicBool::new(false));
        let observed = finished.clone();
        let thread = std::thread::spawn(move || {
            observed.store(true, Ordering::SeqCst);
            Err(error)
        });
        assert_eq!(JoinGuard::new(thread).join(), Ok(Err(expected)));
        assert!(finished.load(Ordering::SeqCst));
    }

    #[test]
    fn join_returns_the_thread_result() {
        let thread = std::thread::spawn(|| Ok(()));
        assert_eq!(JoinGuard::new(thread).join(), Ok(Ok(())));
    }

    #[test]
    fn a_panicked_thread_is_a_join_fault() {
        let thread = std::thread::spawn(|| -> Result<(), RuntimeError> {
            panic!("daemon thread failed");
        });
        assert!(matches!(
            JoinGuard::new(thread).join(),
            Err(JoinFault::Panicked)
        ));
    }
}
