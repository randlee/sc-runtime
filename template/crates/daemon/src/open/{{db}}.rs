{% assign engine = db | remove: "sqlite-" %}
{% if engine == "mysql" %}{% assign engine_name = "MySQL" %}{% assign engine_type = "Mysql" %}{% else %}{% assign engine_name = "Postgres" %}{% assign engine_type = "Postgres" %}{% endif %}
{% if db == "none" %}
/// Application configuration for the no-database layout.
#[derive(Debug, Deserialize)]
pub struct AppConfig {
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

/// No database target. Opening the in-memory store takes no path and no URL.
#[derive(Debug)]
pub struct StoreTargets;

/// This layout has no database configuration to resolve.
///
/// # Errors
///
/// This function does not fail.
pub fn store_targets(_config: &AppConfig, _app: &AppName) -> Result<StoreTargets, TransportError> {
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
) -> Result<service::Stores, sc_runtime::RuntimeError> {
    Ok(service::Stores::open().await)
}
{% elsif db == "sqlite" %}
/// Application configuration for the SQLite layout.
#[derive(Debug, Deserialize)]
pub struct AppConfig {
    /// SQLite file. A relative path is joined to the instance root.
    pub database: PathBuf,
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
pub fn database_path(config: &AppConfig, app: &AppName) -> Result<PathBuf, TransportError> {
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
pub fn store_targets(config: &AppConfig, app: &AppName) -> Result<StoreTargets, TransportError> {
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
) -> Result<service::Stores, sc_runtime::RuntimeError> {
    service::Stores::open(targets.path)
        .await
        .map_err(map_store_open)
}
{% elsif db == "mysql" or db == "postgres" %}
/// Application configuration for the {{ engine_name }} layout.
#[derive(Debug, Deserialize)]
pub struct AppConfig {
    /// {{ engine_name }} URL (`{{ engine }}://`{% if db == "postgres" %} or `postgresql://`{% endif %}). Not a filesystem path.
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

/// {{ engine_name }} URL this layout opens.
#[derive(Debug)]
pub struct StoreTargets {
    /// Database URL. It is not joined onto the instance root.
    pub url: String,
}

/// Returns the configured {{ engine_name }} URL unchanged.
#[must_use]
pub fn database_url(config: &AppConfig) -> &str {
    config.database.as_str()
}

/// Passes the {{ engine_name }} URL through. This does not join it to a directory.
///
/// # Errors
///
/// This layout's target is a URL, so resolving it does not fail.
pub fn store_targets(config: &AppConfig, _app: &AppName) -> Result<StoreTargets, TransportError> {
    Ok(StoreTargets {
        url: database_url(config).to_owned(),
    })
}

/// Opens the {{ engine_name }} store.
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
{% else %}
/// Application configuration for SQLite plus {{ engine_name }}.
#[derive(Debug, Deserialize)]
pub struct AppConfig {
    /// SQLite file. A relative path is joined to the instance root.
    pub database: PathBuf,
    /// {{ engine_name }} URL. Not joined onto the instance root.
    pub remote_database: String,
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

/// The two stores this layout opens.
#[derive(Debug)]
pub struct StoreTargets {
    /// SQLite filesystem path.
    pub sqlite: PathBuf,
    /// {{ engine_name }} URL.
    pub remote: String,
}

/// Resolves the SQLite path. A relative path joins the instance root.
///
/// The remote URL is not passed here. [`store_targets`] copies it unchanged.
///
/// # Errors
///
/// Returns the transport error when the instance root cannot be resolved.
pub fn database_path(config: &AppConfig, app: &AppName) -> Result<PathBuf, TransportError> {
    if config.database.is_absolute() {
        return Ok(config.database.clone());
    }
    Ok(instance_root(config, app)?.join(&config.database))
}

/// Resolves the SQLite path and copies the {{ engine_name }} URL.
///
/// The URL is not inspected for a `{{ engine }}://` prefix and is not joined to the
/// instance root.
///
/// # Errors
///
/// Returns the transport error when the instance root cannot be resolved.
pub fn store_targets(config: &AppConfig, app: &AppName) -> Result<StoreTargets, TransportError> {
    Ok(StoreTargets {
        sqlite: database_path(config, app)?,
        remote: config.remote_database.clone(),
    })
}

/// Opens SQLite and {{ engine_name }}.
///
/// # Errors
///
/// Returns the daemon stores error when either database cannot be opened.
pub async fn open_stores(
    targets: StoreTargets,
) -> Result<service::Stores, sc_runtime::RuntimeError> {
    service::Stores::open(targets.sqlite, targets.remote)
        .await
        .map_err(map_store_open)
}
{% endif %}
