//! Schedule row limit read from the application's sc-config.
//!
//! Build administrator policy with `CronConfig::hook_environment_host`, attach
//! the application resolver, then pass that same prebuilt object to `open`.
//! JSON null/zero row limits remain unlimited; absent limits default to ten.

use std::num::NonZeroUsize;

use serde::Deserialize;

/// `cron` object in the application configuration file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CronConfig {
    /// Maximum schedule rows, enabled and disabled.
    ///
    /// [`None`] is JSON `null` and means unlimited. `Some(0)` is also
    /// unlimited. `Some(n)` for `n > 0` caps the table at `n`. When the key
    /// is absent the value is `Some(10)`.
    #[serde(default = "default_max_schedule_rows")]
    pub max_schedule_rows: Option<u64>,
    /// Daemon policy, empty by default; values are never captured here.
    #[serde(default)]
    pub environment: CronEnvironmentConfig,
}

fn default_max_schedule_rows() -> Option<u64> {
    Some(10)
}

impl Default for CronConfig {
    fn default() -> Self {
        Self {
            max_schedule_rows: default_max_schedule_rows(),
            environment: CronEnvironmentConfig::default(),
        }
    }
}

impl CronConfig {
    /// Maps `max_schedule_rows` to the `ScheduleLimits` field of the same name.
    ///
    /// JSON `null` and `0` are [`None`]. Any other value that fits in
    /// [`usize`] is [`Some`]. A value that does not fit becomes
    /// [`usize::MAX`], which still caps the table. This is the only mapping
    /// from the sc-config integer. `sc-cron` receives the resulting
    /// `ScheduleLimits` and does not read sc-config.
    pub fn row_limit(&self) -> Option<NonZeroUsize> {
        let rows = self.max_schedule_rows?;
        let width = usize::try_from(rows).unwrap_or(usize::MAX);
        NonZeroUsize::new(width)
    }
}

/// Administrator-owned environment authorization, independent of schedule data.
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CronEnvironmentConfig {
    /// Names inherited from the daemon only at occurrence execution.
    #[serde(default)]
    pub allow_process: Vec<String>,
    /// Individually authorized absolute dotenv files.
    #[serde(default, deserialize_with = "absolute_paths")]
    pub allow_dotenv_files: Vec<std::path::PathBuf>,
    /// Absolute dotenv directory roots, authorizing their descendants.
    #[serde(default, deserialize_with = "absolute_paths")]
    pub allow_dotenv_roots: Vec<std::path::PathBuf>,
}
impl std::fmt::Debug for CronEnvironmentConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CronEnvironmentConfig")
            .field("allow_process", &self.allow_process)
            .field("file_count", &self.allow_dotenv_files.len())
            .field("root_count", &self.allow_dotenv_roots.len())
            .finish()
    }
}
fn absolute_paths<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<std::path::PathBuf>, D::Error> {
    let paths = Vec::<String>::deserialize(deserializer)?;
    paths
        .into_iter()
        .map(|text| {
            let path = std::path::PathBuf::from(&text);
            if !path.is_absolute()
                || text.contains('\0')
                || text.len() > 4096
                || path
                    .components()
                    .any(|c| c == std::path::Component::ParentDir)
            {
                return Err(serde::de::Error::custom(
                    "dotenv authorization requires an absolute normalized path",
                ));
            }
            Ok(path)
        })
        .collect()
}

#[cfg(feature = "cron")]
impl CronConfig {
    /// Builds typed policy while keeping application reference resolution separate.
    ///
    /// # Errors
    /// Invalid configured names or paths return sc-cron's value-free InvalidSpec.
    pub fn hook_environment_host(
        &self,
    ) -> Result<sc_cron::HookEnvironmentHost, sc_cron::CronError> {
        let mut host =
            sc_cron::HookEnvironmentHost::new().allow_process(&self.environment.allow_process)?;
        for path in &self.environment.allow_dotenv_files {
            host = host.allow_dotenv_file(path)?;
        }
        for path in &self.environment.allow_dotenv_roots {
            host = host.allow_dotenv_root(path)?;
        }
        Ok(host)
    }
}

/// Opens a scheduler with the exact prebuilt administrator policy/resolver.
///
/// # Errors
/// Returns schedule database open or configuration errors from sc-cron.
#[cfg(feature = "cron")]
pub fn open(
    config: &CronConfig,
    database: sc_runtime_db_sqlite::SharedDb,
    logger: sc_command::observability::SharedCanonicalLog,
    hook_environment: sc_cron::HookEnvironmentHost,
    #[cfg(feature = "monty")] monty_hosts: sc_cron::MontyHostRegistry,
) -> Result<sc_cron::Scheduler<sc_cron::CronStorage, sc_cron::SystemClock, sc_cron::SystemJitter>, sc_cron::CronError> {
    service::apply_sqlite_schema(&database, &[sc_cron::SQLITE_SCHEMA]).map_err(|error| {
        sc_cron::CronError::Store(sc_cron::StoreError::new(
            sc_cron::StoreErrorKind::Other, "failed to apply cron schema",
        ).with_source(error))
    })?;
    let limits = sc_cron::ScheduleLimits::with_max_schedule_rows(config.row_limit());
    let store = sc_cron::CronStorage::new(database, limits);
    let jitter = sc_cron::SystemJitter::with_logger(std::sync::Arc::clone(&logger));
    let scheduler = sc_cron::Scheduler::new_with_logger(
        std::sync::Arc::new(store), std::sync::Arc::new(sc_cron::SystemClock),
        std::sync::Arc::new(jitter), logger,
    ).with_hook_environment(hook_environment);
    #[cfg(feature = "monty")]
    let scheduler = scheduler.with_monty_hosts(monty_hosts);
    Ok(scheduler)
}

