//! Consuming builder. `run` is implemented only after `stores` and `routes`.

use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sc_command::observability::{NoopCanonicalLog, SharedCanonicalLog};

use rmcp::transport::streamable_http_server::StreamableHttpService;
use sc_transport::{AppName, Endpoint};
use tokio_util::sync::CancellationToken;
use utoipa_axum::router::OpenApiRouter;

use crate::config::DaemonConfig;
use crate::error::RuntimeError;
use crate::lock;
use crate::router;
use crate::shutdown::{self, RunControl};

/// Typestate before [`DaemonBuilder::stores`]. Not part of the facade.
#[doc(hidden)]
#[non_exhaustive]
pub struct NeedStores {
    _private: (),
}

/// Typestate before [`DaemonBuilder::routes`]. Not part of the facade.
#[doc(hidden)]
#[non_exhaustive]
pub struct NeedRoutes {
    _private: (),
}

/// Typestate after `routes`, when `mcp` and `run` are available. Not part of the facade.
#[doc(hidden)]
#[non_exhaustive]
pub struct Ready {
    _private: (),
}

/// Entry type. The only public function is [`Daemon::builder`].
///
/// # Examples
///
/// ```
/// use sc_runtime::{Daemon, DaemonConfig};
/// use sc_transport::AppName;
///
/// let app = AppName::new("my-app")?;
/// let _builder = Daemon::builder(&app, &DaemonConfig::default());
/// # Ok::<(), sc_error::Error>(())
/// ```
#[derive(Debug)]
pub struct Daemon {
    _private: (),
}

type McpMount<S> = Box<dyn FnOnce(axum::Router, S, CancellationToken) -> axum::Router + Send>;

/// Consuming builder for one daemon.
///
/// Call [`stores`](DaemonBuilder::stores), then [`routes`](DaemonBuilder::routes),
/// then optionally [`mcp`](DaemonBuilder::mcp), then [`run`](DaemonBuilder::run).
/// `run` is not available before `stores` and `routes`.
pub struct DaemonBuilder<Phase, S = (), StoresFn = (), RoutesFn = ()> {
    app: AppName,
    config: DaemonConfig,
    stores: StoresFn,
    routes: RoutesFn,
    /// Erased inside `mcp` so the public builder does not grow a public trait.
    mount: Option<McpMount<S>>,
    doctors: Option<sc_command::Doctors>,
    session_probe: Option<Arc<dyn crate::doctor::SessionProbe>>,
    control: RunControl,
    shutdown: CancellationToken,
    pub(crate) logger: SharedCanonicalLog,
    _phase: PhantomData<fn() -> (Phase, S)>,
}

impl<P, S, F, R> std::fmt::Debug for DaemonBuilder<P, S, F, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaemonBuilder")
            .field("service", self.logger.service_name())
            .finish_non_exhaustive()
    }
}

impl Daemon {
    /// Starts assembly with an application name and configuration the caller loaded.
    ///
    /// `app` is [`sc_transport::AppName`]. This crate does not construct or
    /// re-export that type. `config` is borrowed and cloned.
    #[must_use]
    pub fn builder(app: &AppName, config: &DaemonConfig) -> DaemonBuilder<NeedStores> {
        DaemonBuilder {
            app: app.clone(),
            config: config.clone(),
            stores: (),
            routes: (),
            mount: None,
            doctors: None,
            session_probe: None,
            control: RunControl::production(),
            shutdown: CancellationToken::new(),
            logger: Arc::new(NoopCanonicalLog::named_or_default("sc-runtime")),
            _phase: PhantomData,
        }
    }
}

impl<Phase, S, StoresFn, RoutesFn> DaemonBuilder<Phase, S, StoresFn, RoutesFn> {
    fn transition<Next, NextS, NextStoresFn, NextRoutesFn>(
        self,
        map: impl FnOnce(StoresFn, RoutesFn) -> (NextStoresFn, NextRoutesFn),
    ) -> DaemonBuilder<Next, NextS, NextStoresFn, NextRoutesFn> {
        let (stores, routes) = map(self.stores, self.routes);
        DaemonBuilder {
            app: self.app,
            config: self.config,
            stores,
            routes,
            mount: None,
            doctors: self.doctors,
            session_probe: self.session_probe,
            control: self.control,
            shutdown: self.shutdown,
            logger: self.logger,
            _phase: PhantomData,
        }
    }

