//! Staleness checks for semantic edits based on name resolution and type checking.

use reml_contracts::trait_environment::PackageResolutionLock;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::canonical_profile::{CanonicalProfileAdapter, CanonicalProfileConsumer};

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct SemanticEditPrecondition {
    pub source_sha256: String,
    pub document_version: u64,
    pub package_lock_sha256: String,
    pub profile_id: String,
    pub profile_version: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SemanticEditStaleReason {
    Source,
    DocumentVersion,
    PackageLock,
    CanonicalProfile,
}

impl SemanticEditStaleReason {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Source => "language.semantic_edit.stale_source",
            Self::DocumentVersion => "language.semantic_edit.stale_document_version",
            Self::PackageLock => "language.semantic_edit.stale_package_lock",
            Self::CanonicalProfile => "language.semantic_edit.stale_profile",
        }
    }
}

impl SemanticEditPrecondition {
    pub fn capture(
        source: &str,
        document_version: u64,
        lock: &PackageResolutionLock,
    ) -> Result<Self, serde_json::Error> {
        let profile =
            CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Typeck).profile();
        Ok(Self {
            source_sha256: stable_sha256(source.as_bytes()),
            document_version,
            package_lock_sha256: stable_sha256(serde_json::to_vec(lock)?),
            profile_id: profile.profile_id.clone(),
            profile_version: profile.version,
        })
    }

    pub fn validate(
        &self,
        source: &str,
        document_version: u64,
        lock: &PackageResolutionLock,
    ) -> Result<(), SemanticEditStaleReason> {
        if self.source_sha256 != stable_sha256(source.as_bytes()) {
            return Err(SemanticEditStaleReason::Source);
        }
        if self.document_version != document_version {
            return Err(SemanticEditStaleReason::DocumentVersion);
        }
        let lock_bytes =
            serde_json::to_vec(lock).map_err(|_| SemanticEditStaleReason::PackageLock)?;
        if self.package_lock_sha256 != stable_sha256(lock_bytes) {
            return Err(SemanticEditStaleReason::PackageLock);
        }
        let profile =
            CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Typeck).profile();
        if self.profile_id != profile.profile_id || self.profile_version != profile.version {
            return Err(SemanticEditStaleReason::CanonicalProfile);
        }
        Ok(())
    }
}

fn stable_sha256(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
