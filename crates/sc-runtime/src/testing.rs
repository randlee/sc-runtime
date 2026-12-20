//! In-process daemon fixture. Present only with the `test-util` feature.
//!
//! [`DaemonFixture`] calls [`crate::Daemon::builder`] and [`crate::DaemonBuilder::run`].
//! It does not spawn a daemon process and it does not send a process signal.
//! Endpoint text stays with `sc-transport`. This module does not choose an
//! address or a port.
//!
//! Startup signals the caller after a health request reaches the daemon. Drop and
//! [`shutdown`](DaemonFixture::shutdown) join the daemon thread until `run`
//! returns. They do not detach it. [`shutdown`](DaemonFixture::shutdown)
//! returns [`RuntimeError`] when `run` fails or the thread panics.

#[cfg(feature = "testing")]
mod contract;
#[cfg(feature = "testing")]
mod harness;
#[cfg(feature = "testing")]
mod macros;
#[cfg(all(feature = "testing", unix))]
mod stub;

#[cfg(feature = "testing")]
pub use axum::http::{Method, StatusCode};
#[cfg(feature = "testing")]
pub use contract::{
    Case, Expect, check_case, check_health, check_malformed_bodies, check_openapi,
    check_unknown_path, run_cases,
};
#[cfg(feature = "testing")]
pub use harness::{HarnessResponse, RouterHarness, block_on, temp_dir};
/// Re-exported so the macros can name them without the caller importing them.
#[cfg(feature = "testing")]
pub use sc_command::{Envelope, ErrorKind};
#[cfg(all(feature = "testing", unix))]
pub use stub::{DaemonStub, RecordedRequest, StubScript};
#[cfg(feature = "testing")]
pub use tempfile::TempDir;

use crate::constants::STARTUP_BUDGET;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use sc_transport::{Client, Endpoint};
use tokio::sync::oneshot;
use utoipa_axum::router::OpenApiRouter;

use crate::Ready;
use crate::builder::DaemonBuilder;
use crate::error::{RuntimeError, TransportStep};
use crate::shutdown::RunControl;

type Serving = Result<Endpoint, RuntimeError>;

#[cfg(test)]
struct StartupGate {
    bound: oneshot::Sender<()>,
    release: oneshot::Receiver<()>,
    probe: oneshot::Sender<()>,
}

/// A daemon started through the production builder on a private instance root.
///
/// Drop stops the daemon and joins `run` until it returns. It does not panic
/// and it does not detach the daemon thread. [`shutdown`](Self::shutdown) does
/// the same and returns the `run` result.
pub struct DaemonFixture {
    client: Client,
    endpoint: Endpoint,
    instance_root: PathBuf,
    // Fields drop in order: stop and join before the temporary root is removed.
    running: Running,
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
                return Err(RuntimeError::instance_failed(error));
            }
        };
        let builder = builder.with_instance_root(temp.path().to_path_buf());
        spawn(
            builder,
            temp,
            cleanup,
            #[cfg(test)]
            None,
        )
        .await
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
        self.running.stop_and_join().await
    }
}

async fn spawn<S, FStores, Fut, FRoutes, FCleanup, Cleanup>(
    builder: DaemonBuilder<Ready, S, FStores, FRoutes>,
    temp: tempfile::TempDir,
    cleanup: FCleanup,
    #[cfg(test)] gate: Option<StartupGate>,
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
    #[cfg(test)]
    let (bound_gate, probe) = gate.map_or((None, None), |gate| {
        (Some((gate.bound, gate.release)), Some(gate.probe))
    });
    let thread = std::thread::spawn(move || {
        let future = run_until_stopped(
            builder,
            shutdown_rx,
            serving_tx,
            cleanup,
            #[cfg(test)]
            bound_gate,
        );
        runtime.block_on(future) // allow: NFR-RUN-0002 fixture thread
    });
    let mut owner = Running {
        shutdown: Some(shutdown_tx),
        thread: Some(JoinGuard::new(thread)),
    };
    let (endpoint, client) = connect_ready(
        &mut owner,
        serving_rx,
        #[cfg(test)]
        probe,
    )
    .await?;
    Ok(DaemonFixture {
        client,
        endpoint,
        instance_root: root,
        running: owner,
        _temp: temp,
    })
}

async fn connect_ready(
    owner: &mut Running,
    serving_rx: oneshot::Receiver<Serving>,
    #[cfg(test)] probe: Option<oneshot::Sender<()>>,
) -> Result<(Endpoint, Client), RuntimeError> {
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
    let client =
        match Client::new_with_test_timeouts(endpoint.clone(), STARTUP_BUDGET, STARTUP_BUDGET) {
            Ok(client) => client,
            Err(err) => {
                let _ = owner.stop_and_join().await;
                return Err(RuntimeError::from_transport(TransportStep::Bind, err));
            }
        };
    let health = tokio::time::timeout(
        STARTUP_BUDGET,
        client.get::<serde::de::IgnoredAny>("/health"),
    );
    #[cfg(test)]
    let health = async {
        let mut probe = probe;
        tokio::pin!(health);
        std::future::poll_fn(|cx| {
            let polled = health.as_mut().poll(cx);
            if polled.is_pending()
                && let Some(probe) = probe.take()
            {
                let _ = probe.send(());
            }
            polled
        })
        .await
    };
    let health = health.await;
    match health {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => {
            let _ = owner.stop_and_join().await;
            return Err(RuntimeError::from_transport(TransportStep::Bind, error));
        }
        Err(_) => {
            let _ = owner.stop_and_join().await;
            return Err(RuntimeError::serve_failed(format!(
                "daemon did not serve /health within {STARTUP_BUDGET:?}"
            )));
        }
    }
    Ok((endpoint, client))
}