    /// Replaces the canonical logger without changing the builder state.
    ///
    /// Logging is optional and best effort. The application owns the logger's
    /// construction, flushing and shutdown; a legacy builder uses `sc-runtime`.
    #[must_use]
    pub fn logger(mut self, logger: SharedCanonicalLog) -> Self {
        self.logger = logger;
        self
    }

    /// Registers HTTP and MCP checks in the application's shared doctor registry.
    ///
    /// Pass the same registry used by `Doctors::add_to`. Checks are registered
    /// during startup. Omitting this setter leaves doctor registration disabled.
    #[must_use]
    pub fn doctors(mut self, doctors: sc_command::Doctors) -> Self {
        self.doctors = Some(doctors);
        self
    }

    /// Stops `run` when `token` is cancelled. A second call replaces the first token.
    ///
    /// Available in every builder state. Cancellation during startup is retained
    /// until binding completes, then shutdown begins and drains accepted requests.
    #[must_use]
    pub fn shutdown_on(mut self, token: CancellationToken) -> Self {
        self.shutdown = token;
        self
    }

    #[cfg(feature = "test-util")]
    pub(crate) fn with_instance_root(mut self, root: PathBuf) -> Self {
        self.config.transport.instance_root = Some(root);
        self
    }

    #[cfg(feature = "test-util")]
    pub(crate) fn with_control(mut self, control: RunControl) -> Self {
        self.control = control;
        self
    }
}

impl DaemonBuilder<NeedStores> {
    /// Stores the closure that opens the project's stores.
    ///
    /// The closure runs at most once, after the instance lock is held and before
    /// routes, MCP, or bind. Its shared error becomes the source of
    /// [`crate::codes::STORES_FAILED`].
    #[must_use]
    pub fn stores<S, F, Fut>(self, stores: F) -> DaemonBuilder<NeedRoutes, S, F>
    where
        S: Clone + Send + Sync + 'static,
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<S, sc_error::Error>> + Send + 'static,
    {
        self.transition(|_, _| (stores, ()))
    }
}

impl<S, FStores, Fut> DaemonBuilder<NeedRoutes, S, FStores>
where
    S: Clone + Send + Sync + 'static,
    FStores: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<S, sc_error::Error>> + Send + 'static,
{
    /// Stores the closure that returns the project's [`OpenApiRouter`].
    ///
    /// The router is mounted as given. Apply Axum state inside the closure
    /// with `OpenApiRouter::with_state` so the value returned here is
    /// `OpenApiRouter<()>`.
    #[must_use]
    pub fn routes<FRoutes>(self, routes: FRoutes) -> DaemonBuilder<Ready, S, FStores, FRoutes>
    where
        FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
    {
        self.transition(|stores, _| (stores, routes))
    }
}

