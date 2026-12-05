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
