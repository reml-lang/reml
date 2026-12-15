//! キャッシュした成果物の署名と来歴を、利用時の信頼設定で検証する。

use std::collections::BTreeSet;

use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;

use super::{decode_hex, ArtifactIdentity};

pub(super) const MAX_EVIDENCE_BYTES: usize = 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Evidence {
    schema: String,
    subject_sha256: String,
    subject_size: usize,
    signature: Option<Proof>,
    provenance: Option<ProvenanceProof>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    root: String,
    signature: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProvenanceProof {
    root: String,
    signature: String,
    statement: String,
}

#[derive(Default)]
pub(super) struct Policy {
    pub(super) require_signature: bool,
    pub(super) require_provenance: bool,
    pub(super) require_fresh_revocation: bool,
    pub(super) trusted_roots: BTreeSet<[u8; 32]>,
    pub(super) revoked_roots: BTreeSet<[u8; 32]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum Status {
    Missing = 0,
    Unchecked = 1,
    Verified = 2,
    Rejected = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    InvalidDocument,
    WrongArtifact,
    MissingSignature,
    MissingProvenance,
    InvalidSignature,
    InvalidProvenance,
    FreshRevocationUnavailable,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Check {
    pub(super) signature: Status,
    pub(super) provenance: Status,
}

impl Evidence {
    pub(super) fn read(bytes: &[u8], identity: &ArtifactIdentity) -> Result<Self, Failure> {
        if bytes.len() > MAX_EVIDENCE_BYTES {
            return Err(Failure::InvalidDocument);
        }
        let evidence: Self = serde_json::from_slice(bytes).map_err(|_| Failure::InvalidDocument)?;
        if evidence.schema != "reml.package-cache-evidence/1" {
            return Err(Failure::InvalidDocument);
        }
        if evidence.subject_sha256 != identity.digest || evidence.subject_size != identity.size {
            return Err(Failure::WrongArtifact);
        }
        Ok(evidence)
    }
}

impl Policy {
    fn verify(&self, root: &str, signature: &str, payload: &[u8]) -> bool {
        let Some(key) = decode_hex::<32>(root) else {
            return false;
        };
        if !self.trusted_roots.contains(&key) || self.revoked_roots.contains(&key) {
            return false;
        }
        let (Ok(verifier), Some(signature)) =
            (VerifyingKey::from_bytes(&key), decode_hex::<64>(signature))
        else {
            return false;
        };
        verifier
            .verify_strict(payload, &Signature::from_bytes(&signature))
            .is_ok()
    }

    pub(super) fn check(
        &self,
        evidence: Result<Option<&Evidence>, Failure>,
        identity: &ArtifactIdentity,
    ) -> Result<Check, Failure> {
        if self.require_fresh_revocation {
            return Err(Failure::FreshRevocationUnavailable);
        }
        let evidence = match evidence {
            Ok(evidence) => evidence,
            Err(failure) if self.require_signature || self.require_provenance => {
                return Err(failure)
            }
            Err(_) => {
                return Ok(Check {
                    signature: Status::Rejected,
                    provenance: Status::Rejected,
                })
            }
        };
        let signature = evidence.and_then(|evidence| evidence.signature.as_ref());
        let signature = if self.require_signature {
            let proof = signature.ok_or(Failure::MissingSignature)?;
            let payload = proof_payload(identity, None);
            if !self.verify(&proof.root, &proof.signature, &payload) {
                return Err(Failure::InvalidSignature);
            }
            Status::Verified
        } else if signature.is_some() {
            Status::Unchecked
        } else {
            Status::Missing
        };

        let provenance = evidence.and_then(|evidence| evidence.provenance.as_ref());
        let provenance = if self.require_provenance {
            let proof = provenance.ok_or(Failure::MissingProvenance)?;
            let payload = proof_payload(identity, Some(&proof.statement));
            if proof.statement.trim().is_empty()
                || !self.verify(&proof.root, &proof.signature, &payload)
            {
                return Err(Failure::InvalidProvenance);
            }
            Status::Verified
        } else if provenance.is_some() {
            Status::Unchecked
        } else {
            Status::Missing
        };
        Ok(Check {
            signature,
            provenance,
        })
    }
}

pub(super) fn proof_payload(identity: &ArtifactIdentity, statement: Option<&str>) -> Vec<u8> {
    let mut payload = if statement.is_some() {
        b"reml.package-cache.provenance/1\0".to_vec()
    } else {
        b"reml.package-cache.signature/1\0".to_vec()
    };
    payload.extend_from_slice(identity.digest.as_bytes());
    payload.extend_from_slice(&(identity.size as u64).to_be_bytes());
    if let Some(statement) = statement {
        payload.extend_from_slice(&(statement.len() as u64).to_be_bytes());
        payload.extend_from_slice(statement.as_bytes());
    }
    payload
}