impl<S, FStores, Fut, FRoutes> DaemonBuilder<Ready, S, FStores, FRoutes>
where
    S: Clone + Send + Sync + 'static,
    FStores: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<S, sc_error::Error>> + Send + 'static,
    FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
{
    /// Verify observed MCP sessions against their manager on each doctor check.
    ///
    /// Pass a clone of the same `Arc` used in [StreamableHttpService::new].
    /// Without it the doctor can only observe HTTP opens, deletes and missing sessions.
    #[must_use]
    pub fn mcp_sessions<M: rmcp::transport::streamable_http_server::SessionManager>(
        mut self,
        manager: Arc<M>,
    ) -> Self {
        self.session_probe = Some(manager);
        self
    }

    /// Stores the closure that returns an rmcp [`StreamableHttpService`].
    ///
    /// The service is mounted at `/mcp` with a child of the drain token. A configured
    /// `allowed_hosts` disables rmcp's check so the router alone decides admission.
    /// This crate adds no wrapper or session state.
    #[must_use]
    pub fn mcp<Svc, Mgr, FMcp>(mut self, mcp: FMcp) -> Self
    where
        Svc: rmcp::ServerHandler + Send + 'static,
        Mgr: rmcp::transport::streamable_http_server::SessionManager,
        FMcp: FnOnce(S) -> StreamableHttpService<Svc, Mgr> + Send + 'static,
    {
        let configured_hosts = !self.config.allowed_hosts.is_empty();
        self.mount = Some(Box::new(move |router, stores, drain| {
            router::with_mcp(router, mcp(stores), drain, configured_hosts)
        }));
        self
    }

    /// Locks, opens stores, mounts routes and optional MCP, binds one listener, and serves.
    ///
    /// `run` is available only after [`stores`](DaemonBuilder::stores) and
    /// [`routes`](DaemonBuilder::routes). [`mcp`](DaemonBuilder::mcp) is optional
    /// on that ready state.
    ///
    /// Endpoint text is resolved before the lock so an invalid endpoint does
    /// not open stores. Signal listeners are registered, and on Windows Ctrl-C and Ctrl-Break
    /// are polled, before the lock and before bind. The order after a valid
    /// endpoint is signals, lock, stores, routes, optional MCP, then bind.
    /// Shutdown stops accepting, waits up to the drain bound for in-flight
    /// requests, then releases the listener and the instance lock.
    ///
    /// # Errors
    ///
    /// Returns [`sc_error::Error`] for lock contention, a stores failure, endpoint
    /// resolution, a reserved-route conflict, bind, or serve. A failed step
    /// does not run later steps. Shutdown on SIGINT or SIGTERM returns `Ok(())`
    /// after the listener is released. This function does not call
    /// `process::exit`.
    ///
    /// ```compile_fail
    /// use sc_runtime::{Daemon, DaemonConfig};
    /// use sc_transport::AppName;
    ///
    /// fn demo() -> Result<(), sc_error::Error> {
    ///     let app = AppName::new("my-app")?;
    ///     let _ = Daemon::builder(&app, &DaemonConfig::default()).run();
    ///     Ok(())
    /// }
    /// ```
    pub async fn run(self) -> Result<(), sc_error::Error> {
        self.run_with_cleanup(|| async {}).await
    }

    /// Runs the daemon, then awaits application cleanup while retaining its instance lock.
    ///
    /// Cleanup runs once after serving stops, including on startup errors. The
    /// unused stores closure is dropped before cleanup on errors preceding
    /// stores, so a receiver may safely await ownership sent by that closure.
    /// Successful stores, the runtime logger, and any acquired instance lock
    /// remain owned until cleanup finishes. This does not change startup order
    /// or introduce a dependency on application
    /// background tasks. The application owns cleanup and logger shutdown.
    ///
    /// Await this future to completion: dropping it cannot await cleanup, and
    /// dropping or panicking inside cleanup releases the instance lock normally.
    ///
    /// # Errors
    ///
    /// Returns the same startup and serving errors as [`Self::run`], after
    /// cleanup. Cleanup returns no runtime error; applications may retain their
    /// own cleanup result separately without replacing the primary error.
    pub async fn run_with_cleanup<FCleanup, Cleanup>(
        self,
        cleanup: FCleanup,
    ) -> Result<(), sc_error::Error>
    where
        FCleanup: FnOnce() -> Cleanup,
        Cleanup: Future<Output = ()>,
    {
        self.run_with_cleanup_and_bound(|_| {}, cleanup).await
    }

    /// Reports the actual owned endpoint after binding, then runs with application cleanup.
    ///
    /// `on_bound` runs once after successful binding while the same listener
    /// remains owned. It reports binding, not health readiness, and must return
    /// promptly. Handle a dropped receipt receiver without panicking. No callback
    /// is made on a pre-bind failure. Startup order and cleanup ownership are the
    /// same as [`Self::run_with_cleanup`]; await the returned future to completion.
    ///
    /// # Errors
    /// Returns the same startup and serving error after cleanup completes.
    pub async fn run_with_cleanup_and_bound<FBound, FCleanup, Cleanup>(
        self,
        on_bound: FBound,
        cleanup: FCleanup,
    ) -> Result<(), sc_error::Error>
    where
        FBound: FnOnce(Endpoint) + Send + 'static,
        FCleanup: FnOnce() -> Cleanup,
        Cleanup: Future<Output = ()>,
    {
        let DaemonBuilder {
            app,
            config,
            stores,
            routes,
            mount,
            doctors,
            session_probe,
            mut control,
            shutdown,
            logger,
            ..
        } = self;
        control.on_bound = Some(Box::new(on_bound));
        let checks = doctors.map(|registry| crate::doctor::register(registry, session_probe));
        let mut instance = None;
        let mut retained_stores = None;
        let serve_logger = Arc::clone(&logger);
        // The inner future drops unused startup closures before cleanup.
        let retained_instance = &mut instance;
        let stores_for_cleanup = &mut retained_stores;
        let result = async move {
            let allowed_hosts = config.validate()?;
            let root = resolve_root(&app, &config)?;
            let endpoint = resolve_endpoint(&app, &config, &root)?;
            let signals = shutdown::install(control.listen_for_signals).await?;
            let drain = shutdown.child_token();
            let signal = shutdown::wait(signals, shutdown.clone());
            #[cfg(test)]
            let signal = tests::controlled_signal(signal, control.signal_test.take());
            let stopping = cancel_on_stop(shutdown, signal);
            tokio::pin!(stopping);
            let (router, listener) = async {
                *retained_instance = Some(lock::acquire(&root)?);
                let stores = stores()
                    .await
                    .map_err(|error| crate::codes::stores_failed().with_source(error))?;
                *stores_for_cleanup = Some(stores.clone());
                let router =
                    router::with_runtime_routes(routes(stores.clone()), mount.is_some(), &drain)?;
                let router = mount_routes(router, stores, mount, drain.clone(), checks.as_ref());
                let router = config
                    .ui_dir
                    .iter()
                    .fold(router, |router, dir| router::with_ui(router, dir));
                let listener = sc_transport::bind(&endpoint)
                    .await
                    .map_err(|err| crate::codes::bind_failed().with_source(err))?;
                Ok::<_, sc_error::Error>((router, listener))
            }
            .await?;
            // Keep early signals pending until bind (REQ-RT-0005/REQ-RT-0009).
            // Cancelling startup here would drop stores before application cleanup.
            let _serving = checks.as_ref().map(|checks| checks.0.serving());
            serve(
                router,
                listener,
                &mut control,
                stopping,
                serve_logger,
                drain,
                allowed_hosts,
            )
            .await
        }
        .await;
        cleanup().await;
        drop(retained_stores);
        drop(instance);
        drop(logger);
        result
    }
}

