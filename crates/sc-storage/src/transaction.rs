/// Whether a transaction may change rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionMode {
    /// The handle permits reads and rejects writes before calling the driver.
    ReadOnly,
    /// The handle permits reads, writes, inserts and deletes.
    ReadWrite,
}

/// Named transaction policy passed to an adapter.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TransactionSpec {
    name: String,
    mode: TransactionMode,
}
impl TransactionSpec {
    /// Builds a spec with an application-supplied name and mode.
    pub fn new(name: impl Into<String>, mode: TransactionMode) -> Self {
        Self {
            name: name.into(),
            mode,
        }
    }
    /// Application-supplied transaction name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Whether the producer may change rows.
    #[must_use]
    pub const fn mode(&self) -> TransactionMode {
        self.mode
    }
}

/// Static row metadata carried from the typed handle to an adapter.
#[derive(Clone, Copy, Debug)]
pub struct RowDescription {
    /// Table identifier, quoted by the adapter.
    pub table: &'static str,
    /// Columns in codec order.
    pub columns: &'static [&'static str],
    /// Columns in key-argument order.
    pub key_columns: &'static [&'static str],
}

impl RowDescription {
    /// Builds static row metadata from a typed storage row.
    #[must_use]
    pub fn of<T: crate::StorageRow>() -> Self {
        Self {
            table: T::TABLE,
            columns: T::COLUMNS,
            key_columns: T::KEY_COLUMNS,
        }
    }
}

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) fn check_admission(
    mode: TransactionMode,
    aborted: Option<&crate::StorageError>,
    write: bool,
) -> Result<(), crate::StorageError> {
    if let Some(error) = aborted {
        return Err(error.clone());
    }
    if write && mode == TransactionMode::ReadOnly {
        return Err(crate::StorageError::new(
            crate::StorageErrorKind::Other,
            "STO.READ_ONLY_TRANSACTION",
            "transaction is read-only",
            false,
            "Use a read-write transaction to change rows.",
        ));
    }
    Ok(())
}
