//! Consuming builder. `run` is implemented only after `stores` and `routes`.

use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sc_command::observability::{NoopCanonicalLog, SharedCanonicalLog};

use rmcp::transport::streamable_http_server::StreamableHttpService;
use sc_transport::{AppName, Endpoint, Listener};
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
    mount: Option<Box<dyn FnOnce(axum::Router, S) -> axum::Router + Send>>,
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

    /// Locks, opens stores, mounts routes and optional MCP, binds all configured listeners, and serves.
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

    /// Reports the actual owned endpoints after binding, then runs with application cleanup.
    ///
    /// `on_bound` runs once after every configured listener binds successfully.
    /// It reports binding, not health readiness, and must return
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
        FBound: FnOnce(&[Endpoint]) + Send + 'static,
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
            let endpoints = resolve_endpoints(&app, &config, &root)?;
            let signals = shutdown::install(control.listen_for_signals).await?;
            *retained_instance = Some(lock::acquire(&root)?);
            control.drain = config.limits.drain_timeout;
            let stores = stores().await?;
            *stores_for_cleanup = Some(stores.clone());
            let openapi = routes(stores.clone());
            let router = router::with_runtime_routes(openapi, mount.is_some())?;
            let router = match mount {
                Some(mount) => mount(router, stores),
                None => router,
            };
            serve(
                router,
                &endpoints,
                &mut control,
                signals,
                serve_logger,
                &config,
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

async fn bind_all<L, B, Fut>(
    endpoints: &[Endpoint],
    mut bind: B,
) -> Result<(Vec<L>, Vec<Endpoint>), RuntimeError>
where
    B: FnMut(Endpoint) -> Fut,
    Fut: Future<Output = Result<(L, Endpoint), sc_transport::TransportError>>,
{
    let mut listeners = Vec::with_capacity(endpoints.len());
    let mut bound = Vec::with_capacity(endpoints.len());
    for endpoint in endpoints {
        let (listener, local_endpoint) = bind(endpoint.clone())
            .await
            .map_err(|err| RuntimeError::from_transport(TransportStep::Bind, err))?;
        listeners.push(listener);
        bound.push(local_endpoint);
    }
    Ok((listeners, bound))
}

async fn serve(
    router: axum::Router,
    endpoints: &[Endpoint],
    control: &mut RunControl,
    signals: Option<shutdown::Signals>,
    logger: SharedCanonicalLog,
    config: &DaemonConfig,
) -> Result<(), RuntimeError> {
    let (listeners, bound) = bind_all(endpoints, |endpoint| async move {
        let listener = sc_transport::bind(&endpoint).await?;
        let local_endpoint = listener.local_endpoint()?;
        Ok((listener, local_endpoint))
    })
    .await?;
    if let Some(on_bound) = control.on_bound.take() {
        on_bound(&bound);
    }
    let drain = control.drain;
    let cancel = control.shutdown.take();
    let (drain_tx, drain_rx) = tokio::sync::watch::channel(false);
    let metrics = router::RequestMetrics::new();
    let (request_limit, serve_bound) = deadline_limits(control, &config.limits);
    let router = router::with_request_tracking(
        router::with_request_timeout(router, request_limit, drain_rx.clone(), drain).layer(
            axum::extract::DefaultBodyLimit::max(config.limits.body_limit_bytes),
        ),
        metrics,
        logger,
    );
    #[cfg(test)]
    let router = if let Some(control) = control.drain_test.take() {
        router.layer(axum::Extension(control))
    } else {
        router
    };
    let mut tasks = tokio::task::JoinSet::new();
    for listener in listeners {
        spawn_listener(&mut tasks, listener, router.clone(), drain_rx.clone());
    }
    let mut signal_wait = Box::pin(shutdown::wait(signals, cancel));
    let first_exit = tokio::select! {
        result = tasks.join_next() => Some(result),
        () = &mut signal_wait => None,
    };
    let early_error = first_exit.flatten().and_then(|result| match result {
        Ok(Ok(())) => Some(RuntimeError::serve_failed("listener stopped unexpectedly")),
        other => joined_listener_error(other),
    });
    let _ = drain_tx.send(true);
    let waited = tokio::time::timeout(serve_bound, async {
        let mut first_error = early_error;
        while let Some(result) = tasks.join_next().await {
            if first_error.is_none() {
                first_error = joined_listener_error(result);
            }
        }
        first_error
    })
    .await;
    match waited {
        Ok(Some(error)) => Err(error),
        Ok(None) => Ok(()),
        Err(_) => {
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
            Err(RuntimeError::serve_failed(format!(
                "listeners did not finish within {serve_bound:?} after shutdown"
            )))
        }
    }
}

fn spawn_listener(
    tasks: &mut tokio::task::JoinSet<std::io::Result<()>>,
    listener: Listener,
    router: axum::Router,
    mut drain: tokio::sync::watch::Receiver<bool>,
) {
    tasks.spawn(async move {
        axum::serve(listener, router.into_make_service())
            .with_graceful_shutdown(async move {
                let _ = drain.wait_for(|draining| *draining).await;
            })
            .into_future()
            .await
    });
}

fn joined_listener_error(
    result: Result<std::io::Result<()>, tokio::task::JoinError>,
) -> Option<RuntimeError> {
    match result {
        Ok(Ok(())) => None,
        Ok(Err(error)) => Some(RuntimeError::serve_failed_io(error)),
        Err(error) => Some(RuntimeError::serve_failed(format!(
            "listener task failed: {error}"
        ))),
    }
}

/// Keep real-time fallback guards out of tests that explicitly signal expiry.
fn deadline_limits(
    _control: &RunControl,
    limits: &crate::ServeLimits,
) -> (std::time::Duration, std::time::Duration) {
    #[cfg(test)]
    if _control.drain_test.is_some() {
        return (crate::constants::HANG_GUARD, crate::constants::HANG_GUARD);
    }
    (
        limits.request_timeout,
        limits
            .drain_timeout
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

fn resolve_endpoints(
    app: &AppName,
    config: &DaemonConfig,
    root: &Path,
) -> Result<Vec<Endpoint>, RuntimeError> {
    let mut transport = config.transport.clone();
    transport.instance_root = Some(root.to_path_buf());
    let flags = config.flag_os();
    let flag_refs = flags
        .iter()
        .map(std::ffi::OsString::as_os_str)
        .collect::<Vec<_>>();
    sc_transport::resolve_endpoints_from_env(app, &flag_refs, &transport)
        .map_err(|err| RuntimeError::from_transport(TransportStep::Endpoint, err))
}

#[cfg(test)]
mod deadline_tests {
    #[tokio::test]
    async fn failed_second_bind_drops_first_listener() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        struct ListenerWitness(Arc<AtomicBool>);
        impl Drop for ListenerWitness {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }

        let dropped = Arc::new(AtomicBool::new(false));
        let endpoints = [
            "tcp:127.0.0.1:1".parse().expect("first endpoint"),
            "tcp:127.0.0.1:2".parse().expect("second endpoint"),
        ];
        let mut calls = 0;
        let result = super::bind_all(&endpoints, |endpoint| {
            calls += 1;
            let first = calls == 1;
            let dropped = Arc::clone(&dropped);
            async move {
                if first {
                    Ok((ListenerWitness(dropped), endpoint))
                } else {
                    Err("invalid"
                        .parse::<sc_transport::Endpoint>()
                        .expect_err("invalid endpoint"))
                }
            }
        })
        .await;
        let error = match result {
            Err(error) => error,
            Ok(_) => panic!("second bind must fail"),
        };
        assert_eq!(error.kind(), crate::RuntimeErrorKind::BindFailed);
        assert_eq!(calls, 2);
        assert!(
            dropped.load(Ordering::SeqCst),
            "first listener must be dropped before the bind error returns"
        );
    }

    #[test]
    fn configured_drain_timeout_adds_the_existing_backstop() {
        let control = crate::shutdown::RunControl::production();
        let configured = crate::ServeLimits {
            request_timeout: std::time::Duration::from_secs(7),
            drain_timeout: std::time::Duration::from_secs(41),
            ..crate::ServeLimits::default()
        };
        let limits = super::deadline_limits(&control, &configured);
        assert_eq!(limits.0, std::time::Duration::from_secs(7));
        assert_eq!(limits.1, std::time::Duration::from_secs(42));
    }
}