fn mount_routes<S>(
    router: axum::Router,
    stores: S,
    mount: Option<McpMount<S>>,
    drain: CancellationToken,
    checks: Option<&(crate::doctor::HttpCheck, crate::doctor::McpCheck)>,
) -> axum::Router {
    let Some(mount) = mount else {
        return router;
    };
    let router = mount(router, stores, drain);
    match checks {
        Some(checks) => router::with_mcp_doctor(router, checks.1.clone()),
        None => router,
    }
}

async fn cancel_on_stop(token: CancellationToken, stop: impl Future<Output = ()>) {
    stop.await;
    token.cancel();
}

async fn serve(
    router: axum::Router,
    listener: sc_transport::Listener,
    control: &mut RunControl,
    stopping: impl Future<Output = ()>,
    logger: SharedCanonicalLog,
    drain_token: CancellationToken,
    mut allowed_hosts: Vec<axum::http::uri::Authority>,
) -> Result<(), sc_error::Error> {
    let bind_error = |err| crate::codes::bind_failed().with_source(err);
    let bound = listener.local_endpoint().map_err(bind_error)?;
    allowed_hosts.retain(|_| matches!(bound, Endpoint::Tcp(_)));
    if let Some(on_bound) = control.on_bound.take() {
        on_bound(bound);
    }
    #[cfg(test)]
    if let Some(gate) = control.bound_gate.take() {
        let _ = gate.await;
    }
    let drain = crate::constants::DRAIN_TIMEOUT;
    let metrics = router::RequestMetrics::default();
    let (request_limit, serve_bound) = deadline_limits(control);
    let router = router::with_request_timeout(router, request_limit, drain_token.clone(), drain);
    let router = router::with_host_check(router, allowed_hosts);
    let router = router::with_request_tracking(router, metrics, logger);
    #[cfg(test)]
    let router = if let Some(control) = control.drain_test.take() {
        router.layer(axum::Extension(control))
    } else {
        router
    };
    let served = axum::serve(listener, router.into_make_service())
        .with_graceful_shutdown(drain_token.clone().cancelled_owned());
    let mut served = Box::pin(served.into_future());

    let early = tokio::select! {
        result = &mut served => Some(result),
        () = stopping => None,
    };
    if let Some(result) = early {
        return result.map_err(RuntimeError::serve_failed_io);
    }

    drain_token.cancel();
    let waited = tokio::time::timeout(serve_bound, &mut served).await.ok();
    backstop_outcome(waited, serve_bound)
}

fn backstop_outcome(
    waited: Option<std::io::Result<()>>,
    bound: std::time::Duration,
) -> Result<(), sc_error::Error> {
    match waited {
        Some(result) => result.map_err(RuntimeError::serve_failed_io),
        None => Err(crate::codes::serve_failed(format!(
            "server did not finish within {bound:?} after shutdown"
        ))),
    }
}

