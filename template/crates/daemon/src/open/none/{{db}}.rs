/// Application configuration for the no-database layout.
#[derive(Debug, Deserialize)]
pub struct AppConfig {
    /// Shared settings for diagnostic checks.
    #[serde(default)]
    pub doctor: crate::DoctorConfig,
    #[cfg(feature = "scripts")]
    #[serde(default)]
    pub scripts: serde_json::Value,
    /// Plain logging values. Defaults: console and file on; logs under `<instance>/logs/`.
    #[serde(default)]
    pub logging: crate::observability::LoggingConfig,
    /// Endpoint fields passed through to the daemon builder.
    #[serde(flatten)]
    pub daemon: DaemonConfig,
    /// Reserved cron configuration for the scheduler integration.
    #[serde(default)]
    pub cron: serde_json::Value,
}

/// No database target. Opening the in-memory store takes no path and no URL.
#[derive(Debug)]
pub struct StoreTargets;

/// This layout has no database configuration to resolve.
///
/// # Errors
///
/// This function does not fail.
pub fn store_targets(_config: &AppConfig, _app: &AppName) -> Result<StoreTargets, sc_error::Error> {
    Ok(StoreTargets)
}

/// Opens the in-memory store. That open cannot fail.
///
/// # Errors
///
/// This function does not return an error. The `Result` matches the other
/// layouts' daemon entry point.
pub async fn open_stores(
    _targets: StoreTargets,
) -> Result<service::Stores, sc_error::Error> {
    Ok(service::Stores::open().await)
}

#[cfg(feature = "scripts")]
impl StoreTargets {
    pub fn script_database(&self) -> Option<std::path::PathBuf> { None }
}
