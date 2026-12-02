/// Application configuration for the Postgres layout.
#[derive(Debug, Deserialize)]
pub struct AppConfig {
    /// Postgres URL (`postgres://` or `postgresql://`). Not a filesystem path.
    pub database: String,
    /// Plain logging values. Defaults: console and file on; logs under `<instance>/logs/`.
    #[serde(default)]
    pub logging: crate::observability::LoggingConfig,
    /// Endpoint fields passed through to the daemon builder.
    #[serde(flatten)]
    pub daemon: DaemonConfig,
    /// Schedule row ceiling from sc-config. See [`cron::CronConfig`].
    #[serde(default)]
    pub cron: cron::CronConfig,
}

/// Postgres URL this layout opens.
#[derive(Debug)]
pub struct StoreTargets {
    /// Database URL. It is not joined onto the instance root.
    pub url: String,
}

/// Returns the configured Postgres URL unchanged.
#[must_use]
pub fn database_url(config: &AppConfig) -> &str {
    config.database.as_str()
}

/// Passes the Postgres URL through. This does not join it to a directory.
///
/// # Errors
///
/// This layout's target is a URL, so resolving it does not fail.
pub fn store_targets(config: &AppConfig, _app: &AppName) -> Result<StoreTargets, TransportError> {
    Ok(StoreTargets {
        url: database_url(config).to_owned(),
    })
}

/// Opens the Postgres store.
///
/// # Errors
///
/// Returns the daemon stores error when the URL cannot be opened.
pub async fn open_stores(
    targets: StoreTargets,
) -> Result<service::Stores, sc_runtime::RuntimeError> {
    service::Stores::open(targets.url)
        .await
        .map_err(map_store_open)
}