/// Keep real-time fallback guards out of tests that explicitly signal expiry.
fn deadline_limits(_control: &RunControl) -> (std::time::Duration, std::time::Duration) {
    #[cfg(test)]
    if _control.drain_test.is_some() {
        return (crate::constants::HANG_GUARD, crate::constants::HANG_GUARD);
    }
    (
        sc_transport::HANDLER_TIMEOUT,
        crate::constants::DRAIN_TIMEOUT.saturating_add(crate::constants::DRAIN_BACKSTOP),
    )
}

fn resolve_root(app: &AppName, config: &DaemonConfig) -> Result<PathBuf, sc_error::Error> {
    if let Some(root) = &config.transport.instance_root {
        return Ok(root.clone());
    }
    sc_transport::instance_root(app).map_err(|err| crate::codes::instance_failed().with_source(err))
}

fn resolve_endpoint(
    app: &AppName,
    config: &DaemonConfig,
    root: &Path,
) -> Result<Endpoint, sc_error::Error> {
    let mut transport = config.transport.clone();
    transport.instance_root = Some(root.to_path_buf());
    let flag = config.endpoint_flag.as_ref().map(std::ffi::OsString::from);
    sc_transport::resolve_endpoint_from_env(app, flag.as_deref(), &transport)
        .map_err(|err| crate::codes::endpoint_failed().with_source(err))
}

#[cfg(test)]
mod tests {
    pub(super) async fn controlled_signal(
        signal: impl Future<Output = ()>,
        injected: Option<tokio::sync::oneshot::Receiver<()>>,
    ) {
        if let Some(injected) = injected {
            injected.await.expect("controlled signal delivered");
        } else {
            signal.await;
        }
    }

    use super::{AppName, CancellationToken, Daemon, DaemonConfig};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use tokio::sync::oneshot;
    use utoipa_axum::router::OpenApiRouter;

    #[tokio::test]
    async fn startup_shutdown_cancels_tasks_spawned_by_mount() {
        let root = tempfile::tempdir().unwrap();
        let mut config = DaemonConfig {
            endpoint_flag: Some("tcp:127.0.0.1:0".into()),
            ..DaemonConfig::default()
        };
        config.transport.instance_root = Some(root.path().to_owned());
        let app = AppName::new("startup-mount-cancel-test").unwrap();
        let shutdown = CancellationToken::new();
        let (entered, mut stores_started) = oneshot::channel();
        let (release, released) = oneshot::channel();
        let (mounted, task) = oneshot::channel();
        let mut builder = Daemon::builder(&app, &config)
            .stores(move || async move {
                entered.send(()).unwrap();
                released.await.unwrap();
                Ok(())
            })
            .routes(|()| OpenApiRouter::new())
            .shutdown_on(shutdown.clone());
        builder.control.listen_for_signals = false;
        builder.mount = Some(Box::new(move |router, (), drain| {
            mounted.send(tokio::spawn(drain.cancelled_owned())).unwrap();
            router
        }));

        let mut run = std::pin::pin!(builder.run());
        assert!(futures_util::poll!(run.as_mut()).is_pending());
        stores_started.try_recv().expect("store setup started");
        shutdown.cancel();
        release.send(()).unwrap();
        tokio::time::timeout(crate::constants::HANG_GUARD, async {
            run.await.expect("daemon shuts down successfully");
            task.await
                .expect("mount ran")
                .await
                .expect("task cancelled");
        })
        .await
        .expect("startup shutdown finishes the mount task");
    }

