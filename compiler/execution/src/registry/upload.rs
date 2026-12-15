//! 公開先に結び付いた成果物と、途中から再開する転送の契約。

use super::{
    decode_hex, encode_hex, unsigned_publication, PreparedPublication, PublishPlan, PublishReceipt,
};
use crate::cache::{sha256_bytes, sha256_file};
use crate::project::LanguageProfileSelection;
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const UPLOAD_SCHEMA: &str = "reml.publish-upload/1";
pub(crate) const CHUNK_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PublicationArtifact {
    pub registry: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
    pub language: LanguageProfileSelection,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UploadProgress {
    pub schema: String,
    pub idempotency_key: String,
    pub artifact_sha256: String,
    pub received: u64,
    pub reused: bool,
}

impl UploadProgress {
    pub(crate) fn new(
        plan: &PublishPlan,
        artifact: &PublicationArtifact,
        received: u64,
        reused: bool,
    ) -> Self {
        Self {
            schema: UPLOAD_SCHEMA.into(),
            idempotency_key: plan.idempotency_key.clone(),
            artifact_sha256: artifact.sha256.clone(),
            received,
            reused,
        }
    }

    pub(crate) fn validate(
        &self,
        plan: &PublishPlan,
        artifact: &PublicationArtifact,
    ) -> Result<(), String> {
        if self.schema != UPLOAD_SCHEMA
            || self.idempotency_key != plan.idempotency_key
            || self.artifact_sha256 != artifact.sha256
            || self.received > artifact.size
            || (self.reused && self.received != artifact.size)
        {
            return Err("registry.upload.response_mismatch".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum PublicationStart {
    Complete(PublishReceipt),
    Upload(UploadProgress),
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UploadChunk {
    pub offset: u64,
    pub data: String,
}

impl UploadChunk {
    pub(crate) fn decode(&self) -> Result<Vec<u8>, String> {
        if self.data.len() > CHUNK_BYTES.div_ceil(3) * 4 {
            return Err("registry.upload.chunk_invalid".into());
        }
        let bytes = STANDARD
            .decode(&self.data)
            .map_err(|_| "registry.upload.chunk_invalid")?;
        if bytes.is_empty() || bytes.len() > CHUNK_BYTES {
            return Err("registry.upload.chunk_invalid".into());
        }
        Ok(bytes)
    }
}

pub(super) fn send(
    registry: &str,
    token: &str,
    plan: &PublishPlan,
    response: &[u8],
) -> Result<PublishReceipt, String> {
    let response: PublicationStart = serde_json::from_slice(response)
        .map_err(|error| format!("registry.receipt.invalid: {error}"))?;
    let mut progress = match response {
        PublicationStart::Complete(receipt) => {
            return super::validate_publish_receipt(plan, receipt)
        }
        PublicationStart::Upload(progress) => progress,
    };
    let artifact = plan
        .publication_artifact
        .as_ref()
        .ok_or("registry.upload.offer_missing")?;
    progress.validate(plan, artifact)?;
    let upload_url = format!(
        "{}/uploads/{}",
        registry.trim_end_matches('/'),
        plan.idempotency_key
    );
    if progress.received < artifact.size {
        let path = super::ownership::artifact_path(&plan.metadata)?;
        artifact.verify_path(&path)?;
        let mut file = fs::File::open(path)
            .map_err(|error| format!("publish.artifact.read_failed: {error}"))?;
        let mut buffer = vec![0; CHUNK_BYTES];
        while progress.received < artifact.size {
            let offset = progress.received;
            let length = (artifact.size - offset).min(CHUNK_BYTES as u64) as usize;
            file.seek(SeekFrom::Start(offset))
                .and_then(|_| file.read_exact(&mut buffer[..length]))
                .map_err(|error| format!("publish.artifact.read_failed: {error}"))?;
            let body = serde_json::to_vec(&UploadChunk {
                offset,
                data: STANDARD.encode(&buffer[..length]),
            })
            .map_err(|error| error.to_string())?;
            let accepted = super::http_request(&upload_url, "POST", Some(token), &body)?;
            progress = serde_json::from_slice(&accepted)
                .map_err(|error| format!("registry.upload.response_invalid: {error}"))?;
            progress.validate(plan, artifact)?;
            if progress.received < offset + length as u64 {
                return Err("registry.upload.offset_mismatch".into());
            }
        }
    }
    let response = super::http_request(
        &format!("{upload_url}/complete"),
        "POST",
        Some(token),
        b"{}",
    )?;
    let receipt = serde_json::from_slice(&response)
        .map_err(|error| format!("registry.receipt.invalid: {error}"))?;
    super::validate_publish_receipt(plan, receipt)
}

impl PreparedPublication {
    pub fn bind_destination(&mut self, registry: &str, signing_key: &str) -> Result<(), String> {
        let path = super::ownership::artifact_path(&self.plan.metadata)?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("publish.artifact.name_invalid")?;
        let size = fs::metadata(&path)
            .map_err(|error| format!("publish.artifact.read_failed: {error}"))?
            .len();
        let mut artifact = PublicationArtifact {
            registry: registry.into(),
            name: name.into(),
            size,
            sha256: self.artifact_sha256.clone(),
            language: self.language.clone(),
            signature: String::new(),
        };
        self.plan.idempotency_key = artifact.key(&self.plan)?;
        let key = decode_hex(signing_key).map_err(|_| "publish.signing_key.invalid")?;
        let signing = SigningKey::from_bytes(&key);
        artifact.signature = encode_hex(&signing.sign(&artifact.payload(&self.plan)?).to_bytes());
        self.plan.publication_artifact = Some(artifact);
        Ok(())
    }
}

impl PublicationArtifact {
    fn key(&self, plan: &PublishPlan) -> Result<String, String> {
        let bytes = serde_json::to_vec(&(
            "reml.publication-idempotency/1",
            &self.registry,
            self.release_identity(plan)?,
        ))
        .map_err(|error| error.to_string())?;
        Ok(sha256_bytes(&bytes))
    }

    pub(crate) fn release_identity(&self, plan: &PublishPlan) -> Result<String, String> {
        let bytes = serde_json::to_vec(&(
            "reml.publication-release/1",
            &plan.package,
            &plan.distribution,
            &self.name,
            &self.sha256,
            self.size,
            &self.language,
            plan.metadata.target,
            plan.metadata.artifact_kind,
            &plan.metadata.runtime_profiles,
        ))
        .map_err(|error| error.to_string())?;
        Ok(sha256_bytes(&bytes))
    }

    fn payload(&self, plan: &PublishPlan) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&(
            "reml.publication-artifact/1",
            &plan.idempotency_key,
            &plan.signature,
            &self.registry,
            &self.name,
            self.size,
            &self.sha256,
            &self.language,
        ))
        .map_err(|error| error.to_string())
    }

    pub(crate) fn validate(&self, plan: &PublishPlan, registry: &str) -> Result<(), String> {
        if self.registry != registry {
            return Err("registry.publish.replay_conflict: 公開先が一致しません".into());
        }
        if plan.schema != super::PUBLISH_REQUEST_SCHEMA
            || !valid_digest(&self.sha256)
            || self.size == 0
            || self.name.is_empty()
            || matches!(self.name.as_str(), "." | "..")
            || self.name.contains(['/', '\\'])
            || !plan
                .metadata
                .digests
                .get(&self.name)
                .is_some_and(|digest| digest.eq_ignore_ascii_case(&self.sha256))
        {
            return Err("registry.upload.offer_invalid".into());
        }
        super::names::publication_namespace(&plan.package)?;
        semver::Version::parse(&plan.distribution.version)
            .map_err(|_| "publish.package.version_invalid")?;
        plan.metadata.validate().map_err(str::to_owned)?;
        self.language.validate_current().map_err(str::to_owned)?;
        if self.key(plan)? != plan.idempotency_key {
            return Err("registry.publish.replay_conflict".into());
        }
        let verifier = VerifyingKey::from_bytes(
            &decode_hex(&plan.public_key).map_err(|_| "registry.publish.signature_invalid")?,
        )
        .map_err(|_| "registry.publish.signature_invalid")?;
        let verify = |payload: &[u8], signature: &str| {
            let signature = Signature::from_bytes(
                &decode_hex(signature).map_err(|_| "registry.publish.signature_invalid")?,
            );
            verifier
                .verify_strict(payload, &signature)
                .map_err(|_| "registry.publish.signature_invalid")
        };
        verify(
            &unsigned_publication(&plan.package, &plan.metadata, &plan.distribution)?,
            &plan.signature,
        )?;
        verify(&self.payload(plan)?, &self.signature)?;
        if plan
            .distribution
            .files
            .values()
            .any(|file| sha256_bytes(file.contents.as_bytes()) != file.sha256)
        {
            return Err("registry.publish.distribution_checksum_mismatch".into());
        }
        Ok(())
    }

    pub(crate) fn verify_path(&self, path: &Path) -> Result<(), String> {
        if !fs::symlink_metadata(path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == self.size)
            || sha256_file(path).as_deref().ok() != Some(self.sha256.as_str())
        {
            return Err("registry.artifact.checksum_mismatch".into());
        }
        Ok(())
    }
}

pub(crate) fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
