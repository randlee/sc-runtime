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
//! returns [`sc_error::Error`] when `run` fails or the thread panics.

use crate::constants::{EXITED_BEFORE_READY, HANG_GUARD, HEALTH, JOIN_PANIC};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use sc_transport::{Client, Endpoint};
use tokio::sync::oneshot;
use tokio_util::sync::{CancellationToken, DropGuard};
use utoipa_axum::router::OpenApiRouter;

use crate::Ready;
use crate::builder::DaemonBuilder;
use crate::error::RuntimeError;
use crate::shutdown::RunControl;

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
    ) -> Result<Self, sc_error::Error>
    where
        S: Clone + Send + Sync + 'static,
        FStores: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<S, sc_error::Error>> + Send + 'static,
        FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
        FCleanup: FnOnce() -> Cleanup + Send + 'static,
        Cleanup: Future<Output = ()> + Send + 'static,
    {
        let temp = match tempfile::tempdir() {
            Ok(temp) => temp,
            Err(error) => {
                drop(builder);
                cleanup().await;
                return Err(crate::codes::instance_failed().with_source(error));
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
    pub async fn shutdown(mut self) -> Result<(), sc_error::Error> {
        self.running.stop_and_join().await
    }
}

async fn spawn<S, FStores, Fut, FRoutes, FCleanup, Cleanup>(
    builder: DaemonBuilder<Ready, S, FStores, FRoutes>,
    temp: tempfile::TempDir,
    cleanup: FCleanup,
    #[cfg(test)] gate: Option<StartupGate>,
) -> Result<DaemonFixture, sc_error::Error>
where
    S: Clone + Send + Sync + 'static,
    FStores: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<S, sc_error::Error>> + Send + 'static,
    FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
    FCleanup: FnOnce() -> Cleanup + Send + 'static,
    Cleanup: Future<Output = ()> + Send + 'static,
{
    let root = temp.path().to_path_buf();
    let (serving_tx, serving_rx) = oneshot::channel();
    let shutdown = CancellationToken::new();
    let stop = shutdown.clone();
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
            stop,
            serving_tx,
            cleanup,
            #[cfg(test)]
            bound_gate,
        );
        runtime.block_on(future) // allow: NFR-RUN-0002 fixture thread
    });
    let mut owner = Running {
        shutdown: Some(shutdown.drop_guard()),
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
    serving_rx: oneshot::Receiver<Endpoint>,
    #[cfg(test)] probe: Option<oneshot::Sender<()>>,
) -> Result<(Endpoint, Client), sc_error::Error> {
    let serving = tokio::time::timeout(HANG_GUARD, serving_rx).await;
    let exited_before_ready = matches!(serving, Ok(Err(_)));
    let ready = async {
        let endpoint = serving
            .map_err(|_| {
                crate::codes::serve_failed(format!(
                    "daemon did not become ready within {HANG_GUARD:?}"
                ))
            })?
            .map_err(|_| crate::codes::serve_failed(EXITED_BEFORE_READY))?;
        let client = Client::new_with_test_timeouts(endpoint.clone(), HANG_GUARD, HANG_GUARD)
            .map_err(RuntimeError::serve_failed_error)?;
        let health = client.get::<serde::de::IgnoredAny>(HEALTH);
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
        health.await.map_err(RuntimeError::serve_failed_error)?;
        Ok((endpoint, client))
    }
    .await;
    if ready.is_err() {
        let joined = owner.stop_and_join().await;
        if exited_before_ready {
            joined?;
        }
    }
    ready
}

/// Owns shutdown and thread joining during startup and fixture use.
struct Running {
    shutdown: Option<DropGuard>,
    thread: Option<JoinGuard>,
}

impl Running {
    async fn stop_and_join(&mut self) -> Result<(), sc_error::Error> {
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
    thread: Option<JoinHandle<Result<(), sc_error::Error>>>,
}

impl JoinGuard {
    fn new(thread: JoinHandle<Result<(), sc_error::Error>>) -> Self {
        Self {
            thread: Some(thread),
        }
    }

