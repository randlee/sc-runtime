//! Consuming builder. `run` is implemented only after `stores` and `routes`.

use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sc_command::observability::{NoopCanonicalLog, SharedCanonicalLog};

use rmcp::transport::streamable_http_server::StreamableHttpService;
use sc_transport::{AppName, Endpoint};
use utoipa_axum::router::OpenApiRouter;

use crate::config::DaemonConfig;
use crate::error::{RuntimeError, TransportStep};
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
/// # Ok::<(), sc_transport::TransportError>(())
/// ```
#[derive(Debug)]
pub struct Daemon {
    _private: (),
}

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
    mount: Option<Mount<S>>,
    control: RunControl,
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
            control: RunControl::production(),
            logger: Arc::new(NoopCanonicalLog::named_or_default("sc-runtime")),
            _phase: PhantomData,
        }
    }
}

impl<Phase, S, StoresFn, RoutesFn> DaemonBuilder<Phase, S, StoresFn, RoutesFn> {
    /// Replaces the canonical logger without changing the builder state.
    ///
    /// Logging is optional and best effort. The application owns the logger's
    /// construction, flushing and shutdown; a legacy builder uses `sc-runtime`.
    #[must_use]
    pub fn logger(mut self, logger: SharedCanonicalLog) -> Self {
        self.logger = logger;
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
    /// The closure runs once, after the instance lock is held and before
    /// routes, MCP, or bind. Its error must be [`crate::RuntimeErrorKind::StoresFailed`].
    #[must_use]
    pub fn stores<S, F, Fut>(self, stores: F) -> DaemonBuilder<NeedRoutes, S, F>
    where
        S: Clone + Send + Sync + 'static,
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<S, RuntimeError>> + Send + 'static,
    {
        DaemonBuilder {
            app: self.app,
            config: self.config,
            stores,
            routes: (),
            mount: None,
            control: self.control,
            logger: self.logger,
            _phase: PhantomData,
        }
    }
}

impl<S, FStores, Fut> DaemonBuilder<NeedRoutes, S, FStores>
where
    S: Clone + Send + Sync + 'static,
    FStores: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<S, RuntimeError>> + Send + 'static,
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
        DaemonBuilder {
            app: self.app,
            config: self.config,
            stores: self.stores,
            routes,
            mount: None,
            control: self.control,
            logger: self.logger,
            _phase: PhantomData,
        }
    }
}

