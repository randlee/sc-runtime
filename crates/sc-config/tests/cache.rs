use super::*;
use crate::test_config::support::{TempDir, environment, write_file};
use crate::{AppName, Layer, LayerSource, Slot, StandardContext};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

#[derive(Clone, Default)]
struct Loads(Arc<AtomicUsize>);

impl Loads {
    fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

impl LayerSource for Loads {
    fn load(&self, _: &Value) -> Result<Option<Layer>, Error> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(None)
    }
}

fn stack(loads: Loads) -> StandardLayers {
    let name = AppName::new("app").unwrap();
    StandardLayers::new(StandardContext::new(name.clone(), vec![name], Vec::new()))
        .insert(Slot::Defaults, loads)
        .project()
}

fn stamp(len: u64) -> Stamp {
    Stamp {
        modified: UNIX_EPOCH,
        len,
        #[cfg(unix)]
        id: (1, 2),
    }
}

#[derive(Default)]
struct Script {
    stamps: Mutex<HashMap<PathBuf, Stamp>>,
    probes: Mutex<Vec<PathBuf>>,
}

impl FileStamp for Script {
    fn stamp(&self, path: &Path) -> Result<Option<Stamp>, Error> {
        self.probes.lock().unwrap().push(path.to_owned());
        Ok(self.stamps.lock().unwrap().get(path).copied())
    }
}

fn fixture() -> (DirectoryCache, Loads, Arc<Script>) {
    let loads = Loads::default();
    let counter = loads.clone();
    let mut cache = DirectoryCache::new(move || stack(counter.clone()));
    let files = Arc::new(Script::default());
    cache.files = files.clone();
    let start = Instant::now();
    cache.now = Arc::new(move || start);
    (cache, loads, files)
}

#[test]
fn hit_checks_all_candidates_without_reading_or_parsing() {
    let dir = TempDir::new();
    let root = dir.path();
    let (cache, loads, files) = fixture();
    let mut paths = stack(loads.clone()).for_directory(root).candidate_paths();
    paths.push(root.join(".env"));
    write_file(root, ".env", "KEY=old");
    files
        .stamps
        .lock()
        .unwrap()
        .insert(root.join(".env"), stamp(7));
    let held = cache.get(root).unwrap();
    write_file(root, ".env", "broken");
    files.probes.lock().unwrap().clear();
    let clone = cache.clone();
    assert!(Arc::ptr_eq(&held, &clone.get(root).unwrap()));
    assert_eq!(*files.probes.lock().unwrap(), paths);
    assert_eq!(
        &*cache.dotenv(root).unwrap(),
        environment(&[("KEY", "old")])
    );
    assert_eq!(loads.count(), 1);
}

fn changed_field(next: Stamp) {
    let dir = TempDir::new();
    let root = dir.path();
    let (cache, loads, files) = fixture();
    let path = root.join(".app/app.json");
    files.stamps.lock().unwrap().insert(path.clone(), stamp(1));
    let first = cache.get(root).unwrap();
    files.stamps.lock().unwrap().insert(path, next);
    assert!(!Arc::ptr_eq(&first, &cache.get(root).unwrap()));
    assert_eq!(loads.count(), 2);
}

#[test]
fn modified_changed() {
    changed_field(Stamp {
        modified: UNIX_EPOCH + Duration::from_secs(1),
        ..stamp(1)
    });
}

#[test]
fn size_changed() {
    changed_field(stamp(2));
}

#[cfg(unix)]
#[test]
fn identity_changed() {
    changed_field(Stamp {
        id: (1, 3),
        ..stamp(1)
    });
}

#[cfg(windows)]
#[test]
fn windows_stamp_uses_time_and_size() {
    let dir = TempDir::new();
    write_file(dir.path(), ".env", "A=1");
    let path = dir.path().join(".env");
    let meta = std::fs::metadata(&path).unwrap();
    assert_eq!(
        Files.stamp(&path).unwrap(),
        Some(Stamp {
            modified: meta.modified().unwrap(),
            len: 3
        })
    );
}

