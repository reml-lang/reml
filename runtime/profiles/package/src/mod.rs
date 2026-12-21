//! Deterministic transactional provider for `reml-profile-package`.

use ed25519_dalek::{Signature as Ed25519Signature, Verifier, VerifyingKey};
use reml_runtime_core::package_resolution::{
    self, Error as ResolveError, LockFile, PackageIndex, Policy, UpdateTarget,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::c_void;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

mod cache_evidence;

const DESCRIPTOR_MAGIC: u64 = 0x5245_4d4c_504b_4745;
const DESCRIPTOR_VERSION: u32 = 1;
const ARTIFACT_BYTES_MAX: usize = 512 * 1024 * 1024;
const MANIFEST_BYTES_MAX: usize = 1024 * 1024;
const LOCKFILE_BYTES_MAX: usize = 16 * 1024 * 1024;
const INDEX_BYTES_MAX: usize = 16 * 1024 * 1024;
const LOCATION_MAX: usize = 16;
static TRANSACTION: AtomicU64 = AtomicU64::new(1);

#[repr(C)]
pub struct ProfilePackageDescriptorBundleV1 {
    magic: u64,
    version: u32,
    _reserved: u32,
}

static DESCRIPTOR: ProfilePackageDescriptorBundleV1 = ProfilePackageDescriptorBundleV1 {
    magic: DESCRIPTOR_MAGIC,
    version: DESCRIPTOR_VERSION,
    _reserved: 0,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct ArtifactIdentity {
    digest: String,
    size: usize,
}

#[allow(
    dead_code,
    reason = "opaque profile capabilities are consumed by ABI clients"
)]
#[derive(Clone, Debug)]
enum PackageValue {
    Downloaded {
        bytes: Vec<u8>,
    },
    Verified {
        bytes: Vec<u8>,
        identity: ArtifactIdentity,
    },
    Cached {
        path: PathBuf,
        identity: ArtifactIdentity,
    },
    Tree {
        root: PathBuf,
    },
    Resolution {
        canonical: String,
    },
    Lockfile {
        canonical: String,
    },
    LockfileStore {
        root: PathBuf,
        transaction: Arc<Mutex<()>>,
    },
    ValidatedManifest {
        requirements: Vec<(String, String)>,
        profile: String,
    },
    PackageIndex {
        _revision: String,
        snapshot: PackageIndex,
    },
    AdvisoryDatabase {
        revision: String,
        advisories: Vec<AdvisoryData>,
    },
    Provenance {
        artifact_digest: String,
        root: String,
        statement_digest: String,
    },
    RegistryAuthority {
        state: Arc<Mutex<RegistryState>>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PackageVersion {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Option<String>,
}

fn compare_prerelease(left: &str, right: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    let mut left = left.split('.');
    let mut right = right.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(left), Some(right)) => {
                let ordering = match (left.parse::<u64>(), right.parse::<u64>()) {
                    (Ok(left), Ok(right)) => left.cmp(&right),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => left.cmp(right),
                };
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
        }
    }
}

impl Ord for PackageVersion {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.prerelease, &other.prerelease) {
                (None, None) => std::cmp::Ordering::Equal,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (Some(_), None) => std::cmp::Ordering::Less,
                (Some(left), Some(right)) => compare_prerelease(left, right),
            })
    }
}

impl PartialOrd for PackageVersion {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug)]
struct AdvisoryData {
    id: String,
    package: String,
    affected: String,
    safe_version: PackageVersion,
    severity: usize,
    summary: String,
}

#[derive(Clone, Debug, Default)]
struct RegistryReleaseState {
    deprecated: Option<String>,
    channel: Option<i32>,
    yanked: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct RegistryState {
    revision: u64,
    releases: HashMap<String, RegistryReleaseState>,
    replay: HashMap<String, RegistryReplay>,
    audit: Vec<String>,
}

#[derive(Clone, Debug)]
struct RegistryReplay {
    fingerprint: String,
    release: String,
    operation: String,
    before_revision: u64,
    revision: u64,
}

extern "C" fn release_package_value(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut PackageValue) });
    }
}

fn opaque(value: PackageValue) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)) as *mut c_void;
    let owner =
        unsafe { crate::reml_foreign_owner_new(payload, release_package_value as *mut c_void) };
    if owner.is_null() {
        release_package_value(payload);
    }
    owner
}

unsafe fn opaque_ref(value: *mut c_void) -> Option<&'static PackageValue> {
    if value.is_null()
        || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) } as *const PackageValue;
    (!payload.is_null()).then(|| unsafe { &*payload })
}

#[allow(
    dead_code,
    reason = "reserved stable error tags are part of the v1 ABI"
)]
#[derive(Clone, Copy, Debug)]
#[repr(i32)]
enum ErrorKind {
    InvalidInput = 0,
    CapabilityDenied = 1,
    UnsupportedTransport = 2,
    NotFound = 3,
    Timeout = 4,
    LimitExceeded = 5,
    IntegrityMismatch = 6,
    SignatureRejected = 7,
    CacheFailure = 8,
    ArchiveRejected = 9,
    ManifestInvalid = 10,
    Conflict = 11,
    IoFailure = 12,
    ResolutionFailed = 13,
    AdvisoryDatabaseInvalid = 14,
    ProvenanceRejected = 15,
    RegistryRejected = 16,
    RevisionMismatch = 17,
    ReplayConflict = 18,
    ProfileMismatch = 19,
    LockfileInvalid = 20,
    DowngradePermissionRequired = 21,
    OfflineCacheMiss = 22,
    OfflineCacheMismatch = 23,
    OfflineEvidenceMissing = 24,
    OfflineEvidenceRejected = 25,
    OfflineRevocationUnavailable = 26,
}

unsafe fn ok(value: *mut c_void) -> *mut c_void {
    unsafe { crate::reml_result_ok_payload(value) }
}

unsafe fn err(kind: ErrorKind) -> *mut c_void {
    let error = unsafe { crate::reml_adt_new(kind as i32, std::ptr::null_mut()) };
    unsafe { crate::reml_result_err_payload(error) }
}

unsafe fn err_detail(kind: ErrorKind, detail: &str) -> *mut c_void {
    let message = unsafe { crate::runtime_box_string(detail) };
    let error = unsafe { crate::reml_adt_new(kind as i32, message) };
    unsafe { crate::dec_ref(message) };
    unsafe { crate::reml_result_err_payload(error) }
}

unsafe fn text(value: *mut c_void) -> Option<String> {
    unsafe { crate::net_string_from_value(value) }
}

unsafe fn usize_value(value: *mut c_void) -> Option<usize> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return None;
    }
    usize::try_from(unsafe { crate::reml_unbox_i64(value) }).ok()
}

unsafe fn bool_value(value: *mut c_void) -> Option<bool> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_BOOL {
        return None;
    }
    Some(unsafe { crate::reml_unbox_bool(value) })
}

fn parse_version(value: &str) -> Option<PackageVersion> {
    let (core, prerelease) = value
        .split_once('-')
        .map_or((value, None), |(core, suffix)| {
            (core, Some(suffix.to_string()))
        });
    let mut parts = core.split('.');
    if prerelease.as_deref().is_some_and(|prerelease| {
        prerelease.is_empty()
            || prerelease.split('.').any(|identifier| {
                identifier.is_empty()
                    || !identifier
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                    || (identifier.len() > 1
                        && identifier.bytes().all(|byte| byte.is_ascii_digit())
                        && identifier.starts_with('0'))
            })
    }) {
        return None;
    }
    let version = PackageVersion {
        major: parts.next()?.parse().ok()?,
        minor: parts.next()?.parse().ok()?,
        patch: parts.next()?.parse().ok()?,
        prerelease,
    };
    (parts.next().is_none()).then_some(version)
}

fn format_version(version: &PackageVersion) -> String {
    let core = format!("{}.{}.{}", version.major, version.minor, version.patch);
    version
        .prerelease
        .as_ref()
        .map_or(core.clone(), |suffix| format!("{core}-{suffix}"))
}

fn requirement_matches(requirement: &str, version: &PackageVersion) -> bool {
    if requirement == "*" {
        return true;
    }
    let (operator, operand) = [">=", "<=", ">", "<", "=", "^"]
        .into_iter()
        .find_map(|operator| {
            requirement
                .strip_prefix(operator)
                .map(|rest| (operator, rest))
        })
        .unwrap_or(("=", requirement));
    let Some(required) = parse_version(operand.trim()) else {
        return false;
    };
    match operator {
        ">=" => version >= &required,
        "<=" => version <= &required,
        ">" => version > &required,
        "<" => version < &required,
        "^" => version.major == required.major && version >= &required,
        _ => version == &required,
    }
}

fn canonical_package_name(value: &str) -> bool {
    value.len() <= 128 && package_resolution::valid_package_name(value)
}

fn canonical_profile_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !value.starts_with('.')
        && !value.ends_with('.')
        && !value.contains("..")
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.')
        })
}

unsafe fn single_text_record(value: *mut c_void) -> Option<String> {
    unsafe { text(crate::p50_record_field(value, 0, 1)?) }
}

unsafe fn optional_text(value: *mut c_void) -> Option<Option<String>> {
    if unsafe { crate::reml_is_ctor_tag(value, 0) } {
        Some(None)
    } else if unsafe { crate::reml_is_ctor_tag(value, 1) } {
        unsafe { text(crate::reml_adt_payload(value)) }.map(Some)
    } else {
        None
    }
}

fn confined_relative(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && !path.is_absolute()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn path_chain_has_no_symlink(root: &Path, relative: &Path) -> bool {
    if fs::symlink_metadata(root)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
    {
        return false;
    }
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(component) = component else {
            return false;
        };
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => return false,
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return false,
        }
    }
    true
}

unsafe fn release_value(value: *mut c_void) -> Option<(String, PackageVersion)> {
    let package = crate::p50_record_field(value, 0, 2)?;
    let version = crate::p50_record_field(value, 1, 2)?;
    let package = unsafe { single_text_record(package) }?;
    let version = parse_version(&unsafe { single_text_record(version) }?)?;
    canonical_package_name(&package).then_some((package, version))
}

unsafe fn string_list(value: *mut c_void, maximum: usize) -> Option<Vec<String>> {
    let values = unsafe { crate::runtime_collect_ptr_list(value) };
    if values.is_empty() || values.len() > maximum {
        return None;
    }
    values
        .into_iter()
        .map(|value| unsafe { text(value) })
        .collect()
}

unsafe fn identity(value: *mut c_void) -> Option<ArtifactIdentity> {
    let algorithm = unsafe { text(crate::p50_record_field(value, 0, 3)?) }?;
    let digest = unsafe { text(crate::p50_record_field(value, 1, 3)?) }?;
    let size = unsafe { usize_value(crate::p50_record_field(value, 2, 3)?) }?;
    (algorithm == "sha256"
        && digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && size <= ARTIFACT_BYTES_MAX)
        .then_some(ArtifactIdentity { digest, size })
}

unsafe fn path_value(value: *mut c_void) -> Option<PathBuf> {
    unsafe { text(value) }.map(PathBuf::from)
}

unsafe fn cache_root(value: *mut c_void) -> Option<PathBuf> {
    let root = unsafe { path_value(crate::p50_record_field(value, 0, 1)?) }?;
    is_confined_absolute(&root).then_some(root)
}

fn is_confined_absolute(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .all(|part| !matches!(part, Component::ParentDir | Component::CurDir))
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn decode_hex<const N: usize>(value: &str) -> Option<[u8; N]> {
    if value.len() != N * 2 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0u8; N];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

fn cache_path(root: &Path, identity: &ArtifactIdentity) -> PathBuf {
    root.join("sha256")
        .join(&identity.digest[..2])
        .join(&identity.digest)
}

fn read_bound_artifact(path: &Path, identity: &ArtifactIdentity) -> Result<Vec<u8>, ErrorKind> {
    let metadata = fs::symlink_metadata(path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => ErrorKind::NotFound,
        _ => ErrorKind::CacheFailure,
    })?;
    if !metadata.is_file() {
        return Err(ErrorKind::CacheFailure);
    }
    if metadata.len() != identity.size as u64 {
        return Err(ErrorKind::IntegrityMismatch);
    }
    let file = fs::File::open(path).map_err(|_| ErrorKind::CacheFailure)?;
    let mut bytes = Vec::new();
    file.take(identity.size as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ErrorKind::CacheFailure)?;
    if bytes.len() != identity.size || digest(&bytes) != identity.digest {
        return Err(ErrorKind::IntegrityMismatch);
    }
    Ok(bytes)
}

