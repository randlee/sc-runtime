/// Application configuration for the SQLite layout.
#[derive(Debug, Deserialize)]
pub struct AppConfig {
    #[cfg(feature = "scripts")]
    #[serde(default)]
    pub scripts: serde_json::Value,
    /// SQLite file. A relative path is joined to the instance root.
    pub database: PathBuf,
    /// Plain logging values. Defaults: console and file on; logs under `<instance>/logs/`.
    #[serde(default)]
    pub logging: crate::observability::LoggingConfig,
    /// Endpoint fields passed through to the daemon builder.
    #[serde(flatten)]
    pub daemon: DaemonConfig,
    /// Reserved cron configuration for the scheduler integration.
    #[serde(default)]
    pub cron: serde_json::Value,
    {% if ai %}
    /// AI profiles and checks, layered through sc-config.
    #[serde(default)]
    pub ai: serde_json::Value,
    {% endif %}
}

/// SQLite file this layout opens.
#[derive(Debug)]
pub struct StoreTargets {
    /// Filesystem path. Relative configuration is already joined.
    pub path: PathBuf,
}

/// Resolves the SQLite path. A relative path joins the instance root.
///
/// # Errors
///
/// Returns the transport error when the instance root cannot be resolved.
pub fn database_path(config: &AppConfig, app: &AppName) -> Result<PathBuf, sc_error::Error> {
    if config.database.is_absolute() {
        return Ok(config.database.clone());
    }
    Ok(instance_root(config, app)?.join(&config.database))
}

/// Resolves the SQLite file for [`open_stores`].
///
/// # Errors
///
/// Returns the transport error when the instance root cannot be resolved.
pub fn store_targets(config: &AppConfig, app: &AppName) -> Result<StoreTargets, sc_error::Error> {
    Ok(StoreTargets {
        path: database_path(config, app)?,
    })
}

/// Opens the SQLite store.
///
/// # Errors
///
/// Returns the daemon stores error when the file cannot be opened.
pub async fn open_stores(
    targets: StoreTargets,
) -> Result<service::Stores, sc_error::Error> {
    service::Stores::open(targets.path).await
}

#[cfg(feature = "scripts")]
impl StoreTargets {
    pub fn script_database(&self) -> Option<std::path::PathBuf> { Some(self.path.clone()) }
}
