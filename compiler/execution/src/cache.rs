//! Content-addressed cache contract for compiling and running programs.

use reml_contracts::build::RuntimeProfileSelection;
use reml_contracts::execution::ExecutionDiagnostic;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

pub(crate) const WINDOWS_PCRE2_DLL: &str = "pcre2-8.dll";

pub(crate) fn sync_file(path: &Path) -> io::Result<()> {
    fs::OpenOptions::new()
        .read(true)
        .write(cfg!(windows))
        .open(path)?
        .sync_all()
}

#[cfg(not(windows))]
pub(crate) fn sync_directory(path: &Path) -> io::Result<()> {
    fs::File::open(path)?.sync_all()
}

#[cfg(windows)]
pub(crate) fn sync_directory(_path: &Path) -> io::Result<()> {
    // On Windows, sync each file before publication.
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CacheInputFile {
    pub role: String,
    pub path: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CompileCacheFingerprint {
    pub compiler_version: String,
    pub backend_version: String,
    pub runtime_version: String,
    pub mir_schema_version: String,
    pub runtime_abi_version: u32,
    pub stdlib_revision: String,
    pub target: String,
    pub cpu_features: Vec<String>,
    pub optimization: String,
    pub debug: bool,
    pub sanitizer: Option<String>,
    pub plugin_identities: Vec<String>,
    pub compile_environment: Vec<(String, String)>,
    pub native_library_identities: Vec<String>,
    pub inputs: Vec<CacheInputFile>,
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    io::copy(&mut file, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn fingerprint_file(role: impl Into<String>, path: &Path) -> io::Result<CacheInputFile> {
    let canonical = fs::canonicalize(path)?;
    Ok(CacheInputFile {
        role: role.into(),
        path: canonical.to_string_lossy().into_owned(),
        sha256: sha256_file(&canonical)?,
    })
}

pub fn fingerprint_bytes(
    role: impl Into<String>,
    logical_path: impl Into<String>,
    content: &[u8],
) -> CacheInputFile {
    CacheInputFile {
        role: role.into(),
        path: logical_path.into(),
        sha256: sha256_bytes(content),
    }
}

impl CompileCacheFingerprint {
    pub fn key(&self) -> String {
        let mut canonical = self.clone();
        canonical.cpu_features.sort();
        canonical.cpu_features.dedup();
        canonical.plugin_identities.sort();
        canonical.plugin_identities.dedup();
        let encoded = serde_json::to_vec(&canonical).expect("cache fingerprint must serialize");
        sha256_bytes(&encoded)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CacheEntryManifest {
    #[serde(default)]
    pub format_version: u32,
    pub key: String,
    pub executable: String,
    pub created_unix_seconds: u64,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pcre2_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) config: Option<CachedConfigResult>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) runtime_profiles: Vec<RuntimeProfileSelection>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct CachedConfigResult {
    pub audit: serde_json::Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<ExecutionDiagnostic>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CacheLookupStatus {
    Hit(PathBuf),
    Miss,
    Corrupt(CacheCorruption),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CacheCorruption {
    Manifest(String),
    FingerprintMismatch,
    ArtifactIdentity(String),
    ContentMismatch,
}

impl CacheCorruption {
    pub fn diagnostic_code(&self) -> &'static str {
        match self {
            Self::Manifest(_) => "execution.cache.manifest_corrupt",
            Self::FingerprintMismatch => "execution.cache.fingerprint_mismatch",
            Self::ArtifactIdentity(_) => "execution.cache.artifact_identity_invalid",
            Self::ContentMismatch => "execution.cache.content_corrupt",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompileCache {
    root: PathBuf,
}

impl CompileCache {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn lookup_executable(&self, key: &str) -> io::Result<Option<PathBuf>> {
        match self.lookup_executable_status(key)? {
            CacheLookupStatus::Hit(path) => Ok(Some(path)),
            CacheLookupStatus::Miss => Ok(None),
            CacheLookupStatus::Corrupt(reason) => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                reason.diagnostic_code(),
            )),
        }
    }

    pub fn lookup_executable_status(&self, key: &str) -> io::Result<CacheLookupStatus> {
        let entry = self.root.join(key);
        let manifest_path = entry.join("complete.json");
        if !manifest_path.is_file() {
            return Ok(CacheLookupStatus::Miss);
        }
        let manifest: CacheEntryManifest = match serde_json::from_slice(&fs::read(manifest_path)?) {
            Ok(value) => value,
            Err(error) => {
                return Ok(CacheLookupStatus::Corrupt(CacheCorruption::Manifest(
                    error.to_string(),
                )))
            }
        };
        if manifest.format_version != 1 {
            return Ok(CacheLookupStatus::Corrupt(CacheCorruption::Manifest(
                format!("unsupported format version {}", manifest.format_version),
            )));
        }
        if manifest.key != key {
            return Ok(CacheLookupStatus::Corrupt(
                CacheCorruption::FingerprintMismatch,
            ));
        }
        let relative = Path::new(&manifest.executable);
        if relative.is_absolute() || relative.components().count() != 1 {
            return Ok(CacheLookupStatus::Corrupt(
                CacheCorruption::ArtifactIdentity("executable path is not a basename".into()),
            ));
        }
        let executable = entry.join(relative);
        let metadata = match fs::symlink_metadata(&executable) {
            Ok(value) => value,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(CacheLookupStatus::Corrupt(
                    CacheCorruption::ArtifactIdentity("artifact is missing".into()),
                ))
            }
            Err(error) => return Err(error),
        };
        if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
            return Ok(CacheLookupStatus::Corrupt(
                CacheCorruption::ArtifactIdentity(
                    "artifact is not a regular non-symlink file".into(),
                ),
            ));
        }
        let canonical_root = fs::canonicalize(&self.root)?;
        let canonical_entry = fs::canonicalize(&entry)?;
        let canonical_executable = fs::canonicalize(&executable)?;
        if !canonical_entry.starts_with(&canonical_root)
            || !canonical_executable.starts_with(&canonical_entry)
        {
            return Ok(CacheLookupStatus::Corrupt(
                CacheCorruption::ArtifactIdentity("artifact escapes cache root".into()),
            ));
        }
        let digest = sha256_file(&canonical_executable)?;
        if digest != manifest.sha256 {
            return Ok(CacheLookupStatus::Corrupt(CacheCorruption::ContentMismatch));
        }
        let mut size_bytes = metadata.len();
        if let Some(digest) = manifest.pcre2_sha256 {
            let dll = canonical_entry.join(WINDOWS_PCRE2_DLL);
            match fs::symlink_metadata(&dll) {
                Ok(metadata) if metadata.file_type().is_file() => size_bytes += metadata.len(),
                Ok(_) => {
                    return Ok(CacheLookupStatus::Corrupt(
                        CacheCorruption::ArtifactIdentity(format!(
                            "{WINDOWS_PCRE2_DLL} is not a regular file"
                        )),
                    ));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    return Ok(CacheLookupStatus::Corrupt(
                        CacheCorruption::ArtifactIdentity(format!(
                            "{WINDOWS_PCRE2_DLL} is missing"
                        )),
                    ));
                }
                Err(error) => return Err(error),
            }
            if sha256_file(&dll)? != digest {
                return Ok(CacheLookupStatus::Corrupt(CacheCorruption::ContentMismatch));
            }
        }
        if size_bytes != manifest.size_bytes {
            return Ok(CacheLookupStatus::Corrupt(CacheCorruption::ContentMismatch));
        }
        Ok(CacheLookupStatus::Hit(executable))
    }

    pub fn publish_executable(&self, key: &str, executable: &Path) -> io::Result<PathBuf> {
        self.publish_with_pcre2(key, executable, None, None, Vec::new())
    }

    pub(crate) fn metadata(&self, key: &str) -> Option<CacheEntryManifest> {
        let bytes = fs::read(self.root.join(key).join("complete.json")).ok()?;
        let manifest: CacheEntryManifest = serde_json::from_slice(&bytes).ok()?;
        (manifest.key == key).then_some(manifest)
    }

    pub(crate) fn publish_with_pcre2(
        &self,
        key: &str,
        executable: &Path,
        pcre2: Option<&Path>,
        config: Option<CachedConfigResult>,
        runtime_profiles: Vec<RuntimeProfileSelection>,
    ) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.root)?;
        let _lock = CacheLock::acquire(&self.root, key, Duration::from_secs(30))?;
        if let Some(hit) = self.lookup_executable(key)? {
            return Ok(hit);
        }
        let temporary = tempfile::Builder::new()
            .prefix(&format!(".tmp-{key}-"))
            .tempdir_in(&self.root)?;
        let program = if cfg!(windows) {
            "program.exe"
        } else {
            "program"
        };
        let destination = temporary.path().join(program);
        let publish_result = (|| {
            fs::copy(executable, &destination)?;
            sync_file(&destination)?;
            let mut size_bytes = fs::metadata(&destination)?.len();
            let pcre2_sha256 = pcre2
                .map(|path| {
                    let destination = temporary.path().join(WINDOWS_PCRE2_DLL);
                    fs::copy(path, &destination)?;
                    sync_file(&destination)?;
                    size_bytes += fs::metadata(&destination)?.len();
                    sha256_file(&destination)
                })
                .transpose()?;
            let manifest = CacheEntryManifest {
                format_version: 1,
                key: key.into(),
                executable: program.into(),
                created_unix_seconds: SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
                size_bytes,
                sha256: sha256_file(&destination)?,
                pcre2_sha256,
                config,
                runtime_profiles,
            };
            let manifest_path = temporary.path().join("complete.json");
            fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest)?)?;
            sync_file(&manifest_path)?;
            sync_directory(temporary.path())?;
            fs::rename(temporary.path(), self.root.join(key))?;
            sync_directory(&self.root)?;
            Ok(self.root.join(key).join(program))
        })();
        publish_result
    }

    pub fn inspect(&self) -> io::Result<Vec<CacheEntryManifest>> {
        let mut entries = Vec::new();
        if !self.root.is_dir() {
            return Ok(entries);
        }
        for item in fs::read_dir(&self.root)? {
            let path = item?.path().join("complete.json");
            if path.is_file() {
                if let Ok(manifest) = serde_json::from_slice(&fs::read(path)?) {
                    entries.push(manifest);
                }
            }
        }
        entries.sort_by(|left, right| left.key.cmp(&right.key));
        Ok(entries)
    }

    pub fn prune_older_than(&self, max_age: Duration) -> io::Result<usize> {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut removed = 0;
        for entry in self.inspect()? {
            if now.saturating_sub(entry.created_unix_seconds) > max_age.as_secs() {
                let path = self.root.join(&entry.key);
                if path.starts_with(&self.root) && path.is_dir() {
                    fs::remove_dir_all(path)?;
                    removed += 1;
                }
            }
        }
        Ok(removed)
    }

    /// Removes stale entries under `incremental/frontend/modules/v1` and `incremental/cgu/cgu/v1`.
    pub fn prune_incremental_older_than(&self, max_age: Duration) -> io::Result<usize> {
        let now = SystemTime::now();
        let mut removed = 0;
        for rel in [
            Path::new("incremental").join("frontend").join("modules").join("v1"),
            Path::new("incremental").join("cgu").join("cgu").join("v1"),
        ] {
            let bucket = self.root.join(rel);
            if !bucket.is_dir() {
                continue;
            }
            for item in fs::read_dir(&bucket)? {
                let path = item?.path();
                if !path.is_dir() || !path.starts_with(&bucket) {
                    continue;
                }
                // The manifest of a checked module records when it was last used.
                let modified = fs::metadata(path.join("complete.json"))
                    .or_else(|_| fs::metadata(&path))
                    .and_then(|meta| meta.modified());
                let is_stale = modified
                    .ok()
                    .and_then(|mtime| now.duration_since(mtime).ok())
                    .is_some_and(|age| age > max_age);
                if is_stale {
                    fs::remove_dir_all(path)?;
                    removed += 1;
                }
            }
        }
        Ok(removed)
    }

    pub fn total_size_bytes(&self) -> io::Result<u64> {
        Ok(self
            .inspect()?
            .into_iter()
            .map(|entry| entry.size_bytes)
            .sum())
    }

    pub fn prune_to_size(&self, max_bytes: u64) -> io::Result<usize> {
        let mut entries = self.inspect()?;
        let mut total: u64 = entries.iter().map(|entry| entry.size_bytes).sum();
        entries.sort_by_key(|entry| entry.created_unix_seconds);
        let mut removed = 0;
        for entry in entries {
            if total <= max_bytes {
                break;
            }
            let path = self.root.join(&entry.key);
            if path.starts_with(&self.root) && path.is_dir() {
                fs::remove_dir_all(path)?;
                total = total.saturating_sub(entry.size_bytes);
                removed += 1;
            }
        }
        Ok(removed)
    }
}

struct CacheLock {
    path: PathBuf,
}

impl CacheLock {
    fn acquire(root: &Path, key: &str, timeout: Duration) -> io::Result<Self> {
        let path = root.join(format!(".lock-{key}"));
        let deadline = Instant::now() + timeout;
        loop {
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    if Instant::now() >= deadline {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "cache lock timeout",
                        ));
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for CacheLock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_entry_becomes_visible_only_after_the_complete_marker() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("built-program");
        fs::write(&source, b"binary").unwrap();
        let cache = CompileCache::new(root.path().join("cache"));
        assert!(cache.lookup_executable("abc").unwrap().is_none());
        let published = cache.publish_executable("abc", &source).unwrap();
        assert_eq!(fs::read(published).unwrap(), b"binary");
        assert_eq!(cache.inspect().unwrap().len(), 1);
    }

    #[test]
    fn cache_lookup_rejects_content_changed_after_publication() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("built-program");
        fs::write(&source, b"trusted").unwrap();
        let cache = CompileCache::new(root.path().join("cache"));
        let published = cache.publish_executable("content", &source).unwrap();
        fs::write(&published, b"tampered").unwrap();

        assert_eq!(
            cache.lookup_executable_status("content").unwrap(),
            CacheLookupStatus::Corrupt(CacheCorruption::ContentMismatch)
        );
    }

    #[test]
    fn cache_lookup_checks_bundled_dll_content_and_existence() {
        let root = tempfile::tempdir().unwrap();
        let executable = root.path().join("built-program");
        let dependency = root.path().join("built-pcre2");
        fs::write(&executable, b"program").unwrap();
        fs::write(&dependency, b"library").unwrap();
        let cache = CompileCache::new(root.path().join("cache"));
        let published = cache
            .publish_with_pcre2("runtime", &executable, Some(&dependency), None, Vec::new())
            .unwrap();
        let dll = published.with_file_name(WINDOWS_PCRE2_DLL);

        assert_eq!(cache.lookup_executable("runtime").unwrap(), Some(published));
        assert_eq!(fs::read(&dll).unwrap(), b"library");
        assert_eq!(cache.total_size_bytes().unwrap(), 14);
        fs::write(&dll, b"changed").unwrap();
        assert_eq!(
            cache.lookup_executable_status("runtime").unwrap(),
            CacheLookupStatus::Corrupt(CacheCorruption::ContentMismatch)
        );
        fs::remove_file(&dll).unwrap();
        assert!(matches!(
            cache.lookup_executable_status("runtime").unwrap(),
            CacheLookupStatus::Corrupt(CacheCorruption::ArtifactIdentity(_))
        ));
    }

    #[test]
    fn cache_lookup_rejects_a_modified_manifest_key() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("built-program");
        fs::write(&source, b"trusted").unwrap();
        let cache = CompileCache::new(root.path().join("cache"));
        cache.publish_executable("expected", &source).unwrap();
        let manifest_path = cache.root().join("expected/complete.json");
        let mut manifest: CacheEntryManifest =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        manifest.key = "forged".into();
        fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();

        assert_eq!(
            cache.lookup_executable_status("expected").unwrap(),
            CacheLookupStatus::Corrupt(CacheCorruption::FingerprintMismatch)
        );
    }

    #[cfg(unix)]
    #[test]
    fn cache_lookup_rejects_artifacts_replaced_with_symlinks() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("built-program");
        let outside = root.path().join("outside-program");
        fs::write(&source, b"trusted").unwrap();
        fs::write(&outside, b"trusted").unwrap();
        let cache = CompileCache::new(root.path().join("cache"));
        let published = cache.publish_executable("symlink", &source).unwrap();
        fs::remove_file(&published).unwrap();
        symlink(&outside, &published).unwrap();

        assert!(matches!(
            cache.lookup_executable_status("symlink").unwrap(),
            CacheLookupStatus::Corrupt(CacheCorruption::ArtifactIdentity(_))
        ));
    }

    #[test]
    fn file_fingerprint_has_the_same_sha256_across_reads() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("input");
        let bytes = vec![b'x'; 100_000];
        fs::write(&path, &bytes).unwrap();

        let fingerprint = fingerprint_file("artifact", &path).unwrap();
        assert_eq!(fingerprint.sha256, sha256_bytes(&bytes));
        assert_eq!(
            fingerprint.sha256,
            "d69e68988157833272305aaf21f453c800346e8a3640db6578e260215542e5d4"
        );
    }

    #[test]
    fn fingerprint_changes_when_input_or_abi_changes() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let mut value = CompileCacheFingerprint {
            compiler_version: "1".into(),
            backend_version: "1".into(),
            runtime_version: "1".into(),
            mir_schema_version: "m1".into(),
            runtime_abi_version: 1,
            stdlib_revision: "s1".into(),
            target: "host".into(),
            cpu_features: Vec::new(),
            optimization: "0".into(),
            debug: false,
            sanitizer: None,
            plugin_identities: Vec::new(),
            compile_environment: Vec::new(),
            native_library_identities: Vec::new(),
            inputs: Vec::new(),
        };
        let initial = value.key();
        value.runtime_abi_version = 2;
        assert_ne!(initial, value.key());
        let abi_key = value.key();
        value.target = "other-target".into();
        assert_ne!(abi_key, value.key());
        let target_key = value.key();
        value.plugin_identities.push("plugin@sha256:123".into());
        assert_ne!(target_key, value.key());
    }

    #[test]
    fn fingerprint_ignores_set_order_and_identical_duplicates() {
        let base = CompileCacheFingerprint {
            compiler_version: "1".into(),
            backend_version: "1".into(),
            runtime_version: "1".into(),
            mir_schema_version: "m1".into(),
            runtime_abi_version: 1,
            stdlib_revision: "s1".into(),
            target: "host".into(),
            cpu_features: vec!["neon".into(), "aes".into()],
            optimization: "2".into(),
            debug: false,
            sanitizer: None,
            plugin_identities: vec!["beta@sha256:2".into(), "alpha@sha256:1".into()],
            compile_environment: vec![("LANG".into(), "C".into())],
            native_library_identities: Vec::new(),
            inputs: Vec::new(),
        };
        let mut reordered = base.clone();
        reordered.cpu_features.reverse();
        reordered.cpu_features.push("aes".into());
        reordered.plugin_identities.reverse();
        reordered.plugin_identities.push("alpha@sha256:1".into());

        assert_eq!(base.key(), reordered.key());
    }

    #[test]
    fn fingerprint_distinguishes_semantically_different_set_members() {
        let mut base = CompileCacheFingerprint {
            compiler_version: "1".into(),
            backend_version: "1".into(),
            runtime_version: "1".into(),
            mir_schema_version: "m1".into(),
            runtime_abi_version: 1,
            stdlib_revision: "s1".into(),
            target: "host".into(),
            cpu_features: vec!["neon".into()],
            optimization: "2".into(),
            debug: false,
            sanitizer: None,
            plugin_identities: vec!["alpha@sha256:1".into()],
            compile_environment: Vec::new(),
            native_library_identities: Vec::new(),
            inputs: Vec::new(),
        };
        let initial = base.key();
        base.cpu_features.push("aes".into());
        assert_ne!(initial, base.key());

        let feature_key = base.key();
        base.plugin_identities[0] = "alpha@sha256:changed".into();
        assert_ne!(feature_key, base.key());
    }

    #[test]
    fn concurrent_publishers_converge_on_the_same_complete_entry() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("built-program");
        fs::write(&source, b"binary").unwrap();
        let cache = CompileCache::new(root.path().join("cache"));
        let first_cache = cache.clone();
        let first_source = source.clone();
        let first =
            std::thread::spawn(move || first_cache.publish_executable("same", &first_source));
        let second_cache = cache.clone();
        let second_source = source.clone();
        let second =
            std::thread::spawn(move || second_cache.publish_executable("same", &second_source));
        assert_eq!(
            first.join().unwrap().unwrap(),
            second.join().unwrap().unwrap()
        );
        assert_eq!(cache.inspect().unwrap().len(), 1);
    }

    #[test]
    fn size_policy_prunes_the_oldest_entries_first() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("first");
        let second = root.path().join("second");
        fs::write(&first, b"12345").unwrap();
        fs::write(&second, b"67890").unwrap();
        let cache = CompileCache::new(root.path().join("cache"));
        cache.publish_executable("a", &first).unwrap();
        cache.publish_executable("b", &second).unwrap();
        assert_eq!(cache.total_size_bytes().unwrap(), 10);
        assert_eq!(cache.prune_to_size(5).unwrap(), 1);
        assert_eq!(cache.total_size_bytes().unwrap(), 5);
    }

    #[test]
    fn prune_incremental_older_than_removes_stale_frontend_and_cgu_entries() {
        let root = tempfile::tempdir().unwrap();
        let cache = CompileCache::new(root.path().join("cache"));
        let fe_entry = root
            .path()
            .join("cache/incremental/frontend/modules/v1/fe_entry");
        let cgu_entry = root.path().join("cache/incremental/cgu/cgu/v1/cgu_entry");
        fs::create_dir_all(&fe_entry).unwrap();
        fs::create_dir_all(&cgu_entry).unwrap();
        fs::write(fe_entry.join("complete.json"), b"{}").unwrap();
        fs::write(cgu_entry.join("complete.json"), b"{}").unwrap();

        // Nothing removed when max_age is large.
        assert_eq!(
            cache
                .prune_incremental_older_than(Duration::from_secs(3600))
                .unwrap(),
            0
        );
        assert!(fe_entry.is_dir());
        assert!(cgu_entry.is_dir());

        // Entries become stale once max_age is zero.
        std::thread::sleep(Duration::from_millis(10));
        assert_eq!(
            cache
                .prune_incremental_older_than(Duration::from_secs(0))
                .unwrap(),
            2
        );
        assert!(!fe_entry.exists());
        assert!(!cgu_entry.exists());
    }
}