/// Application Rust-job extension point; Python and Monty use their stored hooks.
///
/// Replace this implementation when the application registers Rust schedules.
#[cfg(feature = "cron")]
pub struct ApplicationJob;

#[cfg(feature = "cron")]
#[async_trait::async_trait]
impl sc_cron::Job for ApplicationJob {
    async fn run(
        &self,
        _payload: &serde_json::Value,
        _deadline: std::time::Instant,
    ) -> sc_cron::RunOutcome {
        sc_cron::RunOutcome::Refused("no application Rust job is registered".to_owned())
    }

    async fn should_stop(&self, _payload: &serde_json::Value) -> sc_cron::StopDecision {
        sc_cron::StopDecision::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::CronConfig;

    #[test]
    fn separate_cron_database_configuration_is_rejected() {
        assert!(serde_json::from_str::<CronConfig>(r#"{"database_path":"cron.db"}"#).is_err());
    }

    #[cfg(feature = "cron")]
    #[tokio::test]
    async fn configured_database_and_row_limits_reach_store() {
        use std::sync::Arc;
        use std::time::Duration;
        for (value, capped) in [(serde_json::json!(null), false), (serde_json::json!(0), false), (serde_json::json!(1), true)] {
            let root = tempfile::tempdir().expect("instance root");
            let path = root.path().join("application.db");
            let db = super::test_database::open(&path);
            let config: CronConfig = serde_json::from_value(serde_json::json!({"max_schedule_rows": value})).expect("config");
            let scheduler = super::open(&config, db.clone(), Arc::new(sc_command::observability::NoopCanonicalLog::new(
                sc_observability_types::ServiceName::new("limit-proof").expect("service"))),
                config.hook_environment_host().expect("policy"),
                #[cfg(feature = "monty")] sc_cron::MontyHostRegistry::new(),
            ).expect("open");
            assert!(path.is_file());
            let spec = |name| sc_cron::ScheduleSpec::new(name, "* * * * *", Duration::from_secs(1), serde_json::json!({})).expect("spec");
            scheduler.start_async(spec("first")).await.expect("first row");
            let second = scheduler.start_async(spec("second")).await;
            if capped { assert!(matches!(second, Err(sc_cron::CronError::InvalidSpec(_)))); }
            else { second.expect("unlimited row"); }
            let restarted = super::open(&config, db, Arc::new(sc_command::observability::NoopCanonicalLog::new(
                sc_observability_types::ServiceName::new("restart-proof").expect("service"))),
                config.hook_environment_host().expect("policy"),
                #[cfg(feature = "monty")] sc_cron::MontyHostRegistry::new(),
            ).expect("reopen using same database");
            assert!(!restarted.store().list_active().await.expect("persisted schedules").is_empty());
        }
    }

    #[test]
    fn zero_is_unlimited_and_the_default_is_ten() {
        let missing: CronConfig = serde_json::from_str("{}").expect("json");
        assert_eq!(missing.max_schedule_rows, Some(10));
        assert_eq!(
            missing.row_limit().map(std::num::NonZeroUsize::get),
            Some(10)
        );

        let zero: CronConfig = serde_json::from_str(r#"{"max_schedule_rows":0}"#).expect("json");
        assert_eq!(zero.max_schedule_rows, Some(0));
        assert!(zero.row_limit().is_none());

        let raised: CronConfig = serde_json::from_str(r#"{"max_schedule_rows":25}"#).expect("json");
        assert_eq!(
            raised.row_limit().map(std::num::NonZeroUsize::get),
            Some(25)
        );
    }

    #[test]
    fn json_null_is_unlimited() {
        let unlimited: CronConfig =
            serde_json::from_str(r#"{"max_schedule_rows": null}"#).expect("json");
        assert!(unlimited.max_schedule_rows.is_none());
        assert!(unlimited.row_limit().is_none());
    }

    #[test]
    fn configured_schedule_row_limit_is_preserved() {
        let config: CronConfig = serde_json::from_str(r#"{"max_schedule_rows":25}"#).expect("json");
        assert_eq!(
            config.row_limit().map(std::num::NonZeroUsize::get),
            Some(25)
        );
    }
}

#[cfg(all(test, feature = "cron"))]
mod environment_tests {
    use super::*;
    use sc_cron::{
        EnvironmentReferenceError, EnvironmentReferenceRequest, EnvironmentReferenceResolver,
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    struct RecordingResolver(AtomicUsize);
    #[async_trait::async_trait]
    impl EnvironmentReferenceResolver for RecordingResolver {
        async fn resolve(
            &self,
            request: EnvironmentReferenceRequest<'_>,
        ) -> Result<Option<String>, EnvironmentReferenceError> {
            assert_eq!(request.schedule().as_str(), "resolver-preserved");
            assert_eq!(request.variable().as_str(), "OTHER_API_KEY");
            assert_eq!(request.reference(), "recording://example");
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(EnvironmentReferenceError::Denied)
        }
    }
    struct Idle;
    #[async_trait::async_trait]
    impl sc_cron::Job for Idle {
        async fn should_stop(&self, _: &serde_json::Value) -> sc_cron::StopDecision {
            sc_cron::StopDecision::Continue
        }
        async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> sc_cron::RunOutcome {
            sc_cron::RunOutcome::Ok
        }
    }

    #[tokio::test]
    async fn prebuilt_policy_retains_application_reference_resolver_through_open() {
        let config = CronConfig::default();
        let host = config
            .hook_environment_host()
            .expect("empty administrator policy");
        assert_eq!(host.process_names().len(), 0);
        assert_eq!(host.dotenv_files().len(), 0);
        assert_eq!(host.dotenv_roots().len(), 0);
        let resolver = Arc::new(RecordingResolver(AtomicUsize::new(0)));
        let host = host.with_reference_resolver(resolver.clone());
        assert!(host.has_reference_resolver());
        let root = tempfile::tempdir().expect("application database");
        let database = super::test_database::open(&root.path().join("application.db"));
        let logger = Arc::new(sc_command::observability::NoopCanonicalLog::new(
            sc_observability_types::ServiceName::new("cron-policy-test").expect("service"),
        ));
        let scheduler = open(&config, database, logger, host,
            #[cfg(feature = "monty")] sc_cron::MontyHostRegistry::new(),
        ).expect("open");
        let now = sc_cron::Timestamp::from_datetime(sc_cron::Clock::now(&sc_cron::SystemClock));
        let spec = sc_cron::ScheduleSpec::with_hook(
            "resolver-preserved",
            "* * * * *",
            std::time::Duration::from_secs(20),
            serde_json::json!({}),
            sc_cron::HookTarget::python("unexecuted.py").expect("target"),
        )
        .expect("spec")
        .with_environment(
            sc_cron::HookEnvironment::new()
                .reference("OTHER_API_KEY", "recording://example")
                .expect("reference"),
        )
        .expect("environment");
        scheduler
            .store()
            .create(
                &sc_cron::NewSchedule {
                    spec,
                    jitter: std::time::Duration::ZERO,
                    next_run_at: now,
                },
                now,
            )
            .await
            .expect("due row");
        let runs = scheduler.run_due(Arc::new(Idle)).await.expect("run due");
        assert!(matches!(
            runs[0].outcome,
            sc_cron::RunOutcome::Failed {
                code: Some("ENV_REFERENCE"),
                ..
            }
        ));
        assert_eq!(resolver.0.load(Ordering::SeqCst), 1);
        drop(scheduler);
    }

    #[test]
    fn exact_file_and_root_policy_remain_separate_and_paths_are_absolute() {
        let root = std::env::temp_dir();
        let file = root.join("agent.env");
        let config: CronConfig = serde_json::from_value(serde_json::json!({"environment": {"allow_process": ["JEV_API_KEY"], "allow_dotenv_files": [file], "allow_dotenv_roots": [root]}})).expect("config");
        let host = config.hook_environment_host().expect("host");
        assert_eq!(
            host.dotenv_files().collect::<Vec<_>>(),
            vec![file.as_path()]
        );
        assert_eq!(
            host.dotenv_roots().collect::<Vec<_>>(),
            vec![root.as_path()]
        );
        assert!(
            serde_json::from_value::<CronConfig>(
                serde_json::json!({"environment": {"allow_dotenv_files": ["relative.env"]}})
            )
            .is_err()
        );
    }
}

#[cfg(all(test, feature = "cron"))]
mod test_database {
    use std::sync::{Arc, Mutex};
    use sc_runtime_db_sqlite::{SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent};
    #[derive(Default)]
    struct Observer(Mutex<Vec<SqliteObservabilityEvent>>);
    impl SqliteObservability for Observer {
        fn emit(&self, event: SqliteObservabilityEvent) -> Result<(), sc_storage::StorageError> {
            self.0.lock().expect("observer").push(event);
            Ok(())
        }
    }
    pub(super) fn open(path: &std::path::Path) -> SharedDb {
        SharedDb::new(path, Arc::new(Observer::default()), SharedReadPoolConfig::default()).expect("database")
    }
}