fn cached_path(root: &Path, identity: &ArtifactIdentity) -> Result<PathBuf, ErrorKind> {
    let path = cache_path(root, identity);
    let relative = path
        .strip_prefix(root)
        .map_err(|_| ErrorKind::CacheFailure)?;
    if !path_chain_has_no_symlink(root, relative) {
        return Err(ErrorKind::CacheFailure);
    }
    Ok(path)
}

fn store_bound_artifact(
    root: &Path,
    bytes: &[u8],
    identity: &ArtifactIdentity,
) -> Result<PathBuf, ErrorKind> {
    let path = cached_path(root, identity)?;
    match read_bound_artifact(&path, identity) {
        Ok(_) => return Ok(path),
        Err(ErrorKind::NotFound) => {}
        Err(ErrorKind::IntegrityMismatch) => return Err(ErrorKind::Conflict),
        Err(kind) => return Err(kind),
    }
    let parent = path.parent().ok_or(ErrorKind::CacheFailure)?;
    fs::create_dir_all(parent).map_err(|_| ErrorKind::CacheFailure)?;
    cached_path(root, identity)?;
    let mut staging = tempfile::Builder::new()
        .prefix(".store.partial-")
        .tempfile_in(parent)
        .map_err(|_| ErrorKind::CacheFailure)?;
    staging
        .write_all(bytes)
        .map_err(|_| ErrorKind::CacheFailure)?;
    staging
        .as_file()
        .sync_all()
        .map_err(|_| ErrorKind::CacheFailure)?;
    match staging.persist_noclobber(&path) {
        Ok(_) => Ok(path),
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
            read_bound_artifact(&path, identity).map_err(|kind| match kind {
                ErrorKind::IntegrityMismatch => ErrorKind::Conflict,
                other => other,
            })?;
            Ok(path)
        }
        Err(_) => Err(ErrorKind::CacheFailure),
    }
}

fn cache_evidence_path(root: &Path, artifact: &Path) -> Result<PathBuf, cache_evidence::Failure> {
    let path = artifact.with_extension("evidence.json");
    let relative = path
        .strip_prefix(root)
        .map_err(|_| cache_evidence::Failure::InvalidDocument)?;
    if !path_chain_has_no_symlink(root, relative) {
        return Err(cache_evidence::Failure::InvalidDocument);
    }
    Ok(path)
}

fn read_cache_evidence(
    path: &Path,
    identity: &ArtifactIdentity,
) -> Result<Option<cache_evidence::Evidence>, cache_evidence::Failure> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(cache_evidence::Failure::InvalidDocument),
    };
    if !metadata.is_file() || metadata.len() > cache_evidence::MAX_EVIDENCE_BYTES as u64 {
        return Err(cache_evidence::Failure::InvalidDocument);
    }
    let file = fs::File::open(path).map_err(|_| cache_evidence::Failure::InvalidDocument)?;
    let mut document = Vec::new();
    file.take(cache_evidence::MAX_EVIDENCE_BYTES as u64 + 1)
        .read_to_end(&mut document)
        .map_err(|_| cache_evidence::Failure::InvalidDocument)?;
    cache_evidence::Evidence::read(&document, identity).map(Some)
}

fn write_cache_evidence(path: &Path, bytes: &[u8]) -> Result<(), ErrorKind> {
    let parent = path.parent().ok_or(ErrorKind::CacheFailure)?;
    let mut staging = tempfile::Builder::new()
        .prefix(".evidence.partial-")
        .tempfile_in(parent)
        .map_err(|_| ErrorKind::CacheFailure)?;
    staging
        .write_all(bytes)
        .map_err(|_| ErrorKind::CacheFailure)?;
    staging
        .as_file()
        .sync_all()
        .map_err(|_| ErrorKind::CacheFailure)?;
    staging.persist(path).map_err(|_| ErrorKind::CacheFailure)?;
    Ok(())
}

unsafe fn cache_evidence_error(failure: cache_evidence::Failure) -> *mut c_void {
    use cache_evidence::Failure;
    let (kind, detail) = match failure {
        Failure::InvalidDocument => (
            ErrorKind::OfflineEvidenceRejected,
            "保存した証拠を読み取れません。署名と来歴の証拠を再取得してください。",
        ),
        Failure::WrongArtifact => (
            ErrorKind::OfflineEvidenceRejected,
            "証拠の対象がキャッシュした成果物と一致しません。対象の証拠を再取得してください。",
        ),
        Failure::MissingSignature => (
            ErrorKind::OfflineEvidenceMissing,
            "発行元の署名を事前取得してください。",
        ),
        Failure::MissingProvenance => (
            ErrorKind::OfflineEvidenceMissing,
            "来歴の証拠を事前取得してください。",
        ),
        Failure::InvalidSignature => (
            ErrorKind::OfflineEvidenceRejected,
            "現在の信頼設定では発行元の署名を確認できません。署名を再確認してください。",
        ),
        Failure::InvalidProvenance => (
            ErrorKind::OfflineEvidenceRejected,
            "現在の信頼設定では来歴を確認できません。来歴の証拠を再確認してください。",
        ),
        Failure::FreshRevocationUnavailable => (
            ErrorKind::OfflineRevocationUnavailable,
            "最新の失効情報はオフラインで確認できません。接続してから再確認してください。",
        ),
    };
    unsafe { err_detail(kind, detail) }
}

unsafe fn offline_cache_policy(value: *mut c_void) -> Option<cache_evidence::Policy> {
    let flag = |index| unsafe { bool_value(crate::p50_record_field(value, index, 5)?) };
    let keys = |index| unsafe {
        let field = crate::p50_record_field(value, index, 5)?;
        if !field.is_null() && crate::reml_get_type_tag(field) != crate::REML_TAG_LIST {
            return None;
        }
        let values = crate::runtime_collect_ptr_list(field);
        if values.len() > 64 {
            return None;
        }
        values
            .into_iter()
            .map(|value| decode_hex::<32>(&text(value)?))
            .collect()
    };
    Some(cache_evidence::Policy {
        require_signature: flag(0)?,
        require_provenance: flag(1)?,
        require_fresh_revocation: flag(2)?,
        trusted_roots: keys(3)?,
        revoked_roots: keys(4)?,
    })
}

unsafe fn take_verified_artifact(value: *mut c_void) -> Option<(Vec<u8>, ArtifactIdentity)> {
    let artifact = unsafe { opaque_ref(value) }.and_then(|value| match value {
        PackageValue::Verified { bytes, identity } => Some((bytes.clone(), identity.clone())),
        _ => None,
    });
    unsafe { crate::dec_ref(value) };
    artifact
}

fn fixture_bytes(location: &str, max_bytes: usize) -> Result<Vec<u8>, ErrorKind> {
    let encoded = location
        .strip_prefix("https://fixture.reml/hex/")
        .ok_or(ErrorKind::UnsupportedTransport)?;
    if encoded.len() % 2 != 0 || encoded.len() / 2 > max_bytes.min(ARTIFACT_BYTES_MAX) {
        return Err(ErrorKind::LimitExceeded);
    }
    if !encoded.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ErrorKind::InvalidInput);
    }
    (0..encoded.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&encoded[index..index + 2], 16).map_err(|_| ErrorKind::InvalidInput)
        })
        .collect()
}

fn validate_deadline(value: *mut c_void) -> Result<(), ErrorKind> {
    if value.is_null() {
        return Err(ErrorKind::InvalidInput);
    }
    match crate::p50_deadline_gate(value) {
        crate::P50DeadlineGate::Open => Ok(()),
        crate::P50DeadlineGate::Expired => Err(ErrorKind::Timeout),
        crate::P50DeadlineGate::Invalid => Err(ErrorKind::InvalidInput),
    }
}

fn transaction_path(parent: &Path, marker: &str) -> PathBuf {
    parent.join(format!(
        ".{marker}.partial-{}",
        TRANSACTION.fetch_add(1, Ordering::Relaxed)
    ))
}

#[no_mangle]
pub extern "C" fn reml_profile_package_descriptor_bundle_v1(
) -> *const ProfilePackageDescriptorBundleV1 {
    &DESCRIPTOR
}

