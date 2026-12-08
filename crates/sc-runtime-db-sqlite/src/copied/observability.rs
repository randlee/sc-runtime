// Selected from atm-core 08db61f4f4e5057b1f6b77301a9a6766b2224a1d; do not edit copied items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqliteObservabilityOutcome {
    Failed,
    Timeout,
}
#[cfg(test)]
impl SqliteObservability for NullSqliteObservability {
    fn emit(&self, _event: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}
impl SqliteObservabilityOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Failed => "failed",
            Self::Timeout => "timeout",
        }
    }
}
#[cfg(test)]
#[derive(Debug, Default)]
pub struct NullSqliteObservability;

pub trait SqliteObservability: Send + Sync {
    fn emit(&self, event: SqliteObservabilityEvent) -> Result<(), StorageError>;

    fn emit_or_warn(&self, event: SqliteObservabilityEvent) {
        if let Err(error) = self.emit(event.clone()) {
            tracing::warn!(
                %error,
                action = event.action,
                outcome = event.outcome.as_str(),
                event_message = %event.message,
                error_code = ?event.error_code,
                "sqlite subsystem observability emission failed"
            );
        }
    }
}
