//! Atomic writes of one configuration layer.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use crate::{ConfigError, formats};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

/// Serialize one configuration value and atomically replace `path`.
///
/// The path extension selects JSON, YAML or TOML as for [`crate::FileSource`].
/// Unknown extensions use JSON. TOML requires an object root and no nulls.
///
/// # Errors
///
/// Returns [`ConfigError::UnsupportedFormat`] for a disabled format and
/// [`ConfigError::Write`] if serialization, writing or replacement fails.
pub fn write_file(path: &Path, value: &Value) -> Result<(), ConfigError> {
    let content = formats::serialize(path, value)?;
    replace_with(path, |file| file.write_all(content.as_bytes()))
}

fn replace_with(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), ConfigError> {
    let error = |error: io::Error| ConfigError::Write {
        path: path.to_owned(),
        message: error.to_string(),
    };
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (temp_path, mut file) = create_temp(parent).map_err(error)?;
    let result = write(&mut file).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(&temp_path, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result.map_err(error)
}

fn create_temp(parent: &Path) -> io::Result<(PathBuf, File)> {
    loop {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".sc-config-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::replace_with;
    use crate::test_config::support::TempDir;
    use std::io::{self, Write};

    #[test]
    fn failed_write_after_temp_creation_preserves_original_and_cleans_up() {
        let dir = TempDir::new();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "original").unwrap();
        let error = replace_with(&path, |file| {
            file.write_all(b"partial")?;
            Err(io::Error::other("controlled write failure"))
        })
        .unwrap_err();
        assert_eq!(error.code(), "CFG.WRITE");
        assert!(error.to_string().contains("settings.json"));
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