    #[tokio::test]
    async fn shutdown_during_store_setup_waits_for_bind_and_retains_cleanup_resources() {
        let root = tempfile::tempdir().unwrap();
        let mut config = DaemonConfig {
            endpoint_flag: Some("tcp:127.0.0.1:0".into()),
            ..DaemonConfig::default()
        };
        config.transport.instance_root = Some(root.path().to_owned());
        let app = AppName::new("startup-cancel-test").unwrap();
        let store = Arc::new(());
        let store_lifetime = Arc::downgrade(&store);
        let logger: super::SharedCanonicalLog = Arc::new(
            super::NoopCanonicalLog::named_or_default("startup-cancel-test"),
        );
        let logger_lifetime = Arc::downgrade(&logger);
        let bound = Arc::new(AtomicBool::new(false));
        let bound_receipt = bound.clone();
        let cleanup_count = AtomicUsize::new(0);
        let shutdown = CancellationToken::new();
        let (entered, mut stores_started) = oneshot::channel();
        let (release, released) = oneshot::channel();
        let mut builder = Daemon::builder(&app, &config)
            .logger(logger)
            .stores(move || async move {
                entered.send(()).unwrap();
                released.await.unwrap();
                Ok(store)
            })
            .routes(|_| OpenApiRouter::new())
            .shutdown_on(shutdown.clone());
        builder.control.listen_for_signals = false;
        let mut run = std::pin::pin!(builder.run_with_cleanup_and_bound(
            move |_| assert!(!bound_receipt.swap(true, Ordering::SeqCst)),
            || async {
                assert!(bound.load(Ordering::SeqCst), "bind precedes cleanup");
                assert_eq!(cleanup_count.fetch_add(1, Ordering::SeqCst), 0);
                assert!(
                    store_lifetime.upgrade().is_some(),
                    "stores retained during cleanup"
                );
                assert!(
                    logger_lifetime.upgrade().is_some(),
                    "logger retained during cleanup"
                );
                let error = super::lock::acquire(root.path())
                    .err()
                    .expect("cleanup retains lock");
                assert_eq!(
                    crate::RuntimeError::of(&error),
                    Some(crate::RuntimeError::LockHeld {})
                );
            },
        ));
        assert!(futures_util::poll!(run.as_mut()).is_pending());
        stores_started.try_recv().unwrap();
        shutdown.cancel();
        assert!(futures_util::poll!(run.as_mut()).is_pending());
        assert!(!bound.load(Ordering::SeqCst));
        assert_eq!(cleanup_count.load(Ordering::SeqCst), 0);
        release.send(()).unwrap();
        tokio::time::timeout(crate::constants::HANG_GUARD, run.as_mut())
            .await
            .expect("released startup completes cleanup")
            .unwrap();
        assert_eq!(cleanup_count.load(Ordering::SeqCst), 1);
        assert!(store_lifetime.upgrade().is_none());
        assert!(logger_lifetime.upgrade().is_none());
        super::lock::acquire(root.path()).expect("instance released after cleanup");
    }

    #[tokio::test]
    async fn early_signal_drains_mount_and_cancels_application_token() {
        for before_bind in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let mut config = DaemonConfig {
                endpoint_flag: Some("tcp:127.0.0.1:0".into()),
                ..DaemonConfig::default()
            };
            config.transport.instance_root = Some(root.path().to_owned());
            let app = AppName::new("startup-signal-test").unwrap();
            let shutdown = CancellationToken::new();
            let (signal, signalled) = oneshot::channel();
            let mut signal = Some(signal);
            let (mounted, task) = oneshot::channel();
            let mut builder = Daemon::builder(&app, &config)
                .stores(|| async { Ok(()) })
                .routes(|()| OpenApiRouter::new())
                .shutdown_on(shutdown.clone());
            builder.control.listen_for_signals = false;
            builder.control.signal_test = Some(signalled);
            builder.mount = Some(Box::new(move |router, (), drain| {
                let child = tokio::spawn(drain.child_token().cancelled_owned());
                mounted.send((drain, child)).unwrap();
                router
            }));
            let bound = Arc::new(AtomicBool::new(false));
            let bound_receipt = bound.clone();
            let shutdown_at_bound = shutdown.clone();
            let shutdown_at_cleanup = shutdown.clone();
            if before_bind {
                signal.take().unwrap().send(()).unwrap();
            }
            tokio::time::timeout(crate::constants::HANG_GUARD, async {
                builder
                    .run_with_cleanup_and_bound(
                        move |_| {
                            assert!(
                                !shutdown_at_bound.is_cancelled(),
                                "early signal waits for bind"
                            );
                            assert!(!bound_receipt.swap(true, Ordering::SeqCst));
                            if let Some(signal) = signal {
                                signal.send(()).expect("signal after bind");
                            }
                        },
                        || async {
                            assert!(
                                shutdown_at_cleanup.is_cancelled(),
                                "signal cancels before cleanup"
                            );
                        },
                    )
                    .await
                    .unwrap();
                let (drain, child) = task.await.expect("mount ran");
                child.await.expect("mount task cancelled");
                assert!(drain.is_cancelled());
            })
            .await
            .expect("early signal drains the mount task");
            assert!(bound.load(Ordering::SeqCst));
            assert!(shutdown.is_cancelled());
        }
    }

    #[test]
    fn backstop_elapsed_is_serve_failed() {
        let error = super::backstop_outcome(None, std::time::Duration::from_secs(1)).unwrap_err();
        assert_eq!(error.code().wire(), crate::codes::SERVE_FAILED.wire());
    }
}
