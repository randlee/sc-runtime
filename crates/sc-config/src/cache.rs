//! Synchronous, caller-owned directory snapshots.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use sc_error::Error;

use crate::{DotEnvSource, Resolved, StandardLayers, codes};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Stamp {
    modified: SystemTime,
    len: u64,
    #[cfg(unix)]
    id: (u64, u64),
}

trait FileStamp: Send + Sync {
    fn stamp(&self, path: &Path) -> Result<Option<Stamp>, Error>;
}

struct Files;

impl FileStamp for Files {
    fn stamp(&self, path: &Path) -> Result<Option<Stamp>, Error> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        let failure = |e| codes::read(path.display()).with_source(e);
        let meta = match std::fs::metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(failure(e)),
        };
        Ok(Some(Stamp {
            modified: meta.modified().map_err(failure)?,
            len: meta.len(),
            #[cfg(unix)]
            id: (meta.dev(), meta.ino()),
        }))
    }
}

type Pairs = Arc<[(OsString, OsString)]>;
type Entries = HashMap<PathBuf, Arc<Entry>>;

struct Entry {
    config: Arc<Resolved>,
    dotenv: Pairs,
    paths: Vec<PathBuf>,
    stamps: Vec<Option<Stamp>>,
    loaded: Instant,
}

/// Caller-driven cache shared by its clones. Each lookup checks the standard
/// file candidates and `.env`, including paths missing on the previous read.
/// Unix checks device and inode as well as modification time and length.
/// Windows uses time and length alone. Changes preserving the stamp may go
/// undetected until expiry. Custom sources are reevaluated on rebuild only.
#[derive(Clone)]
pub struct DirectoryCache {
    entries: Arc<Mutex<Entries>>,
    layers: Arc<dyn Fn() -> StandardLayers + Send + Sync>,
    files: Arc<dyn FileStamp>,
    now: Arc<dyn Fn() -> Instant + Send + Sync>,
    ttl: Duration,
    limit: usize,
}

impl DirectoryCache {
    /// Retains up to 64 directories for one hour. The factory must declare
    /// the same stack on each call. It runs on the caller's thread on misses.
    pub fn new(layers: impl Fn() -> StandardLayers + Send + Sync + 'static) -> Self {
        Self::with_limits(layers, Duration::from_secs(3600), 64)
    }

    /// Sets the lifetime from successful load and maximum number of entries.
    /// A zero limit disables retention. Oldest loads are evicted first.
    pub fn with_limits(
        layers: impl Fn() -> StandardLayers + Send + Sync + 'static,
        ttl: Duration,
        limit: usize,
    ) -> Self {
        Self {
            entries: Arc::default(),
            layers: Arc::new(layers),
            files: Arc::new(Files),
            now: Arc::new(Instant::now),
            ttl,
            limit,
        }
    }

    /// Returns a stable snapshot of the configured layers for this project root.
    ///
    /// # Errors
    ///
    /// Returns file, dotenv or resolution errors, including `CFG.SOURCE`
    /// if the files change during both read attempts.
    pub fn get(&self, dir: impl AsRef<Path>) -> Result<Arc<Resolved>, Error> {
        Ok(self.entry(dir.as_ref())?.config.clone())
    }

    /// Returns the captured `.env` pairs in file order, separately from the
    /// standard configuration. Uses the same cached entry as [`Self::get`].
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::get`].
    pub fn dotenv(&self, dir: impl AsRef<Path>) -> Result<Pairs, Error> {
        Ok(self.entry(dir.as_ref())?.dotenv.clone())
    }

    fn lock(&self) -> MutexGuard<'_, Entries> {
        self.entries.lock().unwrap_or_else(|poison| {
            let mut entries = poison.into_inner();
            entries.clear();
            self.entries.clear_poison();
            entries
        })
    }

    fn stamps(&self, paths: &[PathBuf]) -> Result<Vec<Option<Stamp>>, Error> {
        paths.iter().map(|path| self.files.stamp(path)).collect()
    }

    fn entry(&self, dir: &Path) -> Result<Arc<Entry>, Error> {
        // Never hold the map lock while calling a source or doing file I/O.
        let cached = self.lock().get(dir).cloned();
        if let Some(entry) = cached {
            let stamps = self.stamps(&entry.paths);
            if stamps.as_ref().is_ok_and(|s| s == &entry.stamps)
                && (self.now)().duration_since(entry.loaded) < self.ttl
            {
                return Ok(entry);
            }
            let mut entries = self.lock();
            if entries
                .get(dir)
                .is_some_and(|current| Arc::ptr_eq(current, &entry))
            {
                entries.remove(dir);
            }
            stamps?;
        }
        let entry = Arc::new(self.rebuild(dir)?);
        if self.limit > 0 {
            let mut entries = self.lock();
            if entries.len() >= self.limit
                && !entries.contains_key(dir)
                && let Some(oldest) = entries
                    .iter()
                    .min_by_key(|(_, e)| e.loaded)
                    .map(|(k, _)| k.clone())
            {
                entries.remove(&oldest);
            }
            entries
                .entry(dir.to_owned())
                .or_insert_with(|| entry.clone());
        }
        Ok(entry)
    }

    fn rebuild(&self, dir: &Path) -> Result<Entry, Error> {
        let declaration = (self.layers)();
        let mut paths = declaration.for_directory(dir).candidate_paths();
        paths.push(dir.join(".env"));
        for _ in 0..2 {
            let before = self.stamps(&paths)?;
            let read = DotEnvSource::new(dir).and_then(|source| {
                declaration
                    .for_directory(dir)
                    .resolve()
                    .map(|config| (source, config))
            });
            let after = self.stamps(&paths)?;
            if before == after {
                let (source, config) = read?;
                return Ok(Entry {
                    config: Arc::new(config),
                    dotenv: source.into_pairs().into(),
                    paths,
                    stamps: after,
                    loaded: (self.now)(),
                });
            }
        }
        Err(codes::source_failed(
            dir.display(),
            "configuration changed during both reads",
        ))
    }
}

#[cfg(test)]
#[path = "../tests/cache.rs"]
mod tests;