impl<S, FStores, Fut, FRoutes> DaemonBuilder<Ready, S, FStores, FRoutes>
where
    S: Clone + Send + Sync + 'static,
    FStores: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<S, RuntimeError>> + Send + 'static,
    FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
{
    /// Stores the closure that returns an rmcp [`StreamableHttpService`].
    ///
    /// The service is mounted at `/mcp` as given. This crate does not wrap it
    /// and does not add session state.
    #[must_use]
    pub fn mcp<Svc, Mgr, FMcp>(mut self, mcp: FMcp) -> Self
    where
        Svc: rmcp::ServerHandler + Send + 'static,
        Mgr: rmcp::transport::streamable_http_server::SessionManager,
        FMcp: FnOnce(S) -> StreamableHttpService<Svc, Mgr> + Send + 'static,
    {
        self.mount = Some(Box::new(move |router, stores| {
            router::with_mcp(router, mcp(stores))
        }));
        self
    }

    /// Assembles the production router without the lock, signals or a listener.
    ///
    /// Runs the same assembly and layers as [`run`](Self::run). The returned
    /// sender keeps the drain channel open; dropping it ends the router's drain
    /// wait, so the harness owns it for the router's lifetime.
    #[cfg(feature = "testing")]
    pub(crate) async fn assemble_in_process(
        self,
    ) -> Result<(axum::Router, tokio::sync::watch::Sender<bool>), RuntimeError> {
        let DaemonBuilder {
            stores,
            routes,
            mount,
            logger,
            ..
        } = self;
        let mut retained = None;
        let router = assemble(stores, routes, mount, &mut retained).await?;
        let (drain_tx, drain_rx) = tokio::sync::watch::channel(false);
        let router = with_production_layers(
            router,
            crate::constants::REQUEST_TIMEOUT,
            drain_rx,
            crate::constants::DRAIN_TIMEOUT,
            logger,
        );
        Ok((router, drain_tx))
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
    /// Returns [`RuntimeError`] for lock contention, a stores failure, endpoint
    /// resolution, a reserved-route conflict, bind, or serve. A failed step
    /// does not run later steps. Shutdown on SIGINT or SIGTERM returns `Ok(())`
    /// after the listener is released. This function does not call
    /// `process::exit`.
    ///
    /// ```compile_fail
    /// use sc_runtime::{Daemon, DaemonConfig};
    /// use sc_transport::AppName;
    ///
    /// fn demo() -> Result<(), sc_transport::TransportError> {
    ///     let app = AppName::new("my-app")?;
    ///     let _ = Daemon::builder(&app, &DaemonConfig::default()).run();
    ///     Ok(())
    /// }
    /// ```
    pub async fn run(self) -> Result<(), RuntimeError> {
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
    ) -> Result<(), RuntimeError>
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
    ) -> Result<(), RuntimeError>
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
            mut control,
            logger,
            ..
        } = self;
        control.on_bound = Some(Box::new(on_bound));
        let mut instance = None;
        let mut retained_stores = None;
        let serve_logger = Arc::clone(&logger);
        // The inner future drops unused startup closures before cleanup.
        let retained_instance = &mut instance;
        let stores_for_cleanup = &mut retained_stores;
        let result = async move {
            let root = resolve_root(&app, &config)?;
            let endpoint = resolve_endpoint(&app, &config, &root)?;
            let signals = shutdown::install(control.listen_for_signals).await?;
            *retained_instance = Some(lock::acquire(&root)?);
            let router = assemble(stores, routes, mount, stores_for_cleanup).await?;
            serve(router, &endpoint, &mut control, signals, serve_logger).await
        }
        .await;
        cleanup().await;
        drop(retained_stores);
        drop(instance);
        drop(logger);
        result
    }
}

type Mount<S> = Box<dyn FnOnce(axum::Router, S) -> axum::Router + Send>;

/// Opens stores, builds the project routes, adds the reserved routes and mounts MCP.
///
/// `run` and the in-process test harness share this function, so the router
/// under test is the router production serves. `retained` receives a clone of
/// the stores so the caller can keep them alive until cleanup.
async fn assemble<S, FStores, Fut, FRoutes>(
    stores: FStores,
    routes: FRoutes,
    mount: Option<Mount<S>>,
    retained: &mut Option<S>,
) -> Result<axum::Router, RuntimeError>
where
    S: Clone + Send + Sync + 'static,
    FStores: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<S, RuntimeError>> + Send + 'static,
    FRoutes: FnOnce(S) -> OpenApiRouter + Send + 'static,
{
    let stores = stores().await?;
    *retained = Some(stores.clone());
    let openapi = routes(stores.clone());
    let router = router::with_runtime_routes(openapi, mount.is_some())?;
    Ok(match mount {
        Some(mount) => mount(router, stores),
        None => router,
    })
}

/// Request timeout, request-id stamping and metrics: the layers `serve` adds.
fn with_production_layers(
    router: axum::Router,
    request_limit: std::time::Duration,
    drain_rx: tokio::sync::watch::Receiver<bool>,
    drain: std::time::Duration,
    logger: SharedCanonicalLog,
) -> axum::Router {
    router::with_request_tracking(
        router::with_request_timeout(router, request_limit, drain_rx, drain),
        router::RequestMetrics::new(),
        logger,
    )
}