    /// Joins the thread without detaching it.
    fn join(mut self) -> Result<(), sc_error::Error> {
        let Some(thread) = self.thread.take() else {
            return Ok(());
        };
        thread
            .join()
            .map_err(|_| crate::codes::serve_failed(JOIN_PANIC))?
    }
}

impl Drop for JoinGuard {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn join_async(guard: JoinGuard) -> Result<(), sc_error::Error> {
    // Construct before queuing: cancellation of a queued blocking task must
    // drop the owner, which physically joins rather than detaching its thread.
    tokio::task::spawn_blocking(move || guard.join())
        .await
        .map_err(join_failure)?
}

fn join_failure(error: tokio::task::JoinError) -> sc_error::Error {
    let detail = if error.is_panic() {
        JOIN_PANIC.to_owned()
    } else {
        error.to_string()
    };
    crate::codes::serve_failed(detail).with_source(error)
}

async fn run_until_stopped<S, FStores, Fut, FRoutes, FCleanup, Cleanup>(
    builder: DaemonBuilder<Ready, S, FStores, FRoutes>,
    shutdown: CancellationToken,
    serving_tx: oneshot::Sender<Endpoint>,
    cleanup: FCleanup,
    #[cfg(test)] gate: Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>,
) -> Result<(), sc_error::Error>
where
    S: Clone + Send + Sync + 'static,
    FStores: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<S, sc_error::Error>> + Send + 'static,
    FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
    FCleanup: FnOnce() -> Cleanup + Send + 'static,
    Cleanup: Future<Output = ()> + Send + 'static,
{
    let control = RunControl::detached();
    #[cfg(test)]
    let (control, bound) = {
        let mut control = control;
        let bound = gate.map(|(bound, release)| {
            control.bound_gate = Some(release);
            bound
        });
        (control, bound)
    };
    builder
        .shutdown_on(shutdown)
        .with_control(control)
        .run_with_cleanup_and_bound(
            move |endpoint| {
                let _ = serving_tx.send(endpoint);
                #[cfg(test)]
                if let Some(bound) = bound {
                    let _ = bound.send(());
                }
            },
            cleanup,
        )
        .await
}

#[cfg(test)]
mod join_tests {
    use super::{JoinGuard, RuntimeError, join_failure};
    use std::error::Error as _;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[tokio::test]
    async fn fixture_preserves_a_store_error_when_readiness_closes() {
        let temp = tempfile::tempdir().unwrap();
        let app = sc_transport::AppName::new("fixture-store-error").unwrap();
        let config = crate::DaemonConfig {
            endpoint_flag: Some("tcp:127.0.0.1:0".into()),
            ..crate::DaemonConfig::default()
        };
        let expected = crate::tests::store_errors::make(
            crate::tests::store_errors::OPEN,
            "open failed",
            "retry",
            None,
        );
        let error = expected.clone();
        let builder = crate::Daemon::builder(&app, &config)
            .stores(move || async { Err(error) })
            .routes(|()| utoipa_axum::router::OpenApiRouter::new())
            .with_instance_root(temp.path().to_path_buf());
        let failure = super::DaemonFixture::start_with(builder, || async {})
            .await
            .err()
            .expect("failed startup returns an error");
        assert_eq!(failure.code(), crate::codes::STORES_FAILED);
        assert_eq!(
            failure
                .source()
                .unwrap()
                .downcast_ref::<sc_error::Error>()
                .unwrap()
                .to_json(),
            expected.to_json()
        );
    }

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
        tokio::time::timeout(super::HANG_GUARD, observed)
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(super::HANG_GUARD, probing)
            .await
            .unwrap()
            .unwrap();
        assert!(
            !fixture.is_finished(),
            "fixture completed before the listener served"
        );
        release.send(()).unwrap();
        let fixture = tokio::time::timeout(super::HANG_GUARD, fixture)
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
        let join_error = task.await.expect_err("task was cancelled");
        let expected = join_error.to_string();
        let error = join_failure(join_error);
        assert_eq!(error.source().unwrap().to_string(), expected);
        assert!(
            error
                .source()
                .unwrap()
                .downcast_ref::<tokio::task::JoinError>()
                .unwrap()
                .is_cancelled()
        );
    }

    #[test]
    fn join_preserves_the_actual_thread_error_after_physical_completion() {
        let error = crate::codes::serve_failed("joined worker's primary error");
        let expected = error.clone();
        let finished = Arc::new(AtomicBool::new(false));
        let observed = finished.clone();
        let thread = std::thread::spawn(move || {
            observed.store(true, Ordering::SeqCst);
            Err(error)
        });
        assert_eq!(
            JoinGuard::new(thread).join().unwrap_err().to_json(),
            expected.to_json()
        );
        assert!(finished.load(Ordering::SeqCst));
    }

    #[test]
    fn join_returns_the_thread_result() {
        let thread = std::thread::spawn(|| Ok(()));
        JoinGuard::new(thread).join().unwrap();
    }

    #[test]
    fn a_panicked_thread_becomes_a_runtime_error() {
        let thread = std::thread::spawn(|| -> Result<(), sc_error::Error> {
            panic!("daemon thread failed");
        });
        let error = JoinGuard::new(thread).join().expect_err("thread panicked");
        assert_eq!(error.code().wire(), crate::codes::SERVE_FAILED.wire());
        assert_eq!(
            RuntimeError::of(&error),
            Some(RuntimeError::ServeFailed {
                detail: "daemon task panicked"
            })
        );
    }
}
