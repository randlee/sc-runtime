/// Application configuration for SQLite plus {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }}.
#[derive(Deserialize)]
pub struct AppConfig {
    /// Shared settings for diagnostic checks.
    #[serde(default)]
    pub doctor: crate::DoctorConfig,
    #[cfg(feature = "scripts")]
    #[serde(default)]
    pub scripts: serde_json::Value,
    /// SQLite file. A relative path is joined to the instance root.
    pub database: PathBuf,
    /// {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} URL. Not joined onto the instance root.
    pub remote_database: String,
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

impl std::fmt::Debug for AppConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AppConfig")
            .field("database", &self.database)
            .field(
                "remote_database",
                &service::redact_url_credentials(&self.remote_database),
            )
            .field("logging", &self.logging)
            .field("daemon", &self.daemon)
            .field("cron", &self.cron)
            .finish()
    }
}

/// The two stores this layout opens.
pub struct StoreTargets {
    /// SQLite filesystem path.
    pub sqlite: PathBuf,
    /// {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} URL.
    pub remote: String,
}

impl std::fmt::Debug for StoreTargets {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StoreTargets")
            .field("sqlite", &self.sqlite)
            .field("remote", &service::redact_url_credentials(&self.remote))
            .finish()
    }
}

/// Resolves the SQLite path. A relative path joins the instance root.
///
/// The remote URL is not passed here. [`store_targets`] copies it unchanged.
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

/// Resolves the SQLite path and copies the {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} URL.
///
/// The URL is not inspected for a `{{ db | remove: "sqlite-" }}://` prefix and is not joined to the
/// instance root.
///
/// # Errors
///
/// Returns the transport error when the instance root cannot be resolved.
pub fn store_targets(config: &AppConfig, app: &AppName) -> Result<StoreTargets, sc_error::Error> {
    Ok(StoreTargets {
        sqlite: database_path(config, app)?,
        remote: config.remote_database.clone(),
    })
}

/// Opens SQLite and {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }}.
///
/// # Errors
///
/// Returns the daemon stores error when either database cannot be opened.
pub async fn open_stores(
    targets: StoreTargets,
) -> Result<service::Stores, sc_error::Error> {
    service::Stores::open(targets.sqlite, targets.remote).await
}

#[cfg(feature = "scripts")]
impl StoreTargets {
    pub fn script_database(&self) -> Option<std::path::PathBuf> { Some(self.sqlite.clone()) }
}

#[cfg(test)]
mod credential_debug_tests {
    use super::{AppConfig, StoreTargets};
    use crate::observability::LoggingConfig;
    use sc_runtime::DaemonConfig;

    #[test]
    fn app_config_and_store_target_debug_redact_remote_password() {
        let password = "remote-password-canary";
        let remote = format!("postgres://operator:{password}@db.example/widgets");
        let config = AppConfig {
            doctor: crate::DoctorConfig::default(),
            #[cfg(feature = "scripts")]
            scripts: serde_json::Value::Null,
            database: "{{project-name}}.db".into(),
            remote_database: remote.clone(),
            logging: LoggingConfig::default(),
            daemon: DaemonConfig::default(),
            cron: serde_json::Value::Null,
        };
        let targets = StoreTargets {
            sqlite: "{{project-name}}.db".into(),
            remote,
        };
        for debug in [format!("{config:?}"), format!("{targets:?}")] {
            assert!(!debug.contains(password), "{debug}");
            assert!(debug.contains("operator:***@"), "{debug}");
        }
        assert!(config.remote_database.contains(password));
    }
}
