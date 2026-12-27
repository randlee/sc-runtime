include!("copied/shared_db_support.rs");
use rusqlite::{Connection, Error as RusqliteError};
use sc_storage::compat::StorageError;
use std::path::PathBuf;

mod native_target {
    use super::PathBuf;
    include!("copied/native_target.rs");
}

// The application port also constructs named memory databases in production;
// the copied native target keeps its original test-only memory variant.
#[derive(Debug, Clone)]
pub(crate) enum SharedDbTarget {
    Native(native_target::SharedDbTarget),
    #[cfg(not(test))]
    Memory {
        uri: String,
    },
}
pub(crate) enum TargetLocation<'a> {
    File(&'a PathBuf),
    Memory(&'a str),
}
impl SharedDbTarget {
    pub(crate) fn file(path: PathBuf) -> Self {
        Self::Native(native_target::SharedDbTarget::Path(path))
    }
    pub(crate) fn memory(uri: String) -> Self {
        #[cfg(test)]
        {
            Self::Native(native_target::SharedDbTarget::InMemory { uri })
        }
        #[cfg(not(test))]
        {
            Self::Memory { uri }
        }
    }
    pub(crate) fn location(&self) -> TargetLocation<'_> {
        match self {
            Self::Native(native_target::SharedDbTarget::Path(path)) => TargetLocation::File(path),
            #[cfg(test)]
            Self::Native(native_target::SharedDbTarget::InMemory { uri }) => {
                TargetLocation::Memory(uri)
            }
            #[cfg(not(test))]
            Self::Memory { uri } => TargetLocation::Memory(uri),
        }
    }
    pub(crate) fn is_memory(&self) -> bool {
        matches!(self.location(), TargetLocation::Memory(_))
    }
    pub(crate) fn display(&self) -> String {
        match self {
            Self::Native(target) => target.display(),
            #[cfg(not(test))]
            Self::Memory { uri } => uri.clone(),
        }
    }
}

pub(crate) fn sqlite_open_error(target: &SharedDbTarget, source: RusqliteError) -> StorageError {
    sqlite_phase_error(
        target,
        "failed to open sqlite database",
        source,
        crate::constants::CODE_OPEN,
    )
}

pub(crate) fn sqlite_error(
    target: &SharedDbTarget,
    message: impl Into<String>,
    source: RusqliteError,
) -> StorageError {
    sqlite_phase_error(target, message, source, crate::constants::CODE_SQLITE)
}

pub(crate) fn sqlite_phase_error(
    target: &SharedDbTarget,
    message: impl Into<String>,
    source: RusqliteError,
    code: &'static str,
) -> StorageError {
    crate::error::failure(
        crate::error::sqlite_kind(&source),
        code,
        format!("{} ({}): {source}", message.into(), target.display()),
    )
    .with_source(source)
}