/// Owns shutdown and thread joining during startup and fixture use.
struct Running {
    // Dropping the sender requests shutdown before the join guard blocks.
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinGuard>,
}

impl Running {
    async fn stop_and_join(&mut self) -> Result<(), RuntimeError> {
        drop(self.shutdown.take());
        let Some(thread) = self.thread.take() else {
            return Ok(());
        };
        join_async(thread).await
    }
}

/// Owns a daemon thread until it has been joined.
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
    fn join(mut self) -> Result<(), RuntimeError> {
        let Some(thread) = self.thread.take() else {
            return Ok(());
        };
        thread
            .join()
            .map_err(|_| RuntimeError::serve_failed("daemon thread panicked"))?
    }
}

impl Drop for JoinGuard {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn join_async(guard: JoinGuard) -> Result<(), RuntimeError> {
    // Construct before queuing: cancellation of a queued blocking task must
    // drop the owner, which physically joins rather than detaching its thread.
    match tokio::task::spawn_blocking(move || guard.join()).await {
        Ok(result) => result,
        Err(error) => Err(join_error(error)),
    }
}

fn join_error(error: tokio::task::JoinError) -> RuntimeError {
    RuntimeError::serve_failed(if error.is_panic() {
        "daemon thread panicked"
    } else {
        "daemon join task cancelled"
    })
}

async fn run_until_stopped<S, FStores, Fut, FRoutes, FCleanup, Cleanup>(
    builder: DaemonBuilder<Ready, S, FStores, FRoutes>,
    shutdown_rx: oneshot::Receiver<()>,
    serving_tx: oneshot::Sender<Serving>,
    cleanup: FCleanup,
    #[cfg(test)] gate: Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>,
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
    let control = RunControl::detached(Some(shutdown_rx));
    #[cfg(test)]
    let (control, bound) = {
        let mut control = control;
        let bound = gate.map(|(bound, release)| {
            control.bound_gate = Some(release);
            bound
        });
        (control, bound)
    };
    let builder = builder.with_control(control);
    let serve = tokio::spawn(builder.run_with_cleanup_and_bound(
        move |endpoint| {
            let _ = bound_tx.send(endpoint);
            #[cfg(test)]
            if let Some(bound) = bound {
                let _ = bound.send(());
            }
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
    let _ = serving_tx.send(Ok(endpoint));
    task_result(serve.await)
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
    use super::{JoinGuard, RuntimeError, join_error};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn fixture_waits_for_a_serving_round_trip_after_bind() {
        let temp = tempfile::tempdir().unwrap();
        let config = crate::DaemonConfig {
            endpoint_flag: Some("tcp:127.0.0.1:0".into()),
            ..crate::DaemonConfig::default()
        };
        let app = sc_transport::AppName::new("fixture-startup").unwrap();
        let builder = crate::Daemon::builder(&app, &config)
            .stores(|| async { Ok(()) })
            .routes(|()| utoipa_axum::router::OpenApiRouter::new())
            .with_instance_root(temp.path().to_path_buf());
        let (bound, observed) = tokio::sync::oneshot::channel();
        let (release, wait) = tokio::sync::oneshot::channel();
        let (probe, probing) = tokio::sync::oneshot::channel();
        let fixture = tokio::spawn(super::spawn(
            builder,
            temp,
            || async {},
            Some(super::StartupGate {
                bound,
                release: wait,
                probe,
            }),
        ));
        tokio::time::timeout(super::STARTUP_BUDGET, observed)
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(super::STARTUP_BUDGET, probing)
            .await
            .unwrap()
            .unwrap();
        assert!(
            !fixture.is_finished(),
            "fixture completed before the listener served"
        );
        release.send(()).unwrap();
        let fixture = tokio::time::timeout(super::STARTUP_BUDGET, fixture)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        fixture.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn cancelled_join_task_is_not_reported_as_a_panic() {
        let task = tokio::spawn(std::future::pending::<()>());
        task.abort();
        let error = join_error(task.await.expect_err("task was cancelled"));
        assert_eq!(error.cause(), Some("daemon join task cancelled"));
    }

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
        assert_eq!(JoinGuard::new(thread).join(), Err(expected));
        assert!(finished.load(Ordering::SeqCst));
    }

    #[test]
    fn join_returns_the_thread_result() {
        let thread = std::thread::spawn(|| Ok(()));
        assert_eq!(JoinGuard::new(thread).join(), Ok(()));
    }

    #[test]
    fn a_panicked_thread_becomes_a_runtime_error() {
        let thread = std::thread::spawn(|| -> Result<(), RuntimeError> {
            panic!("daemon thread failed");
        });
        let error = JoinGuard::new(thread).join().expect_err("thread panicked");
        assert_eq!(error.code(), crate::constants::CODE_SERVE_FAILED);
        assert_eq!(error.cause(), Some("daemon thread panicked"));
    }
}
