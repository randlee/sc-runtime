//! Application-owned assembly shared by production main and composition tests.
use std::io::Write;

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
    sc_runtime::Daemon::builder(transport_name, &config.daemon)
        .logger(observability.logger())
        .stores(move || async move { crate::open_stores(targets).await.map(|stores| RuntimeStores { stores }) })
        .routes(|state: RuntimeStores| crate::routes::router(state.stores))
        {% if mcp %}.mcp(crate::mcp::runtime_service){% endif %}
        .run_with_cleanup_and_bound(report_bound, || async {})
        .await
        .map_err(|error| crate::agent_error::runtime_error(&error))
}

#[derive(Clone)]
pub(crate) struct RuntimeStores {
    pub(crate) stores: service::Stores,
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
