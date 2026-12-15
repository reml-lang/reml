//! Toolchain installer that verifies the installation before committing it.

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use reml_contracts::cli::CanonicalTarget;
use reml_contracts::target_profile::{TargetProfileDocument, TARGET_PROFILE_SCHEMA};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;
use toml_edit::{DocumentMut, Item};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToolchainArtifact {
    pub path: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToolchainManifest {
    pub profile_id: String,
    pub canonical_target: CanonicalTarget,
    pub runtime_revision: String,
    pub stdlib_version: String,
    pub capabilities: Vec<String>,
    pub artifacts: Vec<ToolchainArtifact>,
    pub signature: String,
}

#[derive(Clone, Debug)]
pub struct ToolchainInstallRequest {
    pub manifest_source: String,
    pub home: PathBuf,
    pub public_key_hex: String,
    pub allowed_capabilities: Vec<String>,
}

pub fn install_toolchain(request: &ToolchainInstallRequest) -> Result<ToolchainManifest, String> {
    let manifest_bytes = fetch(&request.manifest_source)?;
    let manifest_text = std::str::from_utf8(&manifest_bytes)
        .map_err(|error| format!("toolchain.manifest.encoding_invalid: {error}"))?;
    let manifest = parse_manifest(manifest_text)?;
    verify_manifest(
        &manifest,
        &request.public_key_hex,
        &request.allowed_capabilities,
    )?;

    let mut downloaded = Vec::new();
    for artifact in &manifest.artifacts {
        validate_relative_path(&artifact.path)?;
        let bytes = fetch(&artifact.url)?;
        if hex_sha256(&bytes) != artifact.sha256.to_ascii_lowercase() {
            return Err(format!(
                "toolchain.artifact.hash_mismatch: {}",
                artifact.path
            ));
        }
        downloaded.push((artifact.path.clone(), bytes));
    }

    let toolchains = request.home.join("toolchains");
    let profiles = request.home.join("profiles");
    fs::create_dir_all(&toolchains).map_err(|error| error.to_string())?;
    fs::create_dir_all(&profiles).map_err(|error| error.to_string())?;
    let destination = toolchains.join(&manifest.profile_id);
    let profile_path = profiles.join(format!("{}.json", manifest.profile_id));
    let transaction = std::process::id();
    let staging = toolchains.join(format!(".{}.next-{transaction}", manifest.profile_id));
    let backup = toolchains.join(format!(".{}.previous-{transaction}", manifest.profile_id));
    let profile_next = profiles.join(format!(".{}.next-{transaction}", manifest.profile_id));
    let profile_backup = profiles.join(format!(".{}.previous-{transaction}", manifest.profile_id));
    for path in [&staging, &backup, &profile_next, &profile_backup] {
        if path.exists() {
            return Err("toolchain.install.transaction_conflict".into());
        }
    }
    fs::create_dir(&staging).map_err(|error| error.to_string())?;
    let prepare = (|| {
        for (path, bytes) in downloaded {
            let target = staging.join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::write(target, bytes).map_err(|error| error.to_string())?;
        }
        fs::write(staging.join("toolchain-manifest.toml"), &manifest_bytes)
            .map_err(|error| error.to_string())?;
        let profile = TargetProfileDocument {
            schema: TARGET_PROFILE_SCHEMA.into(),
            id: manifest.profile_id.clone(),
            canonical_target: manifest.canonical_target,
            stdlib_version: Some(manifest.stdlib_version.clone()),
            runtime_revision: Some(manifest.runtime_revision.clone()),
            capabilities: manifest.capabilities.clone(),
        };
        fs::write(
            &profile_next,
            serde_json::to_vec_pretty(&profile).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())
    })();
    if let Err(error) = prepare {
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_file(&profile_next);
        return Err(format!("toolchain.install.prepare_failed: {error}"));
    }
    commit_pair(
        &staging,
        &destination,
        &backup,
        &profile_next,
        &profile_path,
        &profile_backup,
    )?;
    Ok(manifest)
}

pub fn verify_installed_toolchain(
    home: &Path,
    profile_id: &str,
    public_key_hex: &str,
    allowed_capabilities: &[String],
) -> Result<ToolchainManifest, String> {
    let root = home.join("toolchains").join(profile_id);
    let text = fs::read_to_string(root.join("toolchain-manifest.toml"))
        .map_err(|error| format!("toolchain.manifest.read_failed: {error}"))?;
    let manifest = parse_manifest(&text)?;
    if manifest.profile_id != profile_id {
        return Err("toolchain.profile.id_mismatch".into());
    }
    verify_manifest(&manifest, public_key_hex, allowed_capabilities)?;
    for artifact in &manifest.artifacts {
        validate_relative_path(&artifact.path)?;
        let bytes = fs::read(root.join(&artifact.path))
            .map_err(|error| format!("toolchain.artifact.read_failed: {error}"))?;
        if hex_sha256(&bytes) != artifact.sha256.to_ascii_lowercase() {
            return Err(format!(
                "toolchain.artifact.hash_mismatch: {}",
                artifact.path
            ));
        }
    }
    Ok(manifest)
}

pub fn list_installed_toolchains(home: &Path) -> Result<Vec<String>, String> {
    let root = home.join("toolchains");
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut ids = fs::read_dir(root)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect::<Vec<_>>();
    ids.sort();
    Ok(ids)
}

pub fn prune_toolchain_cache(
    cache_root: &Path,
    keep_latest: usize,
) -> Result<Vec<PathBuf>, String> {
    let canonical = cache_root
        .canonicalize()
        .map_err(|error| format!("toolchain.cache.invalid: {error}"))?;
    if !canonical.is_dir() {
        return Err("toolchain.cache.invalid".into());
    }
    let mut entries = fs::read_dir(&canonical)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .collect::<Vec<_>>();
    entries.sort_by_key(|entry| {
        std::cmp::Reverse(
            entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok(),
        )
    });
    let mut removed = Vec::new();
    for entry in entries.into_iter().skip(keep_latest) {
        let path = entry.path();
        if !path.starts_with(&canonical) {
            return Err("toolchain.cache.path_escape".into());
        }
        fs::remove_file(&path).map_err(|error| error.to_string())?;
        removed.push(path);
    }
    Ok(removed)
}

fn parse_manifest(text: &str) -> Result<ToolchainManifest, String> {
    let document = DocumentMut::from_str(text)
        .map_err(|error| format!("toolchain.manifest.invalid: {error}"))?;
    let string = |key: &str| {
        document
            .get(key)
            .and_then(Item::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("toolchain.manifest.field_missing: {key}"))
    };
    let mut capabilities: Vec<String> = document
        .get("capabilities")
        .and_then(Item::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    capabilities.sort();
    capabilities.dedup();
    let mut artifacts = document
        .get("artifacts")
        .and_then(Item::as_array_of_tables)
        .ok_or_else(|| "toolchain.manifest.field_missing: artifacts".to_string())?
        .iter()
        .map(|table| {
            Ok(ToolchainArtifact {
                path: table
                    .get("path")
                    .and_then(Item::as_str)
                    .ok_or("path")?
                    .into(),
                url: table.get("url").and_then(Item::as_str).ok_or("url")?.into(),
                sha256: table
                    .get("sha256")
                    .and_then(Item::as_str)
                    .ok_or("sha256")?
                    .into(),
            })
        })
        .collect::<Result<Vec<_>, &str>>()
        .map_err(|field| format!("toolchain.manifest.artifact_field_missing: {field}"))?;
    artifacts.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(ToolchainManifest {
        profile_id: string("profile_id")?,
        canonical_target: CanonicalTarget::parse(&string("canonical_target")?)
            .map_err(str::to_string)?,
        runtime_revision: string("runtime_revision")?,
        stdlib_version: string("stdlib_version")?,
        capabilities,
        artifacts,
        signature: string("signature")?,
    })
}

fn verify_manifest(
    manifest: &ToolchainManifest,
    public_key_hex: &str,
    allowed_capabilities: &[String],
) -> Result<(), String> {
    for capability in &manifest.capabilities {
        if !allowed_capabilities.contains(capability) {
            return Err(format!("target.capability.unknown: {capability}"));
        }
    }
    for artifact in &manifest.artifacts {
        validate_digest(&artifact.sha256)?;
    }
    let key_bytes = decode_hex::<32>(public_key_hex)
        .map_err(|_| "toolchain.signature.public_key_invalid".to_string())?;
    let signature_bytes = decode_hex::<64>(&manifest.signature)
        .map_err(|_| "toolchain.signature.invalid".to_string())?;
    let key = VerifyingKey::from_bytes(&key_bytes)
        .map_err(|_| "toolchain.signature.public_key_invalid".to_string())?;
    key.verify(
        signature_payload(manifest).as_bytes(),
        &Signature::from_bytes(&signature_bytes),
    )
    .map_err(|_| "toolchain.signature.mismatch".to_string())
}

pub fn signature_payload(manifest: &ToolchainManifest) -> String {
    let mut payload = format!(
        "{}\n{}\n{}\n{}\n{}\n",
        manifest.profile_id,
        manifest.canonical_target.as_str(),
        manifest.runtime_revision,
        manifest.stdlib_version,
        manifest.capabilities.join(",")
    );
    for artifact in &manifest.artifacts {
        payload.push_str(&format!(
            "{}\n{}\n{}\n",
            artifact.path, artifact.sha256, artifact.url
        ));
    }
    payload
}

fn fetch(source: &str) -> Result<Vec<u8>, String> {
    if !source.starts_with("http://") {
        return fs::read(source).map_err(|error| format!("toolchain.download.failed: {error}"));
    }
    let rest = &source["http://".len()..];
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    if !(authority.starts_with("127.0.0.1:") || authority.starts_with("localhost:")) {
        return Err("toolchain.download.insecure_remote_denied".into());
    }
    let mut stream = TcpStream::connect(authority)
        .map_err(|error| format!("toolchain.download.failed: {error}"))?;
    write!(
        stream,
        "GET /{path} HTTP/1.0\r\nHost: {authority}\r\nConnection: close\r\n\r\n"
    )
    .map_err(|error| format!("toolchain.download.failed: {error}"))?;
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .map_err(|error| format!("toolchain.download.failed: {error}"))?;
    let boundary = response
        .windows(4)
        .position(|value| value == b"\r\n\r\n")
        .ok_or_else(|| "toolchain.download.protocol_invalid".to_string())?;
    let headers = std::str::from_utf8(&response[..boundary]).unwrap_or_default();
    if !headers
        .lines()
        .next()
        .is_some_and(|line| line.contains(" 200 "))
    {
        return Err("toolchain.download.http_status".into());
    }
    Ok(response[boundary + 4..].to_vec())
}

fn validate_relative_path(value: &str) -> Result<(), String> {
    let path = Path::new(value);
    if value.is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("toolchain.artifact.path_invalid".into());
    }
    Ok(())
}

fn validate_digest(value: &str) -> Result<(), String> {
    if value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err("toolchain.artifact.digest_invalid".into())
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn decode_hex<const N: usize>(value: &str) -> Result<[u8; N], ()> {
    if value.len() != N * 2 {
        return Err(());
    }
    let mut bytes = [0_u8; N];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).map_err(|_| ())?;
    }
    Ok(bytes)
}

fn commit_pair(
    staging: &Path,
    destination: &Path,
    backup: &Path,
    profile_next: &Path,
    profile: &Path,
    profile_backup: &Path,
) -> Result<(), String> {
    let destination_existed = destination.exists();
    let profile_existed = profile.exists();
    if destination_existed {
        fs::rename(destination, backup).map_err(|error| error.to_string())?;
    }
    if profile_existed {
        if let Err(error) = fs::rename(profile, profile_backup) {
            if destination_existed {
                let _ = fs::rename(backup, destination);
            }
            return Err(format!("toolchain.install.commit_failed: {error}"));
        }
    }
    let commit = fs::rename(staging, destination).and_then(|_| fs::rename(profile_next, profile));
    if let Err(error) = commit {
        let _ = fs::remove_dir_all(destination);
        let _ = fs::remove_file(profile);
        if destination_existed {
            let _ = fs::rename(backup, destination);
        }
        if profile_existed {
            let _ = fs::rename(profile_backup, profile);
        }
        return Err(format!("toolchain.install.commit_failed: {error}"));
    }
    if destination_existed {
        let _ = fs::remove_dir_all(backup);
    }
    if profile_existed {
        let _ = fs::remove_file(profile_backup);
    }
    Ok(())
}
