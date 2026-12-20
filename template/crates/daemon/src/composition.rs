//! Application-owned assembly shared by production main and composition tests.
use std::io::Write;
#[cfg(feature = "cron")]
use tokio_util::sync::CancellationToken;

/// Runs the application until its runtime shuts down.
///
/// # Errors
/// Returns the structured runtime failure.
pub async fn run(
    config: &crate::AppConfig,
    transport_name: &sc_transport::AppName,
    observability: &crate::observability::Observability,
) -> Result<(), String> {
    let targets = crate::store_targets(config, transport_name)
        .map_err(|error| crate::agent_error::transport_error(&error))?;
    #[cfg(feature = "cron")]
    let cron_config = config.cron.clone();
    #[cfg(feature = "cron")]
    let cron_logger = observability.logger();
    #[cfg(feature = "cron")]
    let (worker_tx, worker_rx) = tokio::sync::oneshot::channel::<(
        CancellationToken,
        tokio::task::JoinHandle<Result<(), sc_cron::CronError>>,
    )>();
    #[cfg(feature = "cron")]
    let mut cron_failure = None;
    let builder = sc_runtime::Daemon::builder(transport_name, &config.daemon)
        .logger(observability.logger())
        .stores(move || async move {
            let stores = crate::open_stores(targets).await?;
            #[cfg(feature = "cron")]
            {
                let cron = crate::cron::open(&cron_config, stores.sqlite_database(), cron_logger)
                    .map_err(|error| {
                        sc_runtime::RuntimeError::stores_failed(
                            "CRON.STARTUP",
                            error,
                            "correct cron configuration and restart the daemon",
                            None,
                        )
                    })?;
                let http = crate::ops::build(stores.clone(), Some(cron.clone()))
                    .map_err(operations_failed)?.http;
                let cancel = CancellationToken::new();
                let worker_cron = cron.clone();
                let worker_cancel = cancel.clone();
                let worker = tokio::spawn(async move { worker_cron.run(worker_cancel).await });
                let _ = worker_tx.send((cancel, worker));
                Ok(RuntimeStores {
                    stores, http,
                    #[cfg(feature = "mcp")] cron,
                })
            }
            #[cfg(not(feature = "cron"))]
            {
                let http = crate::ops::build(stores.clone()).map_err(operations_failed)?.http;
                Ok(RuntimeStores { stores, http })
            }
        })
        .routes(|state: RuntimeStores| crate::routes::router(state.stores, state.http));
    {% if mcp %}#[cfg(feature = "mcp")] let builder = builder.mcp(crate::mcp::runtime_service);{% endif %}
    #[cfg(feature = "cron")]
    {
        let result = builder
            .run_with_cleanup_and_bound(report_bound, || async {
                if let Ok((cancel, worker)) = worker_rx.await {
                    cancel.cancel();
                    match worker.await {
                        Ok(Ok(())) => {}
                        Ok(Err(error)) => cron_failure = Some(format!("{error:?}")),
                        Err(error) => cron_failure = Some(format!("cron worker failed: {error}")),
                    }
                }
            })
            .await;
        if let Some(error) = cron_failure {
            return Err(format!("CRON.WORKER_FAILED {error}"));
        }
        result.map_err(|error| crate::agent_error::runtime_error(&error))
    }
    #[cfg(not(feature = "cron"))]
    {
        builder
            .run_with_cleanup_and_bound(report_bound, || async {})
            .await
            .map_err(|error| crate::agent_error::runtime_error(&error))
    }
}

#[derive(Clone)]
pub(crate) struct RuntimeStores {
    pub(crate) stores: service::Stores,
    pub(crate) http: utoipa_axum::router::OpenApiRouter,
    #[cfg(all(feature = "cron", feature = "mcp"))]
    pub(crate) cron: crate::cron::Scheduler,
}

fn operations_failed(error: sc_command::OpError) -> sc_runtime::RuntimeError {
    sc_runtime::RuntimeError::stores_failed(
        "OPS.DUPLICATE_NAME", error.to_string(), "use distinct operation names", None,
    )
}

fn readiness_line(endpoint: &sc_transport::Endpoint) -> String {
    match endpoint {
        sc_transport::Endpoint::Tcp(addr) => format!("listening on http://{addr}"),
        other => format!("listening on {other}"),
    }
}

fn report_bound(endpoint: sc_transport::Endpoint) {
    println!("{}", readiness_line(&endpoint));
    let _ = std::io::stdout().flush();
}

#[cfg(test)]
mod readiness_tests {
    use super::readiness_line;
    use sc_transport::Endpoint;

    #[test]
    fn reports_bound_tcp_address_and_unix_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        assert_ne!(address.port(), 0);
        assert_eq!(
            readiness_line(&Endpoint::Tcp(address)),
            format!("listening on http://{address}")
        );
        println!("{}", readiness_line(&Endpoint::Tcp(address)));
        assert_eq!(
            readiness_line(&Endpoint::Uds("daemon.sock".into())),
            "listening on uds:daemon.sock"
        );
    }
}