#[test]
fn appearance_and_removal_rebuild_only_the_requested_directory() {
    let (a, b) = (TempDir::new(), TempDir::new());
    let (cache, loads, files) = fixture();
    let old = cache.get(a.path()).unwrap();
    let other = cache.get(b.path()).unwrap();
    let folder = a.path().join(".app");
    let path = folder.join("app.json");
    std::fs::create_dir(&folder).unwrap();
    write_file(&folder, "app.json", r#"{"key":"added"}"#);
    files.stamps.lock().unwrap().insert(path.clone(), stamp(2));
    let added = cache.get(a.path()).unwrap();
    assert_eq!(added.value, json!({"key":"added"}));
    std::fs::remove_file(&path).unwrap();
    files.stamps.lock().unwrap().remove(&path);
    assert_eq!(cache.get(a.path()).unwrap().value, json!({}));
    assert_eq!(added.value, json!({"key":"added"}));
    assert_eq!(old.value, json!({}));
    assert!(Arc::ptr_eq(&other, &cache.get(b.path()).unwrap()));
    assert_eq!(loads.count(), 4);
}

#[test]
fn expires_at_one_hour_even_after_a_hit() {
    let dir = TempDir::new();
    let (mut cache, loads, _) = fixture();
    let start = Instant::now();
    let seconds = Arc::new(AtomicUsize::new(0));
    let tick = seconds.clone();
    cache.now = Arc::new(move || start + Duration::from_secs(tick.load(Ordering::Relaxed) as u64));
    let initial = cache.get(dir.path()).unwrap();
    seconds.store(3599, Ordering::Relaxed);
    assert!(Arc::ptr_eq(&initial, &cache.get(dir.path()).unwrap()));
    seconds.store(3600, Ordering::Relaxed);
    assert!(!Arc::ptr_eq(&initial, &cache.get(dir.path()).unwrap()));
    assert_eq!(loads.count(), 2);
}

#[test]
fn retention_never_exceeds_the_configured_limit() {
    let dir = TempDir::new();
    for limit in [0, 1, 2] {
        let cache =
            DirectoryCache::with_limits(|| stack(Loads::default()), Duration::from_secs(60), limit);
        for i in 1..=4 {
            let root = dir.path().join(i.to_string());
            std::fs::create_dir_all(&root).unwrap();
            cache.get(root).unwrap();
            assert_eq!(cache.lock().len(), limit.min(i));
        }
    }
}

#[test]
fn poison_discards_the_entry_then_recovers() {
    let (cache, loads, _) = fixture();
    let dir = TempDir::new();
    let initial = cache.get(dir.path()).unwrap();
    let entries = cache.entries.clone();
    let result = std::panic::catch_unwind(move || {
        let _guard = entries.lock().unwrap();
        panic!("poison entries");
    });
    assert!(result.is_err());
    assert!(cache.entries.is_poisoned());
    let fresh = cache.get(dir.path()).unwrap();
    assert!(!Arc::ptr_eq(&initial, &fresh));
    assert!(Arc::ptr_eq(&fresh, &cache.get(dir.path()).unwrap()));
    assert_eq!(loads.count(), 2);
}

// Change the file at the post-read stamp, while the first result is still private.
struct ReplacingFile {
    checks: AtomicUsize,
    twice: bool,
}

impl FileStamp for ReplacingFile {
    fn stamp(&self, path: &Path) -> Result<Option<Stamp>, Error> {
        if !path.ends_with("app.json") {
            return Ok(None);
        }
        let check = self.checks.fetch_add(1, Ordering::Relaxed);
        let revision = match check {
            0 => 1,
            1 => {
                std::fs::write(path, r#"{"left":2,"right":2}"#).unwrap();
                2
            }
            2 => 2,
            3 if self.twice => {
                std::fs::write(path, r#"{"left":3,"right":3}"#).unwrap();
                3
            }
            _ if self.twice => 3,
            _ => 2,
        };
        Ok(Some(stamp(revision)))
    }
}

fn changing(twice: bool) -> (TempDir, DirectoryCache, Loads) {
    let dir = TempDir::new();
    let folder = dir.path().join(".app");
    std::fs::create_dir(&folder).unwrap();
    write_file(&folder, "app.json", r#"{"left":1,"right":1}"#);
    let (mut cache, loads, _) = fixture();
    cache.files = Arc::new(ReplacingFile {
        checks: AtomicUsize::new(0),
        twice,
    });
    (dir, cache, loads)
}

#[test]
fn change_during_read_retries_once_and_publishes_a_complete_version() {
    let (dir, cache, loads) = changing(false);
    let current = cache.get(dir.path()).unwrap();
    assert_eq!(current.value, json!({"left":2,"right":2}));
    assert!(Arc::ptr_eq(&current, &cache.get(dir.path()).unwrap()));
    assert_eq!(loads.count(), 2);
}

#[test]
fn second_mismatch_publishes_nothing_and_the_next_request_rebuilds() {
    let (dir, cache, loads) = changing(true);
    assert_eq!(
        cache.get(dir.path()).unwrap_err().code(),
        codes::SOURCE_FAILED
    );
    assert_eq!(loads.count(), 2);
    assert!(cache.lock().is_empty());
    assert_eq!(
        cache.get(dir.path()).unwrap().value,
        json!({"left":3,"right":3})
    );
    assert_eq!(loads.count(), 3);
}

#[test]
fn dotenv_reload_failure_does_not_cache_the_error_or_serve_stale_pairs() {
    let dir = TempDir::new();
    let root = dir.path();
    let (cache, _, files) = fixture();
    assert!(cache.dotenv(root).unwrap().is_empty());
    write_file(root, ".env", "broken");
    files
        .stamps
        .lock()
        .unwrap()
        .insert(root.join(".env"), stamp(6));
    assert_eq!(cache.dotenv(root).unwrap_err().code(), codes::PARSE);
    assert!(cache.lock().is_empty());
    write_file(root, ".env", "OK=yes");
    assert_eq!(&*cache.dotenv(root).unwrap(), environment(&[("OK", "yes")]));
}

#[test]
fn real_files_track_the_dotenv_and_project_in_one_entry() {
    fn shareable<T: Send + Sync>() {}
    shareable::<DirectoryCache>();
    let dir = TempDir::new();
    let root = dir.path();
    let folder = root.join(".app");
    std::fs::create_dir(&folder).unwrap();
    let loads = Loads::default();
    let counter = loads.clone();
    let cache = DirectoryCache::new(move || stack(counter.clone()));
    write_file(&folder, "app.json", r#"{"v":1}"#);
    let held = cache.get(root).unwrap();
    write_file(root, ".env", "KEY=first");
    assert_eq!(
        &*cache.dotenv(root).unwrap(),
        environment(&[("KEY", "first")])
    );
    // Size changes even if the filesystem reports identical timestamps.
    write_file(&folder, "app.json", r#"{"v":222}"#);
    assert_eq!(cache.get(root).unwrap().value, json!({"v":222}));
    assert_eq!(held.value, json!({"v":1}));
    assert_eq!(loads.count(), 3);
}
