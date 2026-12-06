//! Non-blocking exclusive lock on `<instance-root>/daemon.lock`.

use crate::constants::LOCK_FILE;
use std::fs::{File, OpenOptions};
use std::path::Path;

use crate::error::RuntimeError;

/// Holds `daemon.lock` until dropped. The lock file stays on disk.
pub(crate) struct InstanceLock {
    _file: File,
}

/// Creates the instance root when it is missing and try-locks `daemon.lock`.
///
/// Called only from startup, before the stores closure. A file at `root` is
/// [`crate::RuntimeErrorKind::InstanceFailed`]. Lock contention is
/// [`crate::RuntimeErrorKind::LockHeld`] and does not wait.
pub(crate) fn acquire(root: &Path) -> Result<InstanceLock, RuntimeError> {
    std::fs::create_dir_all(root)
        .map_err(|error| RuntimeError::instance_failed_at("create instance root", root, error))?;
    let path = root.join(LOCK_FILE);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| RuntimeError::instance_failed_at("open instance lock", &path, error))?;
    match file.try_lock() {
        Ok(()) => Ok(InstanceLock { _file: file }),
        Err(std::fs::TryLockError::WouldBlock) => Err(RuntimeError::lock_held()),
        Err(std::fs::TryLockError::Error(error)) => Err(RuntimeError::instance_failed_at(
            "lock instance file",
            &path,
            error,
        )),
    }
}

#[cfg(all(test, feature = "test-util"))]
mod tests {
    use super::*;

    #[test]
    fn opening_a_directory_as_lock_reports_operation_path_and_os_source() {
        let root = tempfile::tempdir().expect("root");
        let path = root.path().join(LOCK_FILE);
        std::fs::create_dir(&path).expect("directory at lock path");
        let error = match acquire(root.path()) {
            Ok(_) => panic!("directory cannot be a lock file"),
            Err(error) => error,
        };
        let cause = error.cause().expect("cause");
        assert!(cause.contains("open instance lock"));
        assert!(cause.contains(&path.display().to_string()));
        assert!(
            std::error::Error::source(&error)
                .and_then(|source| source.downcast_ref::<std::io::Error>())
                .and_then(std::io::Error::raw_os_error)
                .is_some()
        );
    }
}
