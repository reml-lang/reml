//! レジストリ保存領域へのアトミックな書き込み、ロック、容量整理。
#[cfg(test)]
use super::remote_io::{REMOTE_REGISTRY_BACKOFF_BASE_MS, REMOTE_REGISTRY_MAX_ATTEMPTS};

use std::{
    fs::{self, OpenOptions},
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use uuid::Uuid;
pub(super) const REMOTE_REGISTRY_CACHE_MAX_ENTRIES: usize = 16;

pub(super) struct RemoteRegistryCacheLock {
    path: PathBuf,
}

impl Drop for RemoteRegistryCacheLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(super) fn write_remote_cache_file(
    cache_dir: &Path,
    relative_path: &Path,
    bytes: &[u8],
) -> io::Result<()> {
    let path = cache_dir.join(relative_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("{}.tmp", Uuid::new_v4().simple()));
    fs::write(&temporary, bytes)?;
    fs::rename(temporary, path)
}

pub(super) fn remote_registry_cache_dir(
    project_root: &Path,
    upstream: &str,
    plugin_ref: &str,
) -> PathBuf {
    let remote_cache_id = Uuid::new_v5(
        &Uuid::NAMESPACE_URL,
        format!("{upstream}|{plugin_ref}").as_bytes(),
    );
    project_root
        .join(".reml")
        .join("plugins")
        .join("remote")
        .join(remote_cache_id.to_string())
}

pub(super) fn acquire_remote_registry_cache_lock(
    cache_dir: &Path,
) -> Result<RemoteRegistryCacheLock, Box<dyn std::error::Error>> {
    let path = cache_dir.join(".materialize.lock");
    for _ in 0..100 {
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(RemoteRegistryCacheLock { path }),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(error.into()),
        }
    }
    Err("registry.cache.concurrent_timeout: cache materialization lock timed out".into())
}

pub(super) fn evict_remote_registry_cache(
    remote_root: &Path,
    current: &Path,
    max_entries: usize,
) -> io::Result<()> {
    let mut entries = fs::read_dir(remote_root)?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| {
            let modified = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            (modified, entry.path())
        })
        .collect::<Vec<_>>();
    entries.sort_by_key(|(modified, _)| *modified);
    let remove_count = entries.len().saturating_sub(max_entries);
    for (_, path) in entries
        .into_iter()
        .filter(|(_, path)| path != current && !path.join(".materialize.lock").exists())
        .take(remove_count)
    {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod remote_registry_operational_tests {
    use super::*;

    #[test]
    fn accepted_snapshot_file_can_be_replaced_atomically() {
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("entry");
        fs::create_dir_all(&cache).unwrap();
        let relative = Path::new("accepted.json");
        write_remote_cache_file(&cache, relative, br#"{"version":1}"#).unwrap();
        write_remote_cache_file(&cache, relative, br#"{"version":2}"#).unwrap();
        assert_eq!(fs::read(cache.join(relative)).unwrap(), br#"{"version":2}"#);
        assert_eq!(cache.read_dir().unwrap().count(), 1);
    }

    #[test]
    fn cache_lock_and_eviction_are_bounded_and_preserve_the_current_entry() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("remote");
        fs::create_dir_all(&root).unwrap();
        let current = root.join("current");
        for name in ["old-a", "old-b", "current"] {
            fs::create_dir(root.join(name)).unwrap();
        }
        let lock = acquire_remote_registry_cache_lock(&current).unwrap();
        assert!(current.join(".materialize.lock").is_file());
        drop(lock);
        assert!(!current.join(".materialize.lock").exists());
        evict_remote_registry_cache(&root, &current, 2).unwrap();
        assert!(current.is_dir());
        assert_eq!(
            fs::read_dir(&root)
                .unwrap()
                .filter_map(Result::ok)
                .filter(|entry| entry.path().is_dir())
                .count(),
            2
        );
        assert_eq!(REMOTE_REGISTRY_MAX_ATTEMPTS, 3);
        assert_eq!(REMOTE_REGISTRY_BACKOFF_BASE_MS, 20);
    }
}
