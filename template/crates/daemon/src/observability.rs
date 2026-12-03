//! Process-wide `sc-observability` logger for the generated daemon.
//!
//! `main` constructs [`Observability`] after config load and keeps it alive for
//! the whole process. Runtime and cron share one canonical handle. The caller
//! drains and drops both consumers before consuming the owner with `shutdown`.

use std::path::PathBuf;
use std::sync::Arc;

use sc_command::observability::{CanonicalLog, SharedCanonicalLog};
use sc_observability_types::{ErrorCode, ErrorContext, LogEvent, Remediation, v2::EventError};

use sc_observability::{LoggerConfig, ServiceName};

/// Application logging options loaded from configuration.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct LoggingConfig {
    /// Minimum admitted log level.
    pub level: Option<sc_observability_types::LevelFilter>,
    /// Optional log root override.
    pub log_root: Option<PathBuf>,
    /// Optional file sink switch.
    pub enable_file_sink: Option<bool>,
    /// Optional console sink switch.
    pub enable_console_sink: Option<bool>,
}

/// Failure while flushing and joining the application logger.
#[derive(Debug)]
pub struct ObservabilityShutdown(pub(crate) String);

impl std::fmt::Display for ObservabilityShutdown {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}
impl std::error::Error for ObservabilityShutdown {}

/// Observability failed to start. The cause is the builder error text.
pub struct ObservabilityStart {
    cause: String,
}

impl std::fmt::Display for ObservabilityStart {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.cause)
    }
}

/// Running logger: file + console sinks under the resolved log root.
pub struct Observability {
    logger: Arc<sc_observability::v2::Logger>,
    shared: SharedCanonicalLog,
}

impl Observability {
    /// Builds the service logger for `app_name` using config and `log_root`.
    ///
    /// `log_root` is usually the transport instance root when
    /// `logging.log_root` is unset. File events land in
    /// `<log_root>/logs/<service>.log.jsonl`.
    ///
    /// # Errors
    ///
    /// Returns [`ObservabilityStart`] when service name or logger build fails.
    pub fn init(
        app_name: &str,
        logging: &LoggingConfig,
        log_root: PathBuf,
    ) -> Result<Self, ObservabilityStart> {
        let service = ServiceName::new(app_name).map_err(observe)?;
        let mut settings = LoggerConfig::default_for(service, log_root);
        if let Some(level) = logging.level {
            settings.level = level;
        }
        if let Some(enabled) = logging.enable_file_sink {
            settings.enable_file_sink = enabled;
        }
        if let Some(enabled) = logging.enable_console_sink {
            settings.enable_console_sink = enabled;
        }
        let logger = sc_observability::v2::LoggerBuilder::new(settings)
            .map_err(observe)?
            .build()
            .map_err(observe)?;
        let logger = Arc::new(logger);
        let shared: SharedCanonicalLog = Arc::new(LoggerAdapter {
            logger: Arc::clone(&logger),
        });
        Ok(Self { logger, shared })
    }

    /// Handle for library injection (`Daemon::builder().logger(...)`, cron scheduler).
    #[must_use]
    pub fn logger(&self) -> SharedCanonicalLog {
        Arc::clone(&self.shared)
    }

    /// Flushes and joins the logger after all injected consumers have dropped.
    ///
    /// # Errors
    /// Returns the production logger's sink or drain failure.
    pub fn shutdown(self) -> Result<(), ObservabilityShutdown> {
        let Self { logger, shared } = self;
        drop(shared);
        logger
            .shutdown()
            .map_err(|error| ObservabilityShutdown(error.to_string()))
    }
}

fn observe(err: impl std::fmt::Display) -> ObservabilityStart {
    ObservabilityStart {
        cause: err.to_string(),
    }
}

/// Builds the canonical secondary cron-cleanup failure event.
#[cfg(feature = "cron")]
pub(crate) fn cleanup_error_event(service: &ServiceName, message: String) -> Option<LogEvent> {
    use sc_observability_types::{
        ActionName, Level, OBSERVATION_SCHEMA_VERSION, ProcessIdentity, TargetCategory, Timestamp,
    };
    Some(LogEvent {
        version: (*OBSERVATION_SCHEMA_VERSION).clone(),
        timestamp: Timestamp::now_utc(),
        level: Level::Error,
        service: service.clone(),
        target: TargetCategory::new("cron.lifecycle").ok()?,
        action: ActionName::new("cleanup.error").ok()?,
        message: Some(message),
        identity: ProcessIdentity::default(),
        trace: None,
        request_id: None,
        correlation_id: None,
        outcome: None,
        diagnostic: None,
        state_transition: None,
        fields: Default::default(),
    })
}

// Application-only orphan-rule bridge. Remove after actual upstream capability:
// https://github.com/randlee/sc-runtime/issues/97 (ADR-RUN-0017).
struct LoggerAdapter {
    logger: Arc<sc_observability::v2::Logger>,
}

impl CanonicalLog for LoggerAdapter {
    fn service_name(&self) -> &ServiceName {
        self.logger.service_name()
    }

    fn emit(&self, event: LogEvent) -> Result<(), EventError> {
        // Only admission is contained. The logger remains owned by the app;
        // unwind cannot expose partially mutated adapter state. This does not
        // repair poison, catch abort, suppress panic hooks, or make locks wait-free.
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.logger.try_log(event)))
        {
            Ok(result) => result,
            Err(_payload) => Err(admission_panicked()),
        }
    }
}

fn admission_panicked() -> EventError {
    EventError::Routing {
        context: Box::new(ErrorContext::new(
            ErrorCode::new_static("DAEMON.OBSERVABILITY_ADMISSION_PANIC"),
            "Logging admission panicked.",
            Remediation::recoverable(
                "Restart the daemon to restore logging; the application operation is unaffected.",
                [] as [&str; 0],
            ),
        )),
    }
}

#[cfg(test)]
#[path = "observability_adapter_tests.rs"]
mod adapter_tests;
