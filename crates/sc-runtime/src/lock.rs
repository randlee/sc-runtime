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
    prepare_root(root)?;
    let path = root.join(LOCK_FILE);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|err| RuntimeError::instance_failed(err.to_string()))?;
    match file.try_lock() {
        Ok(()) => Ok(InstanceLock { _file: file }),
        Err(std::fs::TryLockError::WouldBlock) => Err(RuntimeError::lock_held(None)),
        Err(std::fs::TryLockError::Error(error)) => {
            Err(RuntimeError::instance_failed(error.to_string()))
        }
    }
}

fn prepare_root(root: &Path) -> Result<(), RuntimeError> {
    if root.exists() && !root.is_dir() {
        return Err(RuntimeError::instance_failed(format!(
            "{} exists and is not a directory",
            root.display()
        )));
    }
    std::fs::create_dir_all(root).map_err(|err| RuntimeError::instance_failed(err.to_string()))
}