async fn serve(
    router: axum::Router,
    endpoint: &Endpoint,
    control: &mut RunControl,
    signals: Option<shutdown::Signals>,
    logger: SharedCanonicalLog,
) -> Result<(), RuntimeError> {
    let bind_error = |err| RuntimeError::from_transport(TransportStep::Bind, err);
    let listener = sc_transport::bind(endpoint).await.map_err(bind_error)?;
    let bound = listener.local_endpoint().map_err(bind_error)?;
    if let Some(on_bound) = control.on_bound.take() {
        on_bound(bound);
    }
    #[cfg(test)]
    if let Some(gate) = control.bound_gate.take() {
        let _ = gate.await;
    }
    let drain = control.drain;
    let cancel = control.shutdown.take();
    let (drain_tx, drain_rx) = tokio::sync::watch::channel(false);
    let (request_limit, serve_bound) = deadline_limits(control);
    let router = with_production_layers(router, request_limit, drain_rx.clone(), drain, logger);
    #[cfg(test)]
    let router = if let Some(control) = control.drain_test.take() {
        router.layer(axum::Extension(control))
    } else {
        router
    };
    let mut graceful_shutdown = drain_rx;
    let served =
        axum::serve(listener, router.into_make_service()).with_graceful_shutdown(async move {
            let _ = graceful_shutdown.wait_for(|draining| *draining).await;
        });
    let mut served = Box::pin(served.into_future());

    let early = tokio::select! {
        result = &mut served => Some(result),
        () = shutdown::wait(signals, cancel) => None,
    };
    if let Some(result) = early {
        drop(served);
        return result.map_err(RuntimeError::serve_failed_io);
    }

    let _ = drain_tx.send(true);
    let waited = tokio::time::timeout(serve_bound, &mut served).await.ok();
    drop(served);
    backstop_outcome(waited, serve_bound)
}

fn backstop_outcome(
    waited: Option<std::io::Result<()>>,
    bound: std::time::Duration,
) -> Result<(), RuntimeError> {
    match waited {
        Some(result) => result.map_err(RuntimeError::serve_failed_io),
        None => Err(RuntimeError::serve_failed(format!(
            "server did not finish within {bound:?} after shutdown"
        ))),
    }
}

/// Keep real-time fallback guards out of tests that explicitly signal expiry.
fn deadline_limits(control: &RunControl) -> (std::time::Duration, std::time::Duration) {
    #[cfg(test)]
    if control.drain_test.is_some() {
        return (crate::constants::HANG_GUARD, crate::constants::HANG_GUARD);
    }
    (
        crate::constants::REQUEST_TIMEOUT,
        control
            .drain
            .saturating_add(crate::constants::DRAIN_BACKSTOP),
    )
}

fn resolve_root(app: &AppName, config: &DaemonConfig) -> Result<PathBuf, RuntimeError> {
    if let Some(root) = &config.transport.instance_root {
        return Ok(root.clone());
    }
    sc_transport::instance_root(app)
        .map_err(|err| RuntimeError::from_transport(TransportStep::Instance, err))
}

fn resolve_endpoint(
    app: &AppName,
    config: &DaemonConfig,
    root: &Path,
) -> Result<Endpoint, RuntimeError> {
    let mut transport = config.transport.clone();
    transport.instance_root = Some(root.to_path_buf());
    let flag = config.endpoint_flag.as_ref().map(std::ffi::OsString::from);
    sc_transport::resolve_endpoint_from_env(app, flag.as_deref(), &transport)
        .map_err(|err| RuntimeError::from_transport(TransportStep::Endpoint, err))
}

#[cfg(test)]
mod backstop_tests {
    #[test]
    fn backstop_elapsed_is_serve_failed() {
        let error = super::backstop_outcome(None, std::time::Duration::from_secs(1)).unwrap_err();
        assert_eq!(error.code(), crate::constants::CODE_SERVE_FAILED);
    }
}