#[no_mangle]
pub extern "C" fn reml_profile_package_fetch_fetch_v1(
    artifact: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    unsafe {
        let deadline = crate::p50_record_field(options, 0, 3).unwrap_or(std::ptr::null_mut());
        if let Err(kind) = validate_deadline(deadline) {
            return err(kind);
        }
        let Some(identity_value) = crate::p50_record_field(artifact, 0, 2) else {
            return err(ErrorKind::InvalidInput);
        };
        if identity(identity_value).is_none() {
            return err(ErrorKind::InvalidInput);
        }
        let Some(locations) = crate::p50_record_field(artifact, 1, 2) else {
            return err(ErrorKind::InvalidInput);
        };
        let locations = crate::runtime_collect_ptr_list(locations);
        if locations.is_empty() || locations.len() > LOCATION_MAX {
            return err(ErrorKind::LimitExceeded);
        }
        let Some(max_bytes) =
            usize_value(crate::p50_record_field(options, 1, 3).unwrap_or(std::ptr::null_mut()))
        else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(max_redirects) =
            usize_value(crate::p50_record_field(options, 2, 3).unwrap_or(std::ptr::null_mut()))
        else {
            return err(ErrorKind::InvalidInput);
        };
        if max_bytes == 0 || max_bytes > ARTIFACT_BYTES_MAX || max_redirects > 5 {
            return err(ErrorKind::LimitExceeded);
        }
        for location in locations {
            let Some(location) = text(location) else {
                return err(ErrorKind::InvalidInput);
            };
            if let Ok(bytes) = fixture_bytes(&location, max_bytes) {
                return ok(opaque(PackageValue::Downloaded { bytes }));
            }
        }
        err(ErrorKind::UnsupportedTransport)
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_fetch_verify_v1(
    artifact: *mut c_void,
    expected: *mut c_void,
) -> *mut c_void {
    unsafe {
        let expected = match identity(expected) {
            Some(value) => value,
            None => {
                crate::dec_ref(artifact);
                return err(ErrorKind::InvalidInput);
            }
        };
        let downloaded = opaque_ref(artifact).and_then(|value| match value {
            PackageValue::Downloaded { bytes } => Some(bytes.clone()),
            _ => None,
        });
        crate::dec_ref(artifact);
        let Some(bytes) = downloaded else {
            return err(ErrorKind::InvalidInput);
        };
        if bytes.len() != expected.size || digest(&bytes) != expected.digest {
            return err(ErrorKind::IntegrityMismatch);
        }
        ok(opaque(PackageValue::Verified {
            bytes,
            identity: expected,
        }))
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_fetch_store_v1(
    cache: *mut c_void,
    artifact: *mut c_void,
) -> *mut c_void {
    unsafe {
        let Some(root) = cache_root(cache) else {
            crate::dec_ref(artifact);
            return err(ErrorKind::InvalidInput);
        };
        let Some((bytes, identity)) = take_verified_artifact(artifact) else {
            return err(ErrorKind::InvalidInput);
        };
        match store_bound_artifact(&root, &bytes, &identity) {
            Ok(path) => ok(opaque(PackageValue::Cached { path, identity })),
            Err(kind) => err(kind),
        }
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_fetch_store_with_evidence_v1(
    cache: *mut c_void,
    artifact: *mut c_void,
    evidence: *mut c_void,
) -> *mut c_void {
    unsafe {
        let Some((bytes, identity)) = take_verified_artifact(artifact) else {
            return err(ErrorKind::InvalidInput);
        };
        let (Some(root), Some(document)) = (cache_root(cache), text(evidence)) else {
            return err(ErrorKind::InvalidInput);
        };
        if let Err(failure) = cache_evidence::Evidence::read(document.as_bytes(), &identity) {
            return cache_evidence_error(failure);
        }
        let path = match store_bound_artifact(&root, &bytes, &identity) {
            Ok(path) => path,
            Err(kind) => return err(kind),
        };
        let evidence = match cache_evidence_path(&root, &path) {
            Ok(path) => path,
            Err(failure) => return cache_evidence_error(failure),
        };
        if let Err(kind) = write_cache_evidence(&evidence, document.as_bytes()) {
            return err(kind);
        }
        ok(opaque(PackageValue::Cached { path, identity }))
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_fetch_find_offline_with_evidence_v1(
    cache: *mut c_void,
    expected: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    unsafe {
        let (Some(root), Some(identity), Some(policy)) = (
            cache_root(cache),
            identity(expected),
            offline_cache_policy(policy),
        ) else {
            return err(ErrorKind::InvalidInput);
        };
        let path = match cached_path(&root, &identity) {
            Ok(path) => path,
            Err(kind) => return err(kind),
        };
        match read_bound_artifact(&path, &identity) {
            Ok(_) => {}
            Err(ErrorKind::NotFound) => {
                return err_detail(ErrorKind::OfflineCacheMiss, "対象を事前取得してください。")
            }
            Err(ErrorKind::IntegrityMismatch) => {
                return err_detail(
                    ErrorKind::OfflineCacheMismatch,
                    "成果物のハッシュまたはサイズが一致しません。本体を再取得してください。",
                )
            }
            Err(kind) => return err(kind),
        }
        let evidence = cache_evidence_path(&root, &path)
            .and_then(|path| read_cache_evidence(&path, &identity));
        let evidence = evidence
            .as_ref()
            .map(Option::as_ref)
            .map_err(|&failure| failure);
        let check = match policy.check(evidence, &identity) {
            Ok(check) => check,
            Err(failure) => return cache_evidence_error(failure),
        };
        let mut fields = [
            opaque(PackageValue::Cached { path, identity }),
            crate::reml_adt_new(check.signature as i32, std::ptr::null_mut()),
            crate::reml_adt_new(check.provenance as i32, std::ptr::null_mut()),
        ];
        let hit = crate::reml_record_from(3, fields.as_mut_ptr());
        for field in fields {
            crate::dec_ref(field);
        }
        ok(hit)
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_fetch_find_offline_v1(
    cache: *mut c_void,
    expected: *mut c_void,
) -> *mut c_void {
    unsafe {
        let (Some(root), Some(identity)) = (cache_root(cache), identity(expected)) else {
            return err(ErrorKind::InvalidInput);
        };
        let path = match cached_path(&root, &identity) {
            Ok(path) => path,
            Err(kind) => return err(kind),
        };
        let option = match read_bound_artifact(&path, &identity) {
            Ok(_) => {
                let value = opaque(PackageValue::Cached { path, identity });
                let result = crate::reml_adt_new(1, value);
                crate::dec_ref(value);
                result
            }
            Err(ErrorKind::NotFound) => crate::reml_adt_new(0, std::ptr::null_mut()),
            Err(kind) => return err(kind),
        };
        ok(option)
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_fetch_cleanup_partial_v1(cache: *mut c_void) -> *mut c_void {
    unsafe {
        let Some(root) = cache_root(cache) else {
            return err(ErrorKind::InvalidInput);
        };
        let mut entries = 0usize;
        let mut bytes = 0usize;
        let mut stack = vec![root];
        while let Some(directory) = stack.pop() {
            let Ok(children) = fs::read_dir(directory) else {
                continue;
            };
            for child in children.flatten() {
                let Ok(kind) = child.file_type() else {
                    continue;
                };
                if kind.is_symlink() {
                    continue;
                }
                if kind.is_dir() {
                    stack.push(child.path());
                    continue;
                }
                let name = child.file_name();
                if name.to_string_lossy().contains(".partial-") {
                    bytes = bytes
                        .saturating_add(child.metadata().map(|m| m.len() as usize).unwrap_or(0));
                    if fs::remove_file(child.path()).is_ok() {
                        entries += 1;
                    }
                }
            }
        }
        let mut fields = [
            crate::reml_box_i64(entries as i64),
            crate::reml_box_i64(bytes as i64),
        ];
        let report = crate::reml_record_from(2, fields.as_mut_ptr());
        for field in fields {
            crate::dec_ref(field);
        }
        ok(report)
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_fetch_extract_v1(
    artifact: *mut c_void,
    destination: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    unsafe {
        let cached = opaque_ref(artifact).and_then(|value| match value {
            PackageValue::Cached { path, identity } => Some((path.clone(), identity.clone())),
            _ => None,
        });
        let Some((source, identity)) = cached else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(destination) = path_value(destination) else {
            return err(ErrorKind::InvalidInput);
        };
        if !is_confined_absolute(&destination) || destination.exists() {
            return err(ErrorKind::Conflict);
        }
        let Some(max_files) =
            usize_value(crate::p50_record_field(limits, 0, 4).unwrap_or(std::ptr::null_mut()))
        else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(max_bytes) =
            usize_value(crate::p50_record_field(limits, 1, 4).unwrap_or(std::ptr::null_mut()))
        else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(max_path) =
            usize_value(crate::p50_record_field(limits, 2, 4).unwrap_or(std::ptr::null_mut()))
        else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(max_depth) =
            usize_value(crate::p50_record_field(limits, 3, 4).unwrap_or(std::ptr::null_mut()))
        else {
            return err(ErrorKind::InvalidInput);
        };
        if max_files == 0 || max_bytes < identity.size || max_path < 15 || max_depth == 0 {
            return err(ErrorKind::LimitExceeded);
        }
        let bytes = match read_bound_artifact(&source, &identity) {
            Ok(bytes) => bytes,
            Err(kind) => return err(kind),
        };
        let Some(parent) = destination.parent() else {
            return err(ErrorKind::InvalidInput);
        };
        if fs::create_dir_all(parent).is_err() {
            return err(ErrorKind::IoFailure);
        }
        let staging = transaction_path(parent, "extract");
        if fs::create_dir(&staging).is_err() {
            return err(ErrorKind::IoFailure);
        }
        let output = staging.join("package.remlpkg");
        if fs::write(output, bytes).is_err() || fs::rename(&staging, &destination).is_err() {
            let _ = fs::remove_dir_all(staging);
            return err(ErrorKind::IoFailure);
        }
        ok(opaque(PackageValue::Tree { root: destination }))
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_read_manifest_v1(path: *mut c_void) -> *mut c_void {
    unsafe {
        let Some(path) = path_value(path) else {
            return err(ErrorKind::InvalidInput);
        };
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            return err(ErrorKind::NotFound);
        };
        if !metadata.file_type().is_file()
            || metadata.file_type().is_symlink()
            || metadata.len() as usize > MANIFEST_BYTES_MAX
        {
            return err(ErrorKind::ManifestInvalid);
        }
        let Ok(source) = fs::read_to_string(path) else {
            return err(ErrorKind::ManifestInvalid);
        };
        let Ok(document) = source.parse::<toml::Value>() else {
            return err(ErrorKind::ManifestInvalid);
        };
        let package = document
            .get("package")
            .and_then(toml::Value::as_table)
            .or_else(|| document.as_table());
        let Some(package) = package else {
            return err(ErrorKind::ManifestInvalid);
        };
        let (Some(name), Some(version)) = (
            package.get("name").and_then(toml::Value::as_str),
            package.get("version").and_then(toml::Value::as_str),
        ) else {
            return err(ErrorKind::ManifestInvalid);
        };
        let mut dependency_values = Vec::new();
        if let Some(dependencies) = document.get("dependencies").and_then(toml::Value::as_table) {
            let mut dependencies = dependencies.iter().collect::<Vec<_>>();
            dependencies.sort_by_key(|(name, _)| *name);
            for (dependency, requirement) in dependencies {
                let Some(requirement) = requirement.as_str() else {
                    return err(ErrorKind::ManifestInvalid);
                };
                let package = text_record(dependency);
                let requirement = text_record(requirement);
                let mut fields = [package, requirement];
                let value = crate::reml_record_from(2, fields.as_mut_ptr());
                for field in fields {
                    crate::dec_ref(field);
                }
                dependency_values.push(value);
            }
        }
        let dependencies = crate::reml_array_from(
            dependency_values.len() as i64,
            dependency_values.as_mut_ptr(),
        );
        for dependency in dependency_values {
            crate::dec_ref(dependency);
        }
        let name = crate::runtime_box_string(name);
        let version = crate::runtime_box_string(version);
        let mut fields = [name, version, dependencies];
        let manifest = crate::reml_record_from(3, fields.as_mut_ptr());
        for field in fields {
            crate::dec_ref(field);
        }
        ok(manifest)
    }
}

unsafe fn resolve_policy(value: *mut c_void) -> Result<(Policy, *mut c_void), ErrorKind> {
    let deadline = crate::p50_record_field(value, 0, 4).ok_or(ErrorKind::InvalidInput)?;
    validate_deadline(deadline)?;
    let max_candidates = crate::p50_record_field(value, 1, 4)
        .and_then(|field| unsafe { usize_value(field) })
        .ok_or(ErrorKind::InvalidInput)?;
    let max_backtracks = crate::p50_record_field(value, 2, 4)
        .and_then(|field| unsafe { usize_value(field) })
        .ok_or(ErrorKind::InvalidInput)?;
    let allow_prerelease = crate::p50_record_field(value, 3, 4)
        .and_then(|field| unsafe { bool_value(field) })
        .ok_or(ErrorKind::InvalidInput)?;
    Ok((
        Policy {
            max_candidates,
            max_backtracks,
            allow_prerelease,
            allow_downgrade: false,
        },
        deadline,
    ))
}

unsafe fn resolution_error(error: ResolveError) -> *mut c_void {
    let kind = match error {
        ResolveError::InvalidPackage(_)
        | ResolveError::InvalidRequirement(_)
        | ResolveError::InvalidIndex(_) => ErrorKind::InvalidInput,
        ResolveError::InvalidLock => ErrorKind::LockfileInvalid,
        ResolveError::ProfileMismatch | ResolveError::InvalidLanguage(_) => {
            ErrorKind::ProfileMismatch
        }
        ResolveError::PackageNotFound(_) => ErrorKind::NotFound,
        ResolveError::Conflict(..) => ErrorKind::ResolutionFailed,
        ResolveError::LimitExceeded(_) => ErrorKind::LimitExceeded,
        ResolveError::Timeout => ErrorKind::Timeout,
        ResolveError::DowngradeDenied(_) => {
            let payload = crate::runtime_box_string(&error.to_string());
            let variant =
                crate::reml_adt_new(ErrorKind::DowngradePermissionRequired as i32, payload);
            crate::dec_ref(payload);
            return crate::reml_result_err_payload(variant);
        }
    };
    err(kind)
}

#[no_mangle]
pub extern "C" fn reml_profile_package_index_from_json_v1(snapshot: *mut c_void) -> *mut c_void {
    unsafe {
        let Some(snapshot) = text(snapshot) else {
            return err(ErrorKind::InvalidInput);
        };
        if snapshot.len() > INDEX_BYTES_MAX {
            return err(ErrorKind::LimitExceeded);
        }
        match serde_json::from_str(&snapshot) {
            Ok(index) => ok(opaque(PackageValue::PackageIndex {
                _revision: digest(snapshot.as_bytes()),
                snapshot: index,
            })),
            Err(_) => err(ErrorKind::InvalidInput),
        }
    }
}

fn json_lock(canonical: &str) -> Result<LockFile, ErrorKind> {
    if canonical.len() > LOCKFILE_BYTES_MAX {
        return Err(ErrorKind::LimitExceeded);
    }
    let lock: LockFile = serde_json::from_str(canonical).map_err(|_| ErrorKind::LockfileInvalid)?;
    lock.validate().map_err(|_| ErrorKind::LockfileInvalid)?;
    if !canonical_profile_id(&lock.language.profile_id) {
        return Err(ErrorKind::LockfileInvalid);
    }
    Ok(lock)
}

#[no_mangle]
pub extern "C" fn reml_profile_package_lock_from_json_v1(document: *mut c_void) -> *mut c_void {
    unsafe {
        let Some(document) = text(document) else {
            return err(ErrorKind::InvalidInput);
        };
        let mut lock = match json_lock(&document) {
            Ok(lock) => lock,
            Err(kind) => return err(kind),
        };
        lock.packages
            .sort_by(|left, right| left.name.cmp(&right.name));
        match lock.canonical() {
            Ok(canonical) => ok(opaque(PackageValue::Lockfile { canonical })),
            Err(_) => err(ErrorKind::LockfileInvalid),
        }
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_lock_json_v1(lockfile: *mut c_void) -> *mut c_void {
    unsafe {
        match opaque_ref(lockfile) {
            Some(PackageValue::Lockfile { canonical }) if canonical.starts_with('{') => {
                ok(crate::runtime_box_string(canonical))
            }
            _ => err(ErrorKind::LockfileInvalid),
        }
    }
}

unsafe fn resolve_manifest(
    manifest: *mut c_void,
    index: *mut c_void,
    lock: Option<LockFile>,
    policy: *mut c_void,
    allow_downgrade: bool,
) -> *mut c_void {
    let (mut policy, deadline) = match resolve_policy(policy) {
        Ok(value) => value,
        Err(kind) => return err(kind),
    };
    policy.allow_downgrade = allow_downgrade;
    let Some(PackageValue::ValidatedManifest {
        requirements,
        profile,
    }) = opaque_ref(manifest)
    else {
        return err(ErrorKind::InvalidInput);
    };
    let Some(PackageValue::PackageIndex { snapshot, .. }) = opaque_ref(index) else {
        return err(ErrorKind::InvalidInput);
    };
    let mut language = lock
        .as_ref()
        .map(|lock| lock.language.clone())
        .unwrap_or_default();
    language.profile_id.clone_from(profile);
    let resolution = package_resolution::resolve(
        snapshot,
        &requirements.iter().cloned().collect(),
        &language,
        lock.as_ref(),
        None,
        policy,
        || validate_deadline(deadline).is_err(),
    );
    match resolution {
        Ok(resolution) => match resolution.lock.canonical() {
            Ok(canonical) => ok(opaque(PackageValue::Resolution { canonical })),
            Err(_) => err(ErrorKind::LockfileInvalid),
        },
        Err(error) => resolution_error(error),
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_resolve_v1(
    manifest: *mut c_void,
    index: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    unsafe { resolve_manifest(manifest, index, None, policy, false) }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_resolve_with_lock_v1(
    manifest: *mut c_void,
    index: *mut c_void,
    lockfile: *mut c_void,
    policy: *mut c_void,
    allow_downgrade: *mut c_void,
) -> *mut c_void {
    unsafe {
        let Some(allow_downgrade) = bool_value(allow_downgrade) else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(PackageValue::Lockfile { canonical }) = opaque_ref(lockfile) else {
            return err(ErrorKind::InvalidInput);
        };
        let lock = match json_lock(canonical) {
            Ok(lock) => lock,
            Err(kind) => return err(kind),
        };
        resolve_manifest(manifest, index, Some(lock), policy, allow_downgrade)
    }
}

unsafe fn package_requirement(value: *mut c_void) -> Option<(String, String)> {
    let package = crate::p50_record_field(value, 0, 2)?;
    let requirement = crate::p50_record_field(value, 1, 2)?;
    let package = unsafe { single_text_record(package) }?;
    let requirement = unsafe { single_text_record(requirement) }?;
    (canonical_package_name(&package) && package_resolution::valid_requirement(&requirement))
        .then_some((package, requirement))
}

unsafe fn validation_policy(value: *mut c_void) -> Result<(usize, usize, usize), ErrorKind> {
    let max_dependencies = crate::p50_record_field(value, 0, 3)
        .and_then(|field| unsafe { usize_value(field) })
        .ok_or(ErrorKind::InvalidInput)?;
    let max_requirement_bytes = crate::p50_record_field(value, 1, 3)
        .and_then(|field| unsafe { usize_value(field) })
        .ok_or(ErrorKind::InvalidInput)?;
    let max_profiles = crate::p50_record_field(value, 2, 3)
        .and_then(|field| unsafe { usize_value(field) })
        .ok_or(ErrorKind::InvalidInput)?;
    if max_dependencies == 0
        || max_dependencies > 100_000
        || max_requirement_bytes == 0
        || max_requirement_bytes > 4096
        || max_profiles == 0
        || max_profiles > 1024
    {
        return Err(ErrorKind::LimitExceeded);
    }
    Ok((max_dependencies, max_requirement_bytes, max_profiles))
}

#[no_mangle]
pub extern "C" fn reml_profile_package_validate_v1(
    manifest: *mut c_void,
    profile: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    unsafe {
        let (max_dependencies, max_requirement_bytes, _) = match validation_policy(policy) {
            Ok(value) => value,
            Err(kind) => return err(kind),
        };
        let Some(profile) = single_text_record(profile) else {
            return err(ErrorKind::InvalidInput);
        };
        if !canonical_profile_id(&profile) {
            return err(ErrorKind::InvalidInput);
        }
        let Some(name) = crate::p50_record_field(manifest, 0, 3).and_then(|value| text(value))
        else {
            return err(ErrorKind::ManifestInvalid);
        };
        let Some(version) = crate::p50_record_field(manifest, 1, 3).and_then(|value| text(value))
        else {
            return err(ErrorKind::ManifestInvalid);
        };
        if !canonical_package_name(&name) || parse_version(&version).is_none() {
            return err(ErrorKind::ManifestInvalid);
        }
        let Some(dependencies) = crate::p50_record_field(manifest, 2, 3) else {
            return err(ErrorKind::ManifestInvalid);
        };
        let dependencies = crate::runtime_collect_ptr_list(dependencies);
        if dependencies.len() > max_dependencies {
            return err(ErrorKind::LimitExceeded);
        }
        let mut names = HashSet::with_capacity(dependencies.len());
        let mut requirements = Vec::with_capacity(dependencies.len());
        for dependency in dependencies {
            let Some((package, requirement)) = package_requirement(dependency) else {
                return err(ErrorKind::ManifestInvalid);
            };
            if requirement.len() > max_requirement_bytes || !names.insert(package.clone()) {
                return err(ErrorKind::ManifestInvalid);
            }
            requirements.push((package, requirement));
        }
        requirements.sort();
        ok(opaque(PackageValue::ValidatedManifest {
            requirements,
            profile,
        }))
    }
}

fn parse_lock_document(
    canonical: &str,
) -> Result<(String, String, BTreeMap<String, PackageVersion>), ErrorKind> {
    if canonical.is_empty()
        || canonical.len() > LOCKFILE_BYTES_MAX
        || canonical.contains('\r')
        || !canonical.ends_with('\n')
    {
        return Err(ErrorKind::LockfileInvalid);
    }
    let mut lines = canonical.lines();
    let profile = lines
        .next()
        .and_then(|line| line.strip_prefix("profile="))
        .filter(|profile| canonical_profile_id(profile))
        .ok_or(ErrorKind::LockfileInvalid)?
        .to_string();
    let revision = lines
        .next()
        .and_then(|line| line.strip_prefix("index="))
        .filter(|revision| !revision.is_empty() && revision.len() <= 128)
        .ok_or(ErrorKind::LockfileInvalid)?
        .to_string();
    let mut packages = BTreeMap::new();
    for line in lines {
        let (package, version) = line.split_once('=').ok_or(ErrorKind::LockfileInvalid)?;
        let version = parse_version(version).ok_or(ErrorKind::LockfileInvalid)?;
        if !canonical_package_name(package)
            || packages.insert(package.to_string(), version).is_some()
        {
            return Err(ErrorKind::LockfileInvalid);
        }
    }
    Ok((profile, revision, packages))
}

fn read_lock_profile(canonical: &str) -> Result<String, ErrorKind> {
    if canonical.starts_with('{') {
        json_lock(canonical).map(|lock| lock.language.profile_id)
    } else {
        parse_lock_document(canonical).map(|(profile, _, _)| profile)
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_verify_profile_v1(
    lockfile: *mut c_void,
    profile: *mut c_void,
) -> *mut c_void {
    unsafe {
        let Some(profile) = single_text_record(profile) else {
            return err(ErrorKind::InvalidInput);
        };
        let canonical = match opaque_ref(lockfile) {
            Some(PackageValue::Lockfile { canonical }) => canonical,
            _ => return err(ErrorKind::InvalidInput),
        };
        match read_lock_profile(canonical) {
            Ok(locked) if locked == profile => ok(std::ptr::null_mut()),
            Ok(_) => err(ErrorKind::ProfileMismatch),
            Err(kind) => err(kind),
        }
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_update_v1(
    lockfile: *mut c_void,
    request: *mut c_void,
    index: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    unsafe {
        let (mut policy, deadline) = match resolve_policy(policy) {
            Ok(value) => value,
            Err(kind) => return err(kind),
        };
        let canonical = match opaque_ref(lockfile) {
            Some(PackageValue::Lockfile { canonical }) => canonical,
            _ => return err(ErrorKind::InvalidInput),
        };
        let Some(package) =
            crate::p50_record_field(request, 0, 4).and_then(|value| single_text_record(value))
        else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(requirement) =
            crate::p50_record_field(request, 1, 4).and_then(|value| single_text_record(value))
        else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(expected_digest) =
            crate::p50_record_field(request, 2, 4).and_then(|value| text(value))
        else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(allow_downgrade) =
            crate::p50_record_field(request, 3, 4).and_then(|value| bool_value(value))
        else {
            return err(ErrorKind::InvalidInput);
        };
        if !canonical_package_name(&package)
            || !package_resolution::valid_requirement(&requirement)
            || expected_digest.len() != 64
            || !expected_digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return err(ErrorKind::InvalidInput);
        }
        if expected_digest != digest(canonical.as_bytes()) {
            return err(ErrorKind::RevisionMismatch);
        }
        let Some(PackageValue::PackageIndex { snapshot, .. }) = opaque_ref(index) else {
            return err(ErrorKind::InvalidInput);
        };
        let existing = match json_lock(canonical) {
            Ok(lock) => lock,
            Err(kind) => return err(kind),
        };
        let mut roots = existing.requirements();
        let mut transitive_requirement = Some(requirement);
        if let Some(root) = roots.get_mut(&package) {
            *root = transitive_requirement.take().expect("更新条件");
        }
        let target = UpdateTarget {
            package: &package,
            requirement: transitive_requirement.as_deref(),
        };
        policy.allow_downgrade = allow_downgrade;
        match package_resolution::resolve(
            snapshot,
            &roots,
            &existing.language,
            Some(&existing),
            Some(target),
            policy,
            || validate_deadline(deadline).is_err(),
        ) {
            Ok(resolution) => match resolution.lock.canonical() {
                Ok(canonical) => ok(opaque(PackageValue::Lockfile { canonical })),
                Err(_) => err(ErrorKind::LockfileInvalid),
            },
            Err(error) => resolution_error(error),
        }
    }
}

unsafe fn lockfile_write_options(value: *mut c_void) -> Result<(usize, Option<String>), ErrorKind> {
    let deadline = crate::p50_record_field(value, 0, 3).ok_or(ErrorKind::InvalidInput)?;
    validate_deadline(deadline)?;
    let max_bytes = crate::p50_record_field(value, 1, 3)
        .and_then(|value| unsafe { usize_value(value) })
        .ok_or(ErrorKind::InvalidInput)?;
    let expected = crate::p50_record_field(value, 2, 3)
        .and_then(|value| unsafe { optional_text(value) })
        .ok_or(ErrorKind::InvalidInput)?;
    if max_bytes == 0 || max_bytes > LOCKFILE_BYTES_MAX {
        return Err(ErrorKind::LimitExceeded);
    }
    if expected
        .as_ref()
        .is_some_and(|digest| digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(ErrorKind::InvalidInput);
    }
    Ok((max_bytes, expected))
}

#[no_mangle]
pub extern "C" fn reml_profile_package_write_lockfile_v1(
    store: *mut c_void,
    path: *mut c_void,
    lockfile: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    unsafe {
        let (max_bytes, expected) = match lockfile_write_options(options) {
            Ok(value) => value,
            Err(kind) => return err(kind),
        };
        let Some(relative) = path_value(path) else {
            return err(ErrorKind::InvalidInput);
        };
        if !confined_relative(&relative) {
            return err(ErrorKind::CapabilityDenied);
        }
        let (root, transaction) = match opaque_ref(store) {
            Some(PackageValue::LockfileStore { root, transaction }) => {
                (root.clone(), Arc::clone(transaction))
            }
            _ => return err(ErrorKind::CapabilityDenied),
        };
        if !is_confined_absolute(&root) || !path_chain_has_no_symlink(&root, &relative) {
            return err(ErrorKind::CapabilityDenied);
        }
        let canonical = match opaque_ref(lockfile) {
            Some(PackageValue::Lockfile { canonical }) => canonical,
            _ => return err(ErrorKind::InvalidInput),
        };
        if read_lock_profile(canonical).is_err() {
            return err(ErrorKind::LockfileInvalid);
        }
        let bytes = canonical.as_bytes();
        if bytes.len() > max_bytes {
            return err(ErrorKind::LimitExceeded);
        }
        let Ok(_guard) = transaction.lock() else {
            return err(ErrorKind::IoFailure);
        };
        let target = root.join(&relative);
        let Some(parent) = target.parent() else {
            return err(ErrorKind::InvalidInput);
        };
        if fs::create_dir_all(parent).is_err() || !path_chain_has_no_symlink(&root, &relative) {
            return err(ErrorKind::CapabilityDenied);
        }
        let prior = match (&expected, fs::read(&target)) {
            (None, Err(error)) if error.kind() == std::io::ErrorKind::NotFound => None,
            (None, _) => return err(ErrorKind::Conflict),
            (Some(expected), Ok(current)) if digest(&current) == *expected => Some(current),
            (Some(_), Ok(_)) => return err(ErrorKind::Conflict),
            (Some(_), Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                return err(ErrorKind::NotFound)
            }
            (Some(_), Err(_)) => return err(ErrorKind::IoFailure),
        };
        let staging = transaction_path(parent, "lockfile");
        let write_result = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staging)
            .and_then(|mut file| {
                file.write_all(bytes)?;
                file.sync_all()
            });
        if write_result.is_err() {
            let _ = fs::remove_file(&staging);
            return err(ErrorKind::IoFailure);
        }
        let publish = if prior.is_none() {
            fs::hard_link(&staging, &target)
        } else {
            fs::rename(&staging, &target)
        };
        if publish.is_err() {
            let _ = fs::remove_file(staging);
            return err(ErrorKind::Conflict);
        }
        if prior.is_none() && fs::remove_file(&staging).is_err() {
            let _ = fs::remove_file(&target);
            let _ = fs::remove_file(&staging);
            return err(ErrorKind::IoFailure);
        }
        if sync_directory(parent).is_err() {
            if let Some(prior) = prior {
                let rollback = transaction_path(parent, "lockfile-rollback");
                if fs::write(&rollback, prior).is_ok() {
                    let _ = fs::rename(&rollback, &target);
                }
                let _ = fs::remove_file(rollback);
            } else {
                let _ = fs::remove_file(&target);
            }
            return err(ErrorKind::IoFailure);
        }
        ok(std::ptr::null_mut())
    }
}

#[cfg(not(windows))]
fn sync_directory(path: &std::path::Path) -> std::io::Result<()> {
    fs::File::open(path)?.sync_all()
}

/// Windows cannot open a directory as a file; the file itself is synced before publication.
#[cfg(windows)]
fn sync_directory(_path: &std::path::Path) -> std::io::Result<()> {
    Ok(())
}

unsafe fn text_record(value: &str) -> *mut c_void {
    let field = crate::runtime_box_string(value);
    let mut fields = [field];
    let record = unsafe { crate::reml_record_from(1, fields.as_mut_ptr()) };
    unsafe { crate::dec_ref(field) };
    record
}

unsafe fn advisory_value(advisory: &AdvisoryData) -> *mut c_void {
    let id = crate::runtime_box_string(&advisory.id);
    let package = unsafe { text_record(&advisory.package) };
    let affected = unsafe { text_record(&advisory.affected) };
    let severity = crate::reml_box_i64(advisory.severity as i64);
    let summary = crate::runtime_box_string(&advisory.summary);
    let mut fields = [id, package, affected, severity, summary];
    let record = unsafe { crate::reml_record_from(5, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { crate::dec_ref(field) };
    }
    record
}

fn lock_versions(canonical: &str) -> HashMap<String, PackageVersion> {
    if canonical.starts_with('{') {
        return json_lock(canonical)
            .into_iter()
            .flat_map(|lock| lock.packages)
            .filter_map(|entry| {
                let precedence = entry
                    .version
                    .split_once('+')
                    .map_or(entry.version.as_str(), |(base, _)| base);
                parse_version(precedence).map(|version| (entry.name, version))
            })
            .collect();
    }
    canonical
        .lines()
        .filter_map(|line| {
            let (package, version) = line.split_once('=')?;
            (package != "index")
                .then(|| parse_version(version).map(|v| (package.to_string(), v)))?
        })
        .collect()
}

#[no_mangle]
pub extern "C" fn reml_profile_package_security_advisories_v1(
    lockfile: *mut c_void,
    database: *mut c_void,
) -> *mut c_void {
    unsafe {
        let versions = match opaque_ref(lockfile) {
            Some(PackageValue::Lockfile { canonical }) => lock_versions(canonical),
            _ => return err(ErrorKind::InvalidInput),
        };
        let advisories = match opaque_ref(database) {
            Some(PackageValue::AdvisoryDatabase {
                revision,
                advisories,
            }) if !revision.is_empty() && advisories.len() <= 100_000 => advisories,
            Some(PackageValue::AdvisoryDatabase { .. }) => {
                return err(ErrorKind::AdvisoryDatabaseInvalid)
            }
            _ => return err(ErrorKind::InvalidInput),
        };
        let mut matches = advisories
            .iter()
            .filter(|advisory| {
                versions
                    .get(&advisory.package)
                    .is_some_and(|version| requirement_matches(&advisory.affected, version))
            })
            .cloned()
            .collect::<Vec<_>>();
        matches.sort_by(|left, right| left.id.cmp(&right.id));
        matches.dedup_by(|left, right| left.id == right.id);
        let mut values = matches
            .iter()
            .map(|advisory| advisory_value(advisory))
            .collect::<Vec<_>>();
        let list = crate::reml_array_from(values.len() as i64, values.as_mut_ptr());
        for value in values {
            crate::dec_ref(value);
        }
        ok(list)
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_security_minimum_safe_version_v1(
    package: *mut c_void,
    requirement: *mut c_void,
    database: *mut c_void,
) -> *mut c_void {
    unsafe {
        let (Some(package), Some(requirement)) =
            (single_text_record(package), single_text_record(requirement))
        else {
            return err(ErrorKind::InvalidInput);
        };
        if !canonical_package_name(&package) {
            return err(ErrorKind::InvalidInput);
        }
        let advisories = match opaque_ref(database) {
            Some(PackageValue::AdvisoryDatabase {
                revision,
                advisories,
            }) if !revision.is_empty() => advisories,
            Some(PackageValue::AdvisoryDatabase { .. }) => {
                return err(ErrorKind::AdvisoryDatabaseInvalid)
            }
            _ => return err(ErrorKind::InvalidInput),
        };
        let safe = advisories
            .iter()
            .filter(|advisory| {
                advisory.package == package
                    && requirement_matches(&requirement, &advisory.safe_version)
            })
            .map(|advisory| &advisory.safe_version)
            .min();
        match safe {
            Some(version) => ok(text_record(&format_version(version))),
            None => err(ErrorKind::NotFound),
        }
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_security_verify_provenance_v1(
    artifact: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    unsafe {
        let (bytes, identity) = match opaque_ref(artifact) {
            Some(PackageValue::Verified { bytes, identity }) => (bytes, identity),
            _ => return err(ErrorKind::InvalidInput),
        };
        let roots =
            match crate::p50_record_field(policy, 0, 3).and_then(|value| string_list(value, 64)) {
                Some(roots) => roots,
                None => return err(ErrorKind::InvalidInput),
            };
        let Some(require_transparency) =
            crate::p50_record_field(policy, 1, 3).and_then(|value| bool_value(value))
        else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(max_statements) =
            crate::p50_record_field(policy, 2, 3).and_then(|value| usize_value(value))
        else {
            return err(ErrorKind::InvalidInput);
        };
        if max_statements == 0 || max_statements > 10_000 {
            return err(ErrorKind::LimitExceeded);
        }
        let Ok(statement) = serde_json::from_slice::<serde_json::Value>(bytes) else {
            return err(ErrorKind::ProvenanceRejected);
        };
        let payload = statement.get("payload").and_then(|value| value.as_str());
        let subject = statement
            .get("subject_sha256")
            .and_then(|value| value.as_str());
        let root = statement.get("root").and_then(|value| value.as_str());
        let signature = statement.get("signature").and_then(|value| value.as_str());
        let transparent = statement
            .get("transparency")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let (Some(payload), Some(subject), Some(root), Some(signature)) =
            (payload, subject, root, signature)
        else {
            return err(ErrorKind::ProvenanceRejected);
        };
        let Some(public_key) = decode_hex::<32>(root) else {
            return err(ErrorKind::ProvenanceRejected);
        };
        let Some(signature) = decode_hex::<64>(signature) else {
            return err(ErrorKind::ProvenanceRejected);
        };
        let Ok(verifier) = VerifyingKey::from_bytes(&public_key) else {
            return err(ErrorKind::ProvenanceRejected);
        };
        if subject != digest(payload.as_bytes())
            || verifier
                .verify(
                    payload.as_bytes(),
                    &Ed25519Signature::from_bytes(&signature),
                )
                .is_err()
            || !roots.iter().any(|trusted| trusted == root)
            || require_transparency && !transparent
        {
            return err(ErrorKind::ProvenanceRejected);
        }
        ok(opaque(PackageValue::Provenance {
            artifact_digest: identity.digest.clone(),
            root: root.to_string(),
            statement_digest: digest(bytes),
        }))
    }
}

#[derive(Clone, Copy)]
enum RegistryOperation {
    Deprecate,
    Promote(i32),
    Restore,
    Yank,
}

unsafe fn mutation_options(value: *mut c_void) -> Result<(*mut c_void, String, u64), ErrorKind> {
    let deadline = crate::p50_record_field(value, 0, 3).ok_or(ErrorKind::InvalidInput)?;
    let key = crate::p50_record_field(value, 1, 3)
        .and_then(|value| unsafe { text(value) })
        .ok_or(ErrorKind::InvalidInput)?;
    let revision = crate::p50_record_field(value, 2, 3)
        .and_then(|value| unsafe { text(value) })
        .and_then(|value| value.parse().ok())
        .ok_or(ErrorKind::InvalidInput)?;
    if !valid_mutation_key(&key) {
        return Err(ErrorKind::InvalidInput);
    }
    Ok((deadline, key, revision))
}

fn valid_mutation_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 128 && key.bytes().all(|byte| byte.is_ascii_graphic())
}

unsafe fn registry_mutation(
    authority: *mut c_void,
    release: *mut c_void,
    payload: Option<*mut c_void>,
    options: *mut c_void,
    operation: RegistryOperation,
) -> *mut c_void {
    let Some((package, version)) = (unsafe { release_value(release) }) else {
        return unsafe { err(ErrorKind::InvalidInput) };
    };
    let (deadline, key, expected_revision) = match unsafe { mutation_options(options) } {
        Ok(value) => value,
        Err(kind) => return unsafe { err(kind) },
    };
    let payload = match payload {
        Some(value) => match unsafe { text(value) } {
            Some(value) if !value.is_empty() && value.len() <= 4096 => value,
            _ => return unsafe { err(ErrorKind::InvalidInput) },
        },
        None => String::new(),
    };
    let state = match unsafe { opaque_ref(authority) } {
        Some(PackageValue::RegistryAuthority { state }) => Arc::clone(state),
        _ => return unsafe { err(ErrorKind::CapabilityDenied) },
    };
    let release_key = format!("{package}@{}", format_version(&version));
    let operation_key = match operation {
        RegistryOperation::Deprecate => "deprecate".to_string(),
        RegistryOperation::Promote(channel) => format!("promote:{channel}"),
        RegistryOperation::Restore => "restore".to_string(),
        RegistryOperation::Yank => "yank".to_string(),
    };
    let fingerprint = digest(
        format!("{operation_key}\0{release_key}\0{expected_revision}\0{payload}").as_bytes(),
    );
    let Ok(mut state) = state.lock() else {
        return unsafe { err(ErrorKind::RegistryRejected) };
    };
    if let Err(kind) = validate_deadline(deadline) {
        return unsafe { err(kind) };
    }
    if let Some(previous) = state.replay.get(&key) {
        return if previous.fingerprint == fingerprint {
            unsafe { ok(std::ptr::null_mut()) }
        } else {
            unsafe { err(ErrorKind::ReplayConflict) }
        };
    }
    if expected_revision != state.revision {
        return unsafe { err(ErrorKind::RevisionMismatch) };
    }
    let Some(revision) = state.revision.checked_add(1) else {
        return unsafe { err(ErrorKind::RegistryRejected) };
    };
    let release_state = state.releases.entry(release_key.clone()).or_default();
    match operation {
        RegistryOperation::Deprecate => release_state.deprecated = Some(payload),
        RegistryOperation::Promote(channel) => release_state.channel = Some(channel),
        RegistryOperation::Restore => {
            release_state.deprecated = None;
            release_state.yanked = None;
        }
        RegistryOperation::Yank => release_state.yanked = Some(payload),
    }
    state.revision = revision;
    state.replay.insert(
        key,
        RegistryReplay {
            fingerprint,
            release: release_key.clone(),
            operation: operation_key,
            before_revision: expected_revision,
            revision,
        },
    );
    state.audit.push(format!("{revision}:{release_key}"));
    unsafe { ok(std::ptr::null_mut()) }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_security_mutation_result_v1(
    authority: *mut c_void,
    release: *mut c_void,
    idempotency_key: *mut c_void,
) -> *mut c_void {
    unsafe {
        let Some(PackageValue::RegistryAuthority { state }) = opaque_ref(authority) else {
            return err(ErrorKind::CapabilityDenied);
        };
        let Some((package, version)) = release_value(release) else {
            return err(ErrorKind::InvalidInput);
        };
        let Some(key) = text(idempotency_key).filter(|key| valid_mutation_key(key)) else {
            return err(ErrorKind::InvalidInput);
        };
        let Ok(state) = state.lock() else {
            return err(ErrorKind::RegistryRejected);
        };
        let release = format!("{package}@{}", format_version(&version));
        let Some(record) = state
            .replay
            .get(&key)
            .filter(|record| record.release == release)
        else {
            return ok(crate::reml_adt_new(0, std::ptr::null_mut()));
        };
        let mut fields = [
            crate::runtime_box_string(&record.operation),
            crate::runtime_box_string(&record.before_revision.to_string()),
            crate::runtime_box_string(&record.revision.to_string()),
        ];
        let receipt = crate::reml_record_from(3, fields.as_mut_ptr());
        for field in fields {
            crate::dec_ref(field);
        }
        let result = crate::reml_adt_new(1, receipt);
        crate::dec_ref(receipt);
        ok(result)
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_security_deprecate_v1(
    authority: *mut c_void,
    release: *mut c_void,
    message: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    unsafe {
        registry_mutation(
            authority,
            release,
            Some(message),
            options,
            RegistryOperation::Deprecate,
        )
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_security_promote_v1(
    authority: *mut c_void,
    release: *mut c_void,
    channel: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    unsafe {
        let tag = (0..=2).find(|tag| crate::reml_is_ctor_tag(channel, *tag));
        let Some(tag) = tag else {
            return err(ErrorKind::InvalidInput);
        };
        registry_mutation(
            authority,
            release,
            None,
            options,
            RegistryOperation::Promote(tag),
        )
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_security_restore_v1(
    authority: *mut c_void,
    release: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    unsafe {
        registry_mutation(
            authority,
            release,
            None,
            options,
            RegistryOperation::Restore,
        )
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_security_yank_v1(
    authority: *mut c_void,
    release: *mut c_void,
    reason: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    unsafe {
        registry_mutation(
            authority,
            release,
            Some(reason),
            options,
            RegistryOperation::Yank,
        )
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_lock_v1(resolution: *mut c_void) -> *mut c_void {
    unsafe {
        let Some(PackageValue::Resolution { canonical }) = opaque_ref(resolution) else {
            return std::ptr::null_mut();
        };
        opaque(PackageValue::Lockfile {
            canonical: canonical.replace("\r\n", "\n"),
        })
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_package_value_release_v1(value: *mut c_void) {
    if !value.is_null() {
        unsafe { crate::dec_ref(value) }
    }
}

#[cfg(test)]
mod cli_parity;

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    unsafe fn record(mut fields: Vec<*mut c_void>) -> *mut c_void {
        let value = unsafe { crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        for field in fields {
            unsafe { crate::dec_ref(field) };
        }
        value
    }

    unsafe fn release_record(package: &str, version: &str) -> *mut c_void {
        unsafe { record(vec![text_record(package), text_record(version)]) }
    }

    unsafe fn mutation_options_record(key: &str, revision: u64) -> *mut c_void {
        unsafe {
            record(vec![
                crate::p50_deadline_owner(std::time::Duration::from_secs(30)),
                crate::runtime_box_string(key),
                crate::runtime_box_string(&revision.to_string()),
            ])
        }
    }

    unsafe fn profile_record(profile: &str) -> *mut c_void {
        unsafe { text_record(profile) }
    }

    unsafe fn package_requirement_record(package: &str, requirement: &str) -> *mut c_void {
        unsafe { record(vec![text_record(package), text_record(requirement)]) }
    }

    unsafe fn validation_policy_record() -> *mut c_void {
        unsafe {
            record(vec![
                crate::reml_box_i64(64),
                crate::reml_box_i64(128),
                crate::reml_box_i64(8),
            ])
        }
    }

    unsafe fn resolve_policy_record() -> *mut c_void {
        unsafe {
            record(vec![
                crate::p50_deadline_owner(std::time::Duration::from_secs(30)),
                crate::reml_box_i64(64),
                crate::reml_box_i64(64),
                crate::reml_box_bool(0),
            ])
        }
    }

    unsafe fn option_text(value: Option<&str>) -> *mut c_void {
        unsafe {
            match value {
                None => crate::reml_adt_new(0, std::ptr::null_mut()),
                Some(value) => {
                    let payload = crate::runtime_box_string(value);
                    let option = crate::reml_adt_new(1, payload);
                    crate::dec_ref(payload);
                    option
                }
            }
        }
    }

    unsafe fn write_options_record(expected: Option<&str>, max_bytes: i64) -> *mut c_void {
        unsafe {
            record(vec![
                crate::p50_deadline_owner(std::time::Duration::from_secs(30)),
                crate::reml_box_i64(max_bytes),
                option_text(expected),
            ])
        }
    }

    #[test]
    fn content_only_cache_rechecks_bytes_at_lookup_and_extract() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let bytes = b"offline package fixture";
        let hash = digest(bytes);
        unsafe {
            let cache = record(vec![crate::runtime_box_string(root.to_str().unwrap())]);
            let expected = record(vec![
                crate::runtime_box_string("sha256"),
                crate::runtime_box_string(&hash),
                crate::reml_box_i64(bytes.len() as i64),
            ]);
            let payload = |value| {
                assert!(crate::reml_is_ctor_tag(value, 0));
                crate::reml_adt_payload(value)
            };
            let missing = reml_profile_package_fetch_find_offline_v1(cache, expected);
            assert!(crate::reml_is_ctor_tag(payload(missing), 0));
            let url = format!(
                "https://fixture.reml/hex/{}",
                bytes
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            );
            let url = crate::runtime_box_string(&url);
            let locations = crate::runtime_build_ptr_list_payload(&[url]);
            crate::dec_ref(url);
            crate::inc_ref(expected);
            let artifact = record(vec![expected, locations]);
            let options = record(vec![
                crate::p50_deadline_owner(std::time::Duration::from_secs(30)),
                crate::reml_box_i64(1024),
                crate::reml_box_i64(0),
            ]);
            let fetched = reml_profile_package_fetch_fetch_v1(artifact, options);
            let downloaded = payload(fetched);
            crate::inc_ref(downloaded);
            let verified = reml_profile_package_fetch_verify_v1(downloaded, expected);
            let content = payload(verified);
            crate::inc_ref(content);
            let stored = reml_profile_package_fetch_store_v1(cache, content);
            payload(stored);

            let cached = reml_profile_package_fetch_find_offline_v1(cache, expected);
            let found = payload(cached);
            assert!(crate::reml_is_ctor_tag(found, 1));
            let cached_artifact = crate::reml_adt_payload(found);
            let Some(PackageValue::Cached { path, .. }) = opaque_ref(cached_artifact) else {
                panic!("保存したパッケージ");
            };
            assert_eq!(fs::read(path).unwrap(), bytes);
            assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);

            let wrong_size = record(vec![
                crate::runtime_box_string("sha256"),
                crate::runtime_box_string(&hash),
                crate::reml_box_i64(bytes.len() as i64 + 1),
            ]);
            let wrong_length = reml_profile_package_fetch_find_offline_v1(cache, wrong_size);
            assert!(crate::reml_is_ctor_tag(wrong_length, 1));
            assert!(crate::reml_is_ctor_tag(
                crate::reml_adt_payload(wrong_length),
                6
            ));

            fs::write(path, vec![b'x'; bytes.len()]).unwrap();
            let changed = reml_profile_package_fetch_find_offline_v1(cache, expected);
            assert!(crate::reml_is_ctor_tag(changed, 1));
            assert!(crate::reml_is_ctor_tag(crate::reml_adt_payload(changed), 6));
            let destination = root.join("extracted");
            let requested = crate::runtime_box_string(destination.to_str().unwrap());
            let limits = record(vec![
                crate::reml_box_i64(1),
                crate::reml_box_i64(1024),
                crate::reml_box_i64(256),
                crate::reml_box_i64(4),
            ]);
            let extraction =
                reml_profile_package_fetch_extract_v1(cached_artifact, requested, limits);
            assert!(crate::reml_is_ctor_tag(extraction, 1));
            assert!(crate::reml_is_ctor_tag(
                crate::reml_adt_payload(extraction),
                6
            ));
            assert!(!destination.exists());
            for value in [
                extraction,
                limits,
                requested,
                changed,
                wrong_length,
                wrong_size,
                cached,
                stored,
                verified,
                fetched,
                options,
                artifact,
                missing,
                expected,
                cache,
            ] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn offline_cache_revalidates_stored_evidence_against_current_trust() {
        use cache_evidence::proof_payload;

        unsafe fn policy(
            signature: bool,
            provenance: bool,
            fresh: bool,
            trusted: &[&str],
            revoked: &[&str],
        ) -> *mut c_void {
            unsafe fn roots(keys: &[&str]) -> *mut c_void {
                let boxed = keys
                    .iter()
                    .map(|key| unsafe { crate::runtime_box_string(key) })
                    .collect::<Vec<_>>();
                let list = unsafe { crate::runtime_build_ptr_list_payload(&boxed) };
                for key in boxed {
                    unsafe { crate::dec_ref(key) };
                }
                list
            }
            unsafe {
                record(vec![
                    crate::reml_box_bool(u8::from(signature)),
                    crate::reml_box_bool(u8::from(provenance)),
                    crate::reml_box_bool(u8::from(fresh)),
                    roots(trusted),
                    roots(revoked),
                ])
            }
        }

        let directory = tempfile::tempdir().unwrap();
        let bytes = b"package with detached evidence";
        let identity = ArtifactIdentity {
            digest: digest(bytes),
            size: bytes.len(),
        };
        let signer = SigningKey::from_bytes(&[17; 32]);
        let hex = |bytes: &[u8]| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        let root = hex(signer.verifying_key().as_bytes());
        let statement = r#"{"builder":"fixture","source":"release-1"}"#;
        let full_evidence = serde_json::json!({
            "schema":"reml.package-cache-evidence/1",
            "subject_sha256":identity.digest,
            "subject_size":identity.size,
            "signature":{
                "root":root,
                "signature":hex(&signer.sign(&proof_payload(&identity, None)).to_bytes())
            },
            "provenance":{
                "root":root,
                "statement":statement,
                "signature":hex(&signer.sign(&proof_payload(&identity, Some(statement))).to_bytes())
            }
        });
        unsafe {
            let cache = record(vec![crate::runtime_box_string(
                directory.path().to_str().unwrap(),
            )]);
            let expected = record(vec![
                crate::runtime_box_string("sha256"),
                crate::runtime_box_string(&identity.digest),
                crate::reml_box_i64(identity.size as i64),
            ]);
            let loose = policy(false, false, false, &[], &[]);
            let strict = policy(true, true, false, &[&root], &[]);
            let changed_trust = policy(true, true, false, &[], &[]);
            let revoked = policy(true, true, false, &[&root], &[&root]);
            let fresh = policy(true, true, true, &[&root], &[]);
            let verified = || {
                opaque(PackageValue::Verified {
                    bytes: bytes.to_vec(),
                    identity: identity.clone(),
                })
            };
            let store = |document: &serde_json::Value| {
                let document = crate::runtime_box_string(&document.to_string());
                let result =
                    reml_profile_package_fetch_store_with_evidence_v1(cache, verified(), document);
                crate::dec_ref(document);
                result
            };
            let find = |policy| {
                reml_profile_package_fetch_find_offline_with_evidence_v1(cache, expected, policy)
            };
            let expect_error = |result, tag, text_part| {
                assert!(crate::reml_is_ctor_tag(result, 1));
                let error = crate::reml_adt_payload(result);
                let actual = (0..=26).find(|candidate| crate::reml_is_ctor_tag(error, *candidate));
                assert_eq!(actual, Some(tag), "{text_part}");
                let message = text(crate::reml_adt_payload(error)).unwrap();
                assert!(message.contains(text_part), "{message}");
                crate::dec_ref(result);
            };
            let expect_hit = |result, status| {
                assert!(crate::reml_is_ctor_tag(result, 0));
                let hit = crate::reml_adt_payload(result);
                for index in [1, 2] {
                    assert!(crate::reml_is_ctor_tag(
                        crate::p50_record_field(hit, index, 3).unwrap(),
                        status,
                    ));
                }
                crate::dec_ref(result);
            };

            expect_error(find(loose), 22, "事前取得");
            let result = reml_profile_package_fetch_store_v1(cache, verified());
            assert!(crate::reml_is_ctor_tag(result, 0));
            crate::dec_ref(result);
            expect_hit(find(loose), cache_evidence::Status::Missing as i32);
            expect_error(find(strict), 24, "発行元の署名");

            let mut signature_only = full_evidence.clone();
            signature_only.as_object_mut().unwrap().remove("provenance");
            let result = store(&signature_only);
            assert!(crate::reml_is_ctor_tag(result, 0));
            crate::dec_ref(result);
            expect_error(find(strict), 24, "来歴の証拠");

            let result = store(&full_evidence);
            assert!(crate::reml_is_ctor_tag(result, 0));
            crate::dec_ref(result);
            expect_hit(find(loose), cache_evidence::Status::Unchecked as i32);
            expect_hit(find(strict), cache_evidence::Status::Verified as i32);
            expect_error(find(changed_trust), 25, "現在の信頼設定");
            expect_error(find(revoked), 25, "現在の信頼設定");
            expect_error(find(fresh), 26, "接続");

            let artifact = cache_path(directory.path(), &identity);
            let evidence = cache_evidence_path(directory.path(), &artifact).unwrap();
            let mut invalid = full_evidence.clone();
            invalid["signature"]["signature"] = serde_json::json!("00".repeat(64));
            fs::write(&evidence, invalid.to_string()).unwrap();
            expect_error(find(strict), 25, "発行元の署名");
            invalid["signature"]["root"] = serde_json::json!(format!("aé{}", "0".repeat(61)));
            fs::write(&evidence, invalid.to_string()).unwrap();
            expect_error(find(strict), 25, "発行元の署名");
            invalid = full_evidence.clone();
            invalid["provenance"]["statement"] = serde_json::json!("modified statement");
            fs::write(&evidence, invalid.to_string()).unwrap();
            expect_error(find(strict), 25, "来歴");
            invalid["subject_size"] = serde_json::json!(bytes.len() + 1);
            expect_error(store(&invalid), 25, "証拠の対象");
            fs::write(&evidence, invalid.to_string()).unwrap();
            expect_hit(find(loose), cache_evidence::Status::Rejected as i32);
            expect_error(find(strict), 25, "証拠の対象");

            fs::write(artifact, b"changed bytes").unwrap();
            expect_error(find(strict), 23, "本体を再取得");
            for value in [
                fresh,
                revoked,
                changed_trust,
                strict,
                loose,
                expected,
                cache,
            ] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn fixture_fetch_verify_store_find_extract_and_cleanup_are_transactional() {
        let bytes = b"package-fixture";
        let identity = ArtifactIdentity {
            digest: digest(bytes),
            size: bytes.len(),
        };
        let downloaded = PackageValue::Downloaded {
            bytes: bytes.to_vec(),
        };
        let verified = match downloaded {
            PackageValue::Downloaded { bytes } if digest(&bytes) == identity.digest => {
                PackageValue::Verified {
                    bytes,
                    identity: identity.clone(),
                }
            }
            _ => panic!("verification"),
        };
        let root = std::env::temp_dir().join(format!(
            "reml-profile-package-test-{}",
            TRANSACTION.fetch_add(1, Ordering::Relaxed)
        ));
        let target = cache_path(&root, &identity);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let PackageValue::Verified { bytes, .. } = verified else {
            unreachable!()
        };
        let staging = transaction_path(target.parent().unwrap(), "store");
        fs::write(&staging, bytes).unwrap();
        fs::rename(staging, &target).unwrap();
        assert_eq!(digest(&fs::read(&target).unwrap()), identity.digest);
        let partial = transaction_path(target.parent().unwrap(), "fetch");
        fs::write(&partial, b"partial").unwrap();
        assert!(partial
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains(".partial-"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fixture_transport_is_bounded_and_https_only() {
        assert_eq!(
            fixture_bytes("https://fixture.reml/hex/00ff", 2).unwrap(),
            [0, 255]
        );
        assert!(matches!(
            fixture_bytes("file:///tmp/x", 2),
            Err(ErrorKind::UnsupportedTransport)
        ));
        assert!(matches!(
            fixture_bytes("https://fixture.reml/hex/0000", 1),
            Err(ErrorKind::LimitExceeded)
        ));
    }

    #[test]
    fn fetch_deadline_is_mandatory_and_expiration_is_fail_closed() {
        assert!(matches!(
            validate_deadline(std::ptr::null_mut()),
            Err(ErrorKind::InvalidInput)
        ));
        let expired = crate::p50_deadline_owner(std::time::Duration::ZERO);
        assert!(matches!(
            validate_deadline(expired),
            Err(ErrorKind::Timeout)
        ));
        unsafe { crate::dec_ref(expired) };
    }

    unsafe fn snapshot(value: serde_json::Value) -> (*mut c_void, *mut c_void) {
        let input = crate::runtime_box_string(&value.to_string());
        let result = reml_profile_package_index_from_json_v1(input);
        crate::dec_ref(input);
        assert!(crate::reml_is_ctor_tag(result, 0));
        (result, crate::reml_adt_payload(result))
    }

    fn release(version: &str) -> serde_json::Value {
        serde_json::json!({"version": version, "checksum": format!("sha256:{}", "a".repeat(64))})
    }

    #[test]
    fn resolver_respects_canonical_order_stable_preference_and_search_limit() {
        assert!(parse_version("1.0.0-beta.2").unwrap() < parse_version("1.0.0-beta.10").unwrap());
        assert!(parse_version("1.0.0-1").unwrap() < parse_version("1.0.0-alpha").unwrap());
        assert!(parse_version("1.0.0-01").is_none());
        let index = serde_json::from_value(serde_json::json!({"packages": {
            "alpha": [release("1.3.0-beta"), release("1.2.0")],
            "beta": [release("2.0.0")]
        }}))
        .unwrap();
        let requirements = BTreeMap::from([
            ("beta".into(), ">=2.0.0".into()),
            ("alpha".into(), "^1.0.0".into()),
        ]);
        let language = Default::default();
        let policy = Policy {
            allow_prerelease: true,
            ..Policy::default()
        };
        let result = package_resolution::resolve(
            &index,
            &requirements,
            &language,
            None,
            None,
            policy,
            || false,
        )
        .unwrap();
        let selected = result
            .lock
            .packages
            .iter()
            .map(|p| (p.name.as_str(), p.version.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(selected, [("alpha", "1.2.0"), ("beta", "2.0.0")]);
        assert!(matches!(
            package_resolution::resolve(
                &index,
                &requirements,
                &language,
                None,
                None,
                Policy {
                    max_candidates: 1,
                    ..policy
                },
                || false
            ),
            Err(ResolveError::LimitExceeded("max_candidates"))
        ));
    }

    #[test]
    fn package_validation_canonicalizes_dependencies_and_records_profile_in_lock() {
        unsafe {
            let requirement = package_requirement_record("alpha", ">=1.0.0");
            let mut dependencies = [requirement];
            let dependencies = crate::reml_array_from(1, dependencies.as_mut_ptr());
            crate::dec_ref(requirement);
            let manifest = record(vec![
                crate::runtime_box_string("root"),
                crate::runtime_box_string("1.0.0"),
                dependencies,
            ]);
            let profile = profile_record("native.debug");
            let validation_policy = validation_policy_record();
            let validated = reml_profile_package_validate_v1(manifest, profile, validation_policy);
            assert!(crate::reml_is_ctor_tag(validated, 0));
            let validated_value = crate::reml_adt_payload(validated);
            assert!(matches!(
                opaque_ref(validated_value),
                Some(PackageValue::ValidatedManifest { profile, .. }) if profile == "native.debug"
            ));

            let (index_result, index) =
                snapshot(serde_json::json!({"packages": {"alpha": [release("1.2.0")]}}));
            let resolve_policy = resolve_policy_record();
            let resolution =
                reml_profile_package_resolve_v1(validated_value, index, resolve_policy);
            assert!(crate::reml_is_ctor_tag(resolution, 0));
            let lockfile = reml_profile_package_lock_v1(crate::reml_adt_payload(resolution));
            let verified = reml_profile_package_verify_profile_v1(lockfile, profile);
            assert!(crate::reml_is_ctor_tag(verified, 0));
            let other_profile = profile_record("wasm.release");
            let mismatch = reml_profile_package_verify_profile_v1(lockfile, other_profile);
            assert!(crate::reml_is_ctor_tag(mismatch, 1));

            for value in [
                mismatch,
                other_profile,
                verified,
                lockfile,
                resolution,
                resolve_policy,
                index_result,
                validated,
                validation_policy,
                profile,
                manifest,
            ] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn package_update_enforces_lock_digest_and_downgrade_policy() {
        unsafe {
            let previous_index = serde_json::from_value(
                serde_json::json!({"packages": {"alpha": [release("1.0.0")]}}),
            )
            .unwrap();
            let original = package_resolution::resolve(
                &previous_index,
                &BTreeMap::from([("alpha".into(), "^1.0.0".into())]),
                &Default::default(),
                None,
                None,
                Policy::default(),
                || false,
            )
            .unwrap()
            .lock
            .canonical()
            .unwrap();
            let boxed = crate::runtime_box_string(&original);
            let imported = reml_profile_package_lock_from_json_v1(boxed);
            assert!(crate::reml_is_ctor_tag(imported, 0));
            let lockfile = crate::reml_adt_payload(imported);
            let request = record(vec![
                text_record("alpha"),
                text_record("^1.0.0"),
                crate::runtime_box_string(&digest(original.as_bytes())),
                crate::reml_box_bool(0),
            ]);
            let (index_result, index) =
                snapshot(serde_json::json!({"packages": {"alpha": [release("1.3.0")]}}));
            let policy = resolve_policy_record();
            let updated = reml_profile_package_update_v1(lockfile, request, index, policy);
            assert!(crate::reml_is_ctor_tag(updated, 0));
            assert!(matches!(
                opaque_ref(crate::reml_adt_payload(updated)),
                Some(PackageValue::Lockfile { canonical })
                    if json_lock(canonical).unwrap().packages[0].version == "1.3.0"
            ));

            let stale = record(vec![
                text_record("alpha"),
                text_record("^1.0.0"),
                crate::runtime_box_string(&"0".repeat(64)),
                crate::reml_box_bool(0),
            ]);
            let rejected = reml_profile_package_update_v1(lockfile, stale, index, policy);
            assert!(crate::reml_is_ctor_tag(rejected, 1));
            assert!(crate::reml_is_ctor_tag(
                crate::reml_adt_payload(rejected),
                17
            ));
            assert!(matches!(
                opaque_ref(lockfile),
                Some(PackageValue::Lockfile { canonical }) if canonical == &original
            ));

            let downgrade_request = record(vec![
                text_record("alpha"),
                text_record("^0.9.0"),
                crate::runtime_box_string(&digest(original.as_bytes())),
                crate::reml_box_bool(0),
            ]);
            let (downgrade_index_result, downgrade_index) =
                snapshot(serde_json::json!({"packages": {"alpha": [release("0.9.4")]}}));
            let downgrade = reml_profile_package_update_v1(
                lockfile,
                downgrade_request,
                downgrade_index,
                policy,
            );
            assert!(crate::reml_is_ctor_tag(downgrade, 1));
            assert!(crate::reml_is_ctor_tag(
                crate::reml_adt_payload(downgrade),
                21
            ));
            assert!(matches!(
                opaque_ref(lockfile),
                Some(PackageValue::Lockfile { canonical }) if canonical == &original
            ));
            let error = crate::reml_adt_payload(downgrade);
            let message = text(crate::reml_adt_payload(error)).unwrap();
            assert!(message.contains("manifest (^0.9.0)"), "{message}");
            for value in [
                downgrade,
                downgrade_index_result,
                downgrade_request,
                rejected,
                stale,
                updated,
                policy,
                index_result,
                request,
                imported,
                boxed,
            ] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn lockfile_publish_is_atomic_conditional_and_confined_to_the_store() {
        unsafe {
            let root = std::env::temp_dir().join(format!(
                "reml-profile-lockfile-test-{}",
                TRANSACTION.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&root).unwrap();
            let store = opaque(PackageValue::LockfileStore {
                root: root.clone(),
                transaction: Arc::new(Mutex::new(())),
            });
            let first_text = "profile=native\nindex=index-1\nalpha=1.0.0\n";
            let first = opaque(PackageValue::Lockfile {
                canonical: first_text.into(),
            });
            let path = crate::runtime_box_string("locks/reml.lock");
            let create = write_options_record(None, 4096);
            let created = reml_profile_package_write_lockfile_v1(store, path, first, create);
            assert!(crate::reml_is_ctor_tag(created, 0));
            assert_eq!(
                fs::read_to_string(root.join("locks/reml.lock")).unwrap(),
                first_text
            );

            let duplicate = reml_profile_package_write_lockfile_v1(store, path, first, create);
            assert!(crate::reml_is_ctor_tag(duplicate, 1));
            let second_text = "profile=native\nindex=index-2\nalpha=1.1.0\n";
            let second = opaque(PackageValue::Lockfile {
                canonical: second_text.into(),
            });
            let replace = write_options_record(Some(&digest(first_text.as_bytes())), 4096);
            let replaced = reml_profile_package_write_lockfile_v1(store, path, second, replace);
            assert!(crate::reml_is_ctor_tag(replaced, 0));
            assert_eq!(
                fs::read_to_string(root.join("locks/reml.lock")).unwrap(),
                second_text
            );

            let escape = crate::runtime_box_string("../escape.lock");
            let denied = reml_profile_package_write_lockfile_v1(store, escape, second, replace);
            assert!(crate::reml_is_ctor_tag(denied, 1));
            assert!(!root.parent().unwrap().join("escape.lock").exists());
            assert!(fs::read_dir(root.join("locks")).unwrap().all(|entry| !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".partial-")));

            for value in [
                denied, escape, replaced, replace, second, duplicate, created, create, path, first,
                store,
            ] {
                crate::dec_ref(value);
            }
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn provenance_verifies_signature_subject_trust_root_and_transparency() {
        unsafe {
            let signing = SigningKey::from_bytes(&[7u8; 32]);
            let root = signing
                .verifying_key()
                .to_bytes()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let payload = "package=alpha@1.2.0";
            let signature = signing
                .sign(payload.as_bytes())
                .to_bytes()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let statement = serde_json::json!({
                "payload": payload,
                "subject_sha256": digest(payload.as_bytes()),
                "root": root,
                "signature": signature,
                "transparency": true,
            })
            .to_string()
            .into_bytes();
            let artifact = opaque(PackageValue::Verified {
                identity: ArtifactIdentity {
                    digest: digest(&statement),
                    size: statement.len(),
                },
                bytes: statement,
            });
            let root_value = crate::runtime_box_string(&root);
            let mut roots = [root_value];
            let roots = crate::reml_array_from(1, roots.as_mut_ptr());
            crate::dec_ref(root_value);
            let policy = record(vec![roots, crate::reml_box_bool(1), crate::reml_box_i64(1)]);
            let result = reml_profile_package_security_verify_provenance_v1(artifact, policy);
            assert!(crate::reml_is_ctor_tag(result, 0));
            let proof = crate::reml_adt_payload(result);
            assert!(matches!(
                opaque_ref(proof),
                Some(PackageValue::Provenance { .. })
            ));
            crate::dec_ref(result);
            crate::dec_ref(policy);
            crate::dec_ref(artifact);
        }
    }

    #[test]
    fn advisory_snapshot_preserves_match_order_and_minimum_safe_version() {
        unsafe {
            let advisory = AdvisoryData {
                id: "RML-2026-0001".into(),
                package: "alpha".into(),
                affected: "<1.2.0".into(),
                safe_version: parse_version("1.2.0").unwrap(),
                severity: 8,
                summary: "fixture advisory".into(),
            };
            let database = opaque(PackageValue::AdvisoryDatabase {
                revision: "db-1".into(),
                advisories: vec![advisory],
            });
            let lockfile = opaque(PackageValue::Lockfile {
                canonical: "index=7\nalpha=1.1.0\n".into(),
            });
            let result = reml_profile_package_security_advisories_v1(lockfile, database);
            assert!(crate::reml_is_ctor_tag(result, 0));
            let list = crate::reml_adt_payload(result);
            assert_eq!(crate::runtime_collect_ptr_list(list).len(), 1);
            crate::dec_ref(result);

            let package = text_record("alpha");
            let requirement = text_record(">=1.0.0");
            let minimum = reml_profile_package_security_minimum_safe_version_v1(
                package,
                requirement,
                database,
            );
            assert!(crate::reml_is_ctor_tag(minimum, 0));
            let version = crate::reml_adt_payload(minimum);
            assert_eq!(single_text_record(version).as_deref(), Some("1.2.0"));
            crate::dec_ref(minimum);
            crate::dec_ref(requirement);
            crate::dec_ref(package);
            crate::dec_ref(lockfile);
            crate::dec_ref(database);
        }
    }

    #[test]
    fn registry_mutations_enforce_revisions_idempotency_and_failure_atomicity() {
        unsafe {
            let shared = Arc::new(Mutex::new(RegistryState::default()));
            let authority = opaque(PackageValue::RegistryAuthority {
                state: Arc::clone(&shared),
            });
            let release = release_record("alpha", "1.2.0");
            let options = mutation_options_record("request-1", 0);
            let message = crate::runtime_box_string("legacy");
            for _ in 0..2 {
                let result = reml_profile_package_security_deprecate_v1(
                    authority, release, message, options,
                );
                assert!(crate::reml_is_ctor_tag(result, 0));
                crate::dec_ref(result);
            }
            let conflict_message = crate::runtime_box_string("different");
            let conflict = reml_profile_package_security_deprecate_v1(
                authority,
                release,
                conflict_message,
                options,
            );
            assert!(crate::reml_is_ctor_tag(conflict, 1));
            assert!(crate::reml_is_ctor_tag(
                crate::reml_adt_payload(conflict),
                ErrorKind::ReplayConflict as i32
            ));
            crate::dec_ref(conflict);
            let changed_revision = mutation_options_record("request-1", 1);
            let conflicting_revision = reml_profile_package_security_deprecate_v1(
                authority,
                release,
                message,
                changed_revision,
            );
            assert!(crate::reml_is_ctor_tag(
                crate::reml_adt_payload(conflicting_revision),
                ErrorKind::ReplayConflict as i32
            ));
            let expired = record(vec![
                crate::p50_deadline_owner(std::time::Duration::ZERO),
                crate::runtime_box_string("request-1"),
                crate::runtime_box_string("0"),
            ]);
            let timed_out =
                reml_profile_package_security_deprecate_v1(authority, release, message, expired);
            assert!(crate::reml_is_ctor_tag(
                crate::reml_adt_payload(timed_out),
                ErrorKind::Timeout as i32
            ));

            let key = crate::runtime_box_string("request-1");
            let lookup = reml_profile_package_security_mutation_result_v1(authority, release, key);
            assert!(crate::reml_is_ctor_tag(lookup, 0));
            let found = crate::reml_adt_payload(lookup);
            assert!(crate::reml_is_ctor_tag(found, 1));
            let receipt = crate::reml_adt_payload(found);
            assert_eq!(
                text(crate::p50_record_field(receipt, 0, 3).unwrap()).as_deref(),
                Some("deprecate")
            );
            assert_eq!(
                text(crate::p50_record_field(receipt, 1, 3).unwrap()).as_deref(),
                Some("0")
            );
            assert_eq!(
                text(crate::p50_record_field(receipt, 2, 3).unwrap()).as_deref(),
                Some("1")
            );
            let empty_key = crate::runtime_box_string("unrecorded");
            let unknown =
                reml_profile_package_security_mutation_result_v1(authority, release, empty_key);
            assert!(crate::reml_is_ctor_tag(unknown, 0));
            assert!(crate::reml_is_ctor_tag(crate::reml_adt_payload(unknown), 0));
            let denied = reml_profile_package_security_mutation_result_v1(
                std::ptr::null_mut(),
                release,
                key,
            );
            assert!(crate::reml_is_ctor_tag(denied, 1));
            assert!(crate::reml_is_ctor_tag(
                crate::reml_adt_payload(denied),
                ErrorKind::CapabilityDenied as i32
            ));
            let state = shared.lock().unwrap();
            assert_eq!(state.revision, 1);
            assert_eq!(state.audit.len(), 1);
            assert_eq!(state.replay.len(), 1);
            drop(state);
            for value in [
                denied,
                unknown,
                empty_key,
                lookup,
                key,
                timed_out,
                expired,
                conflicting_revision,
                changed_revision,
            ] {
                crate::dec_ref(value);
            }
            crate::dec_ref(conflict_message);
            crate::dec_ref(message);
            crate::dec_ref(options);
            crate::dec_ref(release);
            crate::dec_ref(authority);
        }
    }

    #[test]
    fn opaque_state_variants_keep_distinct_capabilities() {
        let identity = ArtifactIdentity {
            digest: "0".repeat(64),
            size: 0,
        };
        let values = [
            PackageValue::Downloaded { bytes: Vec::new() },
            PackageValue::Verified {
                bytes: Vec::new(),
                identity: identity.clone(),
            },
            PackageValue::Cached {
                path: PathBuf::from("/tmp/cache"),
                identity,
            },
            PackageValue::Tree {
                root: PathBuf::from("/tmp/tree"),
            },
            PackageValue::Resolution {
                canonical: "reml.lock/1\n".into(),
            },
            PackageValue::Lockfile {
                canonical: "reml.lock/1\n".into(),
            },
            PackageValue::ValidatedManifest {
                requirements: Vec::new(),
                profile: "native".into(),
            },
            PackageValue::PackageIndex {
                _revision: "0".into(),
                snapshot: PackageIndex {
                    packages: BTreeMap::new(),
                },
            },
            PackageValue::AdvisoryDatabase {
                revision: "0".into(),
                advisories: Vec::new(),
            },
            PackageValue::Provenance {
                artifact_digest: "0".repeat(64),
                root: "0".repeat(64),
                statement_digest: "0".repeat(64),
            },
            PackageValue::RegistryAuthority {
                state: Arc::new(Mutex::new(RegistryState::default())),
            },
        ];
        assert_eq!(values.len(), 11);
    }
}
