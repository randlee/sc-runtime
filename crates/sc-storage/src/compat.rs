//! Temporary adapter surface removed by run-phase-m.waves-wave_2.1.
use crate::codes;
use sc_lint_attributes::sc_lint as sc_record;

pub use sc_error::Error as StorageError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[sc_record(record("REQ-STO-0004"))]
pub enum StorageErrorKind {
    Constraint,
    Timeout,
    Closed,
    Unavailable,
    Conflict,
    SchemaMismatch,
    Other,
}

struct Adapter {
    code: &'static str,
    retryable: bool,
    recovery: String,
}

impl sc_error::Detail for Adapter {
    fn field(&self) -> (&'static str, sc_error::Field) {
        ("adapter_code", self.code.into())
    }
}

#[sc_record(record("REQ-STO-0004"))]
pub fn new(
    kind: StorageErrorKind,
    code: &'static str,
    message: impl Into<String>,
    retryable: bool,
    recovery: impl Into<String>,
) -> StorageError {
    use StorageErrorKind as K;
    let message = message.into();
    let recovery = recovery.into();
    let error = match kind {
        K::Constraint => codes::constraint(&message),
        K::Timeout => codes::timeout(&message),
        K::Closed => codes::closed(&message),
        K::Unavailable => codes::store_unavailable(&message),
        K::Conflict => codes::write_conflict(&message),
        K::SchemaMismatch => codes::schema_mismatch(&message),
        K::Other => codes::other(&message),
    };
    error
        .with_message(format!("{code}: {message}. {recovery}"))
        .with_hint(&recovery)
        .with_detail(Adapter {
            code,
            retryable,
            recovery,
        })
}

#[sc_record(record("REQ-STO-0004"))]
pub trait AdapterError {
    fn adapter_code(&self) -> &'static str;
    fn kind(&self) -> StorageErrorKind;
    fn retryable(&self) -> bool;
    fn recovery(&self) -> &str;
}

impl AdapterError for StorageError {
    fn adapter_code(&self) -> &'static str {
        self.detail::<Adapter>()
            .map_or_else(|| self.code().wire(), |a| a.code)
    }

    fn kind(&self) -> StorageErrorKind {
        use crate::StorageError as S;
        use StorageErrorKind as K;
        match S::of(self) {
            Some(S::Constraint { .. }) => K::Constraint,
            Some(S::Timeout { .. }) => K::Timeout,
            Some(S::Closed { .. }) => K::Closed,
            Some(S::StoreUnavailable { .. }) => K::Unavailable,
            Some(S::WriteConflict { .. }) => K::Conflict,
            Some(S::SchemaMismatch { .. }) => K::SchemaMismatch,
            _ => K::Other,
        }
    }

    fn retryable(&self) -> bool {
        self.detail::<Adapter>().map_or_else(
            || crate::StorageError::of(self).is_some_and(|e| e.retryable()),
            |a| a.retryable,
        )
    }

    fn recovery(&self) -> &str {
        self.detail::<Adapter>()
            .map_or_else(|| self.code().hint(), |a| &a.recovery)
    }
}
