//! 配布情報の署名を検証し、受理済みの版と取得経路を保持する。

use super::plugin_models::RemotePluginRegistryResponse;
use super::remote_cache::write_remote_cache_file;
use ed25519_dalek::{Signature, VerifyingKey};
use reml_frontend::{diagnostic::formatter::current_timestamp, pipeline::AuditEmitter};
use reml_runtime_core::{
    audit::{AuditEnvelope, AuditEvent},
    config::manifest::RegistrySection,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AcceptedSnapshot {
    pub(super) version: u64,
    pub(super) expires_at_unix: u64,
    pub(super) payload_sha256: String,
    pub(super) metadata_sha256: String,
    pub(super) directory: String,
    pub(super) source_url: String,
    pub(super) etag: Option<String>,
}

impl AcceptedSnapshot {
    pub(super) fn verify(
        document: &RemotePluginRegistryResponse,
        registry: &RegistrySection,
        upstream: &str,
        source_url: String,
        etag: Option<String>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let proof = document
            .metadata_proof
            .as_ref()
            .ok_or("registry.metadata.signature_missing")?;
        let identity = registry.metadata_identity.as_deref().unwrap_or(upstream);
        if proof.schema != "reml.plugin-registry-metadata/1"
            || proof.registry != identity
            || proof.version == 0
        {
            return Err("registry.metadata.scope_invalid".into());
        }
        let key = registry
            .metadata_keys
            .get(&proof.key_id)
            .ok_or("registry.metadata.key_unknown")?;
        let key = VerifyingKey::from_bytes(&decode(key).ok_or("registry.metadata.key_invalid")?)
            .map_err(|_| "registry.metadata.key_invalid")?;
        let payload = document.signature_payload(proof)?;
        let signature = Signature::from_bytes(
            &decode(&proof.signature).ok_or("registry.metadata.signature_invalid")?,
        );
        key.verify_strict(&payload, &signature)
            .map_err(|_| "registry.metadata.signature_invalid")?;
        Ok(Self {
            version: proof.version,
            expires_at_unix: proof.expires_at_unix,
            payload_sha256: format!("{:x}", Sha256::digest(payload)),
            metadata_sha256: format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&(
                    &proof.registry,
                    &document.plugin_ref,
                    &document.bundle_url,
                    &document.metadata,
                ))?)
            ),
            directory: uuid::Uuid::new_v4().simple().to_string(),
            source_url,
            etag,
        })
    }

    pub(super) fn current(&self) -> Result<bool, Box<dyn std::error::Error>> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        Ok(now < self.expires_at_unix)
    }

    pub(super) fn check_version(&self, previous: Option<&Self>) -> Result<(), String> {
        if let Some(previous) = previous {
            if self.version < previous.version {
                return Err(format!(
                    "registry.metadata.rollback: 受理済みの版 {} より取得した版 {} が古いです",
                    previous.version, self.version
                ));
            }
            if self.version == previous.version && self.metadata_sha256 != previous.metadata_sha256
            {
                return Err(format!(
                    "registry.metadata.version_conflict: 版 {} の配布情報が変わりました",
                    self.version
                ));
            }
        }
        Ok(())
    }

    pub(super) fn read(cache: &Path) -> Result<Option<Self>, Box<dyn std::error::Error>> {
        let (directory, name) = record_path(cache)?;
        let bytes = match fs::read(directory.join(name)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let record: Self = serde_json::from_slice(&bytes)?;
        if decode::<32>(&record.payload_sha256).is_none()
            || decode::<32>(&record.metadata_sha256).is_none()
            || decode::<16>(&record.directory).is_none()
        {
            return Err("registry.metadata.cache_invalid".into());
        }
        Ok(Some(record))
    }

    pub(super) fn path(&self, cache: &Path) -> PathBuf {
        cache.join("snapshots").join(&self.directory)
    }

    pub(super) fn publish(&self, cache: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let (directory, name) = record_path(cache)?;
        write_remote_cache_file(
            &directory,
            Path::new(&name),
            &serde_json::to_vec_pretty(self)?,
        )?;
        Ok(())
    }

    pub(super) fn evidence(&self, cached: bool, latest_checked: bool, switches: &[Value]) -> Value {
        json!({
            "source_url": self.source_url,
            "version": self.version,
            "expires_at_unix": self.expires_at_unix,
            "signature_verified": true,
            "artifact_hash_verified": true,
            "cached": cached,
            "latest_checked": latest_checked,
            "switches": switches,
        })
    }
}

fn record_path(cache: &Path) -> Result<(PathBuf, String), Box<dyn std::error::Error>> {
    let directory = cache
        .parent()
        .and_then(Path::parent)
        .ok_or("registry.metadata.cache_invalid")?;
    let name = cache
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("registry.metadata.cache_invalid")?;
    Ok((
        directory.join("registry-watermarks"),
        format!("{name}.json"),
    ))
}

pub(super) fn audit_fetch(reference: &str, result: &str, evidence: &Value) {
    let mut envelope = AuditEnvelope::default();
    envelope.insert_metadata("event.kind", json!("plugin.registry.fetch"));
    envelope.insert_metadata("registry.ref", json!(reference));
    envelope.insert_metadata("registry.result", json!(result));
    envelope.insert_metadata("registry.fetch", evidence.clone());
    let event = AuditEvent::new(current_timestamp(), envelope);
    if let Err(error) = AuditEmitter::stderr(true).emit_external_event(&event) {
        eprintln!("レジストリの監査イベントを書き出せませんでした {error}");
    }
}

pub(super) fn decode<const N: usize>(value: &str) -> Option<[u8; N]> {
    if value.len() != N * 2 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; N];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}
