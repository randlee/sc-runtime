/// Application configuration for the {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} layout.
#[derive(Deserialize)]
pub struct AppConfig {
    /// Shared settings for diagnostic checks.
    #[serde(default)]
    pub doctor: crate::DoctorConfig,
    #[cfg(feature = "scripts")]
    #[serde(default)]
    pub scripts: serde_json::Value,
    /// {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} URL (`{{ db | remove: "sqlite-" }}://`). Not a filesystem path.
    pub database: String,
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
            .field(
                "database",
                &service::redact_url_credentials(&self.database),
            )
            .field("logging", &self.logging)
            .field("daemon", &self.daemon)
            .field("cron", &self.cron)
            .finish()
    }
}

/// {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} URL this layout opens.
pub struct StoreTargets {
    /// Database URL. It is not joined onto the instance root.
    pub url: String,
}

impl std::fmt::Debug for StoreTargets {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StoreTargets")
            .field("url", &service::redact_url_credentials(&self.url))
            .finish()
    }
}

/// Returns the configured {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} URL unchanged.
#[must_use]
pub fn database_url(config: &AppConfig) -> &str {
    config.database.as_str()
}

/// Passes the {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} URL through. This does not join it to a directory.
///
/// # Errors
///
/// This layout's target is a URL, so resolving it does not fail.
pub fn store_targets(config: &AppConfig, _app: &AppName) -> Result<StoreTargets, sc_error::Error> {
    Ok(StoreTargets {
        url: database_url(config).to_owned(),
    })
}

/// Opens the {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} store.
///
/// # Errors
///
/// Returns the daemon stores error when the URL cannot be opened.
pub async fn open_stores(
    targets: StoreTargets,
) -> Result<service::Stores, sc_error::Error> {
    service::Stores::open(targets.url).await
}

#[cfg(feature = "scripts")]
impl StoreTargets {
    pub fn script_database(&self) -> Option<std::path::PathBuf> { None }
}

#[cfg(test)]
mod credential_debug_tests {
    use super::{AppConfig, StoreTargets, database_url};
    use crate::observability::LoggingConfig;
    use sc_runtime::DaemonConfig;

    #[test]
    fn app_config_and_store_target_debug_redact_database_password() {
        let password = "remote-password-canary";
        let url = format!("postgres://operator:{password}@db.example/widgets");
        let config = AppConfig {
            doctor: crate::DoctorConfig::default(),
            #[cfg(feature = "scripts")]
            scripts: serde_json::Value::Null,
            database: url.clone(),
            logging: LoggingConfig::default(),
            daemon: DaemonConfig::default(),
            cron: serde_json::Value::Null,
        };
        let targets = StoreTargets { url };
        for debug in [format!("{config:?}"), format!("{targets:?}")] {
            assert!(!debug.contains(password), "{debug}");
            assert!(debug.contains("operator:***@"), "{debug}");
        }
        assert!(database_url(&config).contains(password));
    }
}
