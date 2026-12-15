//! Plugin installation, verification, and auditing for the Reml runtime.
//!
//! This module implements the current plugin runtime flow. It loads manifests, verifies
//! bundle integrity, registers capabilities, and collects audit events. It accepts legacy
//! inputs and documents the request and response contracts and runtime artifact resolution.
//! Cryptographic signature verification is tracked separately from canonical digest matching.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
    sync::Mutex,
};

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{Map as JsonMap, Value};
use sha2::{Digest, Sha256};
use thiserror::Error;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::{
    audit::{AuditEnvelope, AuditEvent},
    capability::{
        CapabilityError, CapabilityHandle, CapabilityRegistry, PluginCapabilityClass,
        PluginCapabilityMetadata, PluginDefinition, PluginSandboxProfile,
    },
    config::manifest::{
        decode_manifest, load_manifest, Manifest, ManifestCapabilities, ManifestCapabilityError,
        PluginMetadataSection, PluginRuntimeArtifactEntry, ProjectKind,
    },
    prelude::ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic},
    runtime::bridge::attach_bridge_stage_metadata,
    runtime::plugin_bridge::{
        PluginSandboxConstraint, PluginSandboxFileAccess, PluginSandboxNetworkAccess,
    },
    stage::{StageId, StageRequirement},
};

pub use crate::runtime::plugin_contract::{
    PluginActionKind, PluginActionRequest, PluginDryRunCheck, PluginDryRunResponse,
    PluginInstallResponse, PluginInstalledEntry, PluginStage, PluginVerificationPolicyContract,
    PluginVerifyResponse,
};

static PLUGIN_AUDIT_EVENTS: Lazy<Mutex<Vec<AuditEvent>>> = Lazy::new(|| Mutex::new(Vec::new()));
const PLUGIN_DOMAIN: &str = "plugin";
/// Plugin installation resolution event.
pub const PLUGIN_AUDIT_EVENT_RESOLVE: &str = "plugin.resolve";
/// Plugin bundle integrity verification event.
pub const PLUGIN_AUDIT_EVENT_VERIFY_INTEGRITY: &str = "plugin.verify_integrity";
/// Plugin publisher signature verification event.
pub const PLUGIN_AUDIT_EVENT_VERIFY_SIGNATURE: &str = "plugin.verify_signature";
/// Plugin capability evaluation event.
pub const PLUGIN_AUDIT_EVENT_EVALUATE_CAPABILITY: &str = "plugin.evaluate_capability";
/// Plugin sandbox evaluation event.
pub const PLUGIN_AUDIT_EVENT_EVALUATE_SANDBOX: &str = "plugin.evaluate_sandbox";
/// Plugin API registration event.
pub const PLUGIN_AUDIT_EVENT_REGISTER_API: &str = "plugin.register_api";
/// Plugin activation event.
pub const PLUGIN_AUDIT_EVENT_ACTIVATE: &str = "plugin.activate";
/// Fail-closed rejection event for `prod + permissive`.
pub const PLUGIN_AUDIT_EVENT_SIGNATURE_POLICY_VIOLATION: &str = "plugin.signature.policy_violation";
/// Rejection event for direct bundle installation.
pub const PLUGIN_AUDIT_EVENT_BUNDLE_REJECTED: &str = "plugin.install.bundle_rejected";

/// The six audit phases used for installation and verification.
pub const PLUGIN_AUDIT_EVENT_PHASES: [&str; 6] = [
    PLUGIN_AUDIT_EVENT_RESOLVE,
    PLUGIN_AUDIT_EVENT_VERIFY_INTEGRITY,
    PLUGIN_AUDIT_EVENT_EVALUATE_CAPABILITY,
    PLUGIN_AUDIT_EVENT_EVALUATE_SANDBOX,
    PLUGIN_AUDIT_EVENT_REGISTER_API,
    PLUGIN_AUDIT_EVENT_ACTIVATE,
];

const PLUGIN_EVENT_INSTALL: &str = "plugin.install";
const PLUGIN_EVENT_REGISTER_CAPABILITY: &str = "plugin.register_capability";
const PLUGIN_EVENT_REVOKE: &str = "plugin.revoke";
const PLUGIN_EVENT_INTEGRITY_FAILURE: &str = "plugin.integrity.failure";
const PLUGIN_EVENT_SIGNATURE_FAILURE: &str = "plugin.signature.failure";

/// Required metadata keys for `plugin.register_capability` audit events.
pub const PLUGIN_REGISTER_CAPABILITY_REQUIRED_METADATA_KEYS: [&str; 6] = [
    "event.kind",
    "event.domain",
    "plugin.id",
    "capability.id",
    "effect.stage.required",
    "effect.required_effects",
];

/// Returns missing metadata keys for a `plugin.register_capability` audit event.
pub fn missing_plugin_register_capability_metadata(
    metadata: &JsonMap<String, Value>,
) -> Vec<String> {
    PLUGIN_REGISTER_CAPABILITY_REQUIRED_METADATA_KEYS
        .iter()
        .filter(|key| !metadata.contains_key(**key))
        .map(|key| (*key).to_string())
        .collect()
}

/// Policy for bundle integrity and signature verification.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::VerificationPolicy;
///
/// let policy = VerificationPolicy::Strict;
/// let _ = policy;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationPolicy {
    /// Reject invalid or missing verification inputs.
    Strict,
    /// Allow missing verification inputs and skip verification. Production rejects this policy separately.
    Permissive,
}

impl VerificationPolicy {
    /// Returns the sandbox profile for this verification policy.
    pub fn sandbox_profile(self) -> PluginSandboxProfile {
        match self {
            VerificationPolicy::Strict => PluginSandboxProfile::Strict,
            VerificationPolicy::Permissive => PluginSandboxProfile::Permissive,
        }
    }

    /// Resolves the sandbox profile from the contract input.
    ///
    /// An absent profile (`None`) selects the runtime default, `Balanced`.
    pub fn resolve_sandbox_profile(
        policy: Option<PluginVerificationPolicyContract>,
    ) -> PluginSandboxProfile {
        match policy {
            Some(PluginVerificationPolicyContract::Strict) => PluginSandboxProfile::Strict,
            Some(PluginVerificationPolicyContract::Balanced) => PluginSandboxProfile::Balanced,
            Some(PluginVerificationPolicyContract::Permissive) => PluginSandboxProfile::Permissive,
            None => PluginSandboxProfile::Balanced,
        }
    }
}

/// Overrides for sandbox configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PluginSandboxOverrides {
    /// Optional network access setting.
    pub network_access: Option<PluginSandboxNetworkAccess>,
    /// Optional file access setting.
    pub file_access: Option<PluginSandboxFileAccess>,
    /// Optional memory limit in MB.
    pub memory_limit_mb: Option<u64>,
    /// Optional CPU time limit in milliseconds.
    pub cpu_limit_millis: Option<u64>,
    /// Whether an explicit approval token is present.
    pub approval_token_present: bool,
}

/// Sandbox evaluation rejection reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxRejectReason {
    SafeNetworkMustBeNone,
    SafeFileMustBeReadOnlyScoped,
    SafeMemoryLimitRequired,
    SafeCpuLimitRequired,
    PrivilegedNetworkMustBeRestricted,
    PrivilegedFileMustBeRestricted,
    PrivilegedAuditRequired,
    UnsafeAuditRequired,
    UnsafeApprovalTokenRequired,
}

impl SandboxRejectReason {
    /// Stable reason code for auditing and testing.
    pub fn code(self) -> &'static str {
        match self {
            SandboxRejectReason::SafeNetworkMustBeNone => "safe_network_must_be_none",
            SandboxRejectReason::SafeFileMustBeReadOnlyScoped => {
                "safe_file_must_be_read_only_scoped"
            }
            SandboxRejectReason::SafeMemoryLimitRequired => "safe_memory_limit_required",
            SandboxRejectReason::SafeCpuLimitRequired => "safe_cpu_limit_required",
            SandboxRejectReason::PrivilegedNetworkMustBeRestricted => {
                "privileged_network_must_be_restricted"
            }
            SandboxRejectReason::PrivilegedFileMustBeRestricted => {
                "privileged_file_must_be_restricted"
            }
            SandboxRejectReason::PrivilegedAuditRequired => "privileged_audit_required",
            SandboxRejectReason::UnsafeAuditRequired => "unsafe_audit_required",
            SandboxRejectReason::UnsafeApprovalTokenRequired => "unsafe_approval_token_required",
        }
    }
}

/// Normalizes sandbox settings from the profile and overrides.
pub fn normalize_sandbox_constraint(
    capability_class: PluginCapabilityClass,
    profile: PluginSandboxProfile,
    overrides: PluginSandboxOverrides,
    audit_required_satisfied: bool,
) -> PluginSandboxConstraint {
    let (default_network, default_file, default_memory, default_cpu) = match profile {
        PluginSandboxProfile::Strict => (
            PluginSandboxNetworkAccess::None,
            PluginSandboxFileAccess::ReadOnlyScoped,
            Some(128),
            Some(500),
        ),
        PluginSandboxProfile::Balanced => (
            PluginSandboxNetworkAccess::Restricted,
            PluginSandboxFileAccess::Restricted,
            Some(256),
            Some(1000),
        ),
        PluginSandboxProfile::Permissive => (
            PluginSandboxNetworkAccess::Full,
            PluginSandboxFileAccess::Full,
            None,
            None,
        ),
    };

    PluginSandboxConstraint {
        capability_class,
        network_access: overrides.network_access.unwrap_or(default_network),
        file_access: overrides.file_access.unwrap_or(default_file),
        memory_limit_mb: overrides.memory_limit_mb.or(default_memory),
        cpu_limit_millis: overrides.cpu_limit_millis.or(default_cpu),
        audit_required_satisfied,
        approval_token_present: overrides.approval_token_present,
    }
}

/// Checks normalized sandbox settings against minimum requirements for the class.
///
/// Returns `Ok(())` on success or
/// `PluginError::PolicyViolation` with a distinct reason code on failure.
pub fn evaluate_sandbox(
    plugin_id: &str,
    constraint: PluginSandboxConstraint,
) -> Result<(), PluginError> {
    let rejected = match constraint.capability_class {
        PluginCapabilityClass::Safe => {
            if constraint.network_access > PluginSandboxNetworkAccess::None {
                Some((
                    SandboxRejectReason::SafeNetworkMustBeNone,
                    "safe class では network_access=none が必要です",
                ))
            } else if constraint.file_access > PluginSandboxFileAccess::ReadOnlyScoped {
                Some((
                    SandboxRejectReason::SafeFileMustBeReadOnlyScoped,
                    "safe class では file_access=read_only_scoped 以下が必要です",
                ))
            } else if constraint.memory_limit_mb.is_none() {
                Some((
                    SandboxRejectReason::SafeMemoryLimitRequired,
                    "safe class では memory 上限が必須です",
                ))
            } else if constraint.cpu_limit_millis.is_none() {
                Some((
                    SandboxRejectReason::SafeCpuLimitRequired,
                    "safe class では cpu 上限が必須です",
                ))
            } else {
                None
            }
        }
        PluginCapabilityClass::Privileged => {
            if constraint.network_access > PluginSandboxNetworkAccess::Restricted {
                Some((
                    SandboxRejectReason::PrivilegedNetworkMustBeRestricted,
                    "privileged class では network_access=restricted 以下が必要です",
                ))
            } else if constraint.file_access > PluginSandboxFileAccess::Restricted {
                Some((
                    SandboxRejectReason::PrivilegedFileMustBeRestricted,
                    "privileged class では file_access=restricted 以下が必要です",
                ))
            } else if !constraint.audit_required_satisfied {
                Some((
                    SandboxRejectReason::PrivilegedAuditRequired,
                    "privileged class では監査情報が必須です",
                ))
            } else {
                None
            }
        }
        PluginCapabilityClass::Unsafe => {
            if !constraint.audit_required_satisfied {
                Some((
                    SandboxRejectReason::UnsafeAuditRequired,
                    "unsafe class では監査情報が必須です",
                ))
            } else if !constraint.approval_token_present {
                Some((
                    SandboxRejectReason::UnsafeApprovalTokenRequired,
                    "unsafe class では approval token が必須です",
                ))
            } else {
                None
            }
        }
    };

    if let Some((reason, detail)) = rejected {
        return Err(PluginError::PolicyViolation {
            message: format!(
                "plugin `{plugin_id}`: sandbox.reject.{} ({detail})",
                reason.code()
            ),
        });
    }
    Ok(())
}

/// Checks whether the permissive exception has reached its `expires_at` time.
pub fn is_permissive_exception_expired(
    expires_at: &str,
    now: OffsetDateTime,
) -> Result<bool, PluginError> {
    let parsed = OffsetDateTime::parse(expires_at.trim(), &Rfc3339).map_err(|_| {
        PluginError::PolicyViolation {
            message: format!(
                "permissive expires_at は RFC3339 形式が必要です: `{}`",
                expires_at
            ),
        }
    })?;
    Ok(now >= parsed)
}

impl From<PluginVerificationPolicyContract> for VerificationPolicy {
    fn from(value: PluginVerificationPolicyContract) -> Self {
        match value {
            PluginVerificationPolicyContract::Strict
            | PluginVerificationPolicyContract::Balanced => VerificationPolicy::Strict,
            PluginVerificationPolicyContract::Permissive => VerificationPolicy::Permissive,
        }
    }
}

/// Plugin signature algorithm.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::SignatureAlgorithm;
///
/// let algorithm = SignatureAlgorithm::Ed25519;
/// assert_eq!(algorithm.as_str(), "ed25519");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureAlgorithm {
    /// G2-compatible integrity envelope that contains a digest only and provides no cryptographic signature.
    DigestOnlyV1,
    /// Ed25519 signature.
    Ed25519,
    /// Unknown or unsupported signature.
    Unknown(String),
}

impl SignatureAlgorithm {
    /// Returns the string representation.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::plugin::SignatureAlgorithm;
    ///
    /// let algorithm = SignatureAlgorithm::Ed25519;
    /// assert_eq!(algorithm.as_str(), "ed25519");
    /// ```
    pub fn as_str(&self) -> &str {
        match self {
            SignatureAlgorithm::DigestOnlyV1 => "digest-only-v1",
            SignatureAlgorithm::Ed25519 => "ed25519",
            SignatureAlgorithm::Unknown(value) => value.as_str(),
        }
    }
}

/// Minimal plugin signature information.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::{PluginSignature, SignatureAlgorithm};
///
/// let signature = PluginSignature {
///     algorithm: SignatureAlgorithm::Ed25519,
///     envelope_version: Some("reml.plugin.signature/1".to_string()),
///     key_id: Some("publisher.example/2026".to_string()),
///     signature_bytes: Some("00".repeat(64)),
///     expires_at: None,
///     certificate: None,
///     issued_to: None,
///     valid_until: None,
///     bundle_hash: None,
/// };
/// let _ = signature;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginSignature {
    /// Signature algorithm.
    pub algorithm: SignatureAlgorithm,
    /// versioned envelope schema.
    pub envelope_version: Option<String>,
    /// Identifier of a key in the trusted key set.
    pub key_id: Option<String>,
    /// Ed25519 signature bytes in lowercase or uppercase hexadecimal.
    pub signature_bytes: Option<String>,
    /// Envelope expiration time.
    pub expires_at: Option<String>,
    /// Signing certificate.
    pub certificate: Option<String>,
    /// Signed subject.
    pub issued_to: Option<String>,
    /// Expiration details.
    pub valid_until: Option<String>,
    /// Bundle hash.
    pub bundle_hash: Option<String>,
}

/// Local trust record for an Ed25519 publisher key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginTrustedKey {
    /// Unique key ID referenced by the envelope.
    pub key_id: String,
    /// 32-byte Ed25519 public key in hexadecimal.
    pub public_key: String,
    /// この鍵で署名してよいプラグインのID。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugin_ids: Vec<String>,
    /// Key expiration time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// Key revocation time. A value at or before the verification time causes rejection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<String>,
}

/// versioned local trusted key set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginTrustStore {
    /// trust store schema version.
    pub schema_version: String,
    /// trusted publisher keys.
    pub keys: Vec<PluginTrustedKey>,
}

impl Default for PluginTrustStore {
    fn default() -> Self {
        Self {
            schema_version: "reml.plugin.trust-store/1".to_string(),
            keys: Vec::new(),
        }
    }
}

impl PluginTrustStore {
    /// Finds a trusted key by ID.
    pub fn key(&self, key_id: &str) -> Option<&PluginTrustedKey> {
        self.keys.iter().find(|key| key.key_id == key_id)
    }

    /// Reads a local trust store from JSON and validates the schema and key ID uniqueness.
    pub fn from_json_str(body: &str) -> Result<Self, PluginLoadError> {
        let store: Self =
            serde_json::from_str(body).map_err(|error| PluginLoadError::BundleLoad {
                message: format!("plugin.trust_store.invalid: {error}"),
            })?;
        store.validate()?;
        Ok(store)
    }

    /// Loads a trust store from a local JSON file.
    pub fn load_path(path: impl AsRef<Path>) -> Result<Self, PluginLoadError> {
        let body = fs::read_to_string(path).map_err(|error| PluginLoadError::BundleLoad {
            message: format!("plugin.trust_store.read_failed: {error}"),
        })?;
        Self::from_json_str(&body)
    }

    fn validate(&self) -> Result<(), PluginLoadError> {
        if self.schema_version != "reml.plugin.trust-store/1" {
            return Err(PluginLoadError::SignatureInvalid {
                reason: format!(
                    "plugin.signature.trust_store_version_unsupported: {}",
                    self.schema_version
                ),
            });
        }
        let mut ids = BTreeSet::new();
        for key in &self.keys {
            if key.key_id.trim().is_empty() || !ids.insert(key.key_id.as_str()) {
                return Err(PluginLoadError::SignatureInvalid {
                    reason: format!("plugin.signature.key_id_invalid: {}", key.key_id),
                });
            }
            let mut plugin_ids = BTreeSet::new();
            if key
                .plugin_ids
                .iter()
                .any(|id| id.trim().is_empty() || !plugin_ids.insert(id))
            {
                return Err(PluginLoadError::SignatureInvalid {
                    reason: format!("plugin.signature.publisher_scope_invalid: {}", key.key_id),
                });
            }
            let public_key = decode_hex_array::<32>(&key.public_key).map_err(|_| {
                PluginLoadError::SignatureInvalid {
                    reason: format!("plugin.signature.public_key_invalid: {}", key.key_id),
                }
            })?;
            VerifyingKey::from_bytes(&public_key).map_err(|_| {
                PluginLoadError::SignatureInvalid {
                    reason: format!("plugin.signature.public_key_invalid: {}", key.key_id),
                }
            })?;
            if let Some(expires_at) = key.expires_at.as_deref() {
                parse_plugin_timestamp(expires_at, "plugin.signature.key_expiry_invalid")?;
            }
            if let Some(revoked_at) = key.revoked_at.as_deref() {
                parse_plugin_timestamp(revoked_at, "plugin.signature.revoked_at_invalid")?;
            }
        }
        Ok(())
    }
}

/// Bundle integrity verification result.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::IntegrityStatus;
///
/// let status = IntegrityStatus::Checked;
/// let _ = status;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrityStatus {
    /// The canonical digest matched.
    Checked,
    /// Verification was skipped.
    Skipped,
}

/// Cryptographic signature verification result.
///
/// `Verified` applies only when a trusted key was used to verify the signature bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureStatus {
    /// Cryptographic signature verification succeeded.
    Verified,
    /// The signature was not verified.
    Skipped,
    /// 発行元署名のないローカル開発用バンドル。
    UnsignedDevelopment,
}

#[derive(Clone, Copy)]
pub(crate) enum SignatureRequirement {
    Unspecified,
    Development,
    Publisher,
}

/// Plugin installation source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginInstallRoute {
    /// Installation through the registry.
    Registry,
    /// Installation from a bundle.
    Bundle,
}

/// Context for a plugin's installation source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInstallRouteContext {
    /// Installation source.
    pub route: PluginInstallRoute,
    /// Source-specific reference, such as a registry package or bundle path.
    #[serde(default)]
    pub locator: Option<String>,
}

impl PluginInstallRouteContext {
    /// Creates a context for installation from a bundle.
    pub fn bundle(locator: Option<String>) -> Self {
        Self {
            route: PluginInstallRoute::Bundle,
            locator,
        }
    }

    /// Creates a context for installation through the registry.
    pub fn registry(locator: Option<String>) -> Self {
        Self {
            route: PluginInstallRoute::Registry,
            locator,
        }
    }

    /// Returns a label for the installation source for audit records.
    pub fn route_label(&self) -> &'static str {
        match self.route {
            PluginInstallRoute::Registry => "registry",
            PluginInstallRoute::Bundle => "bundle",
        }
    }
}

/// Artifact definition accepted in `runtime_artifacts[]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginRuntimeArtifact {
    /// Artifact kind.
    pub kind: String,
    /// The target.
    pub target: String,
    /// Artifact path or URI.
    pub path_or_uri: String,
    /// 成果物が要求する実行ABIの版。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abi_version: Option<String>,
    /// Optional digest.
    pub digest: Option<String>,
    /// Optional signature.
    pub signature: Option<String>,
    /// Optional capability profile.
    pub capability_profile: Option<String>,
    /// Optional stage requirement.
    pub stage_requirement: Option<StageRequirement>,
}

/// Source of preferred metadata during runtime artifact resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PluginRuntimeArtifactSource {
    /// Uses registry metadata.
    Registry,
    /// Uses manifest metadata.
    Manifest,
    /// Uses bundle metadata.
    Bundle,
}

impl PluginRuntimeArtifactSource {
    /// Returns a label for audits and diagnostics.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            PluginRuntimeArtifactSource::Registry => "registry",
            PluginRuntimeArtifactSource::Manifest => "manifest",
            PluginRuntimeArtifactSource::Bundle => "bundle",
        }
    }
}

/// Result of resolving runtime artifacts by source priority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginRuntimeArtifactResolution {
    /// Selected metadata source.
    pub source: PluginRuntimeArtifactSource,
    /// Resolved runtime artifacts.
    pub artifacts: Vec<PluginRuntimeArtifact>,
    /// Whether the selected source came from legacy `module_path` input.
    pub legacy_format: bool,
}

/// Resolves runtime artifacts in order of precedence from registry to manifest to bundle.
pub(crate) fn resolve_runtime_artifact_precedence(
    bundle_artifacts: &[PluginRuntimeArtifact],
    bundle_legacy_format: bool,
    manifest_metadata: &PluginMetadataSection,
    registry_metadata: Option<&PluginMetadataSection>,
) -> PluginRuntimeArtifactResolution {
    let (registry_artifacts, registry_legacy) = match registry_metadata {
        Some(metadata) => (
            metadata
                .normalized_runtime_artifacts()
                .iter()
                .map(plugin_runtime_artifact_from_entry)
                .collect::<Vec<_>>(),
            metadata.uses_legacy_module_path(),
        ),
        None => (Vec::new(), false),
    };
    if !registry_artifacts.is_empty() {
        return PluginRuntimeArtifactResolution {
            source: PluginRuntimeArtifactSource::Registry,
            artifacts: registry_artifacts,
            legacy_format: registry_legacy,
        };
    }

    let manifest_artifacts = manifest_metadata
        .normalized_runtime_artifacts()
        .iter()
        .map(plugin_runtime_artifact_from_entry)
        .collect::<Vec<_>>();
    if !manifest_artifacts.is_empty() {
        return PluginRuntimeArtifactResolution {
            source: PluginRuntimeArtifactSource::Manifest,
            artifacts: manifest_artifacts,
            legacy_format: manifest_metadata.uses_legacy_module_path(),
        };
    }

    PluginRuntimeArtifactResolution {
        source: PluginRuntimeArtifactSource::Bundle,
        artifacts: bundle_artifacts.to_vec(),
        legacy_format: bundle_legacy_format,
    }
}

/// Compares runtime artifact lists using the bundle difference rules.
pub(crate) fn artifacts_match_for_bundle_diff(
    expected: &[PluginRuntimeArtifact],
    actual_bundle: &[PluginRuntimeArtifact],
) -> bool {
    expected.len() == actual_bundle.len()
        && expected
            .iter()
            .zip(actual_bundle.iter())
            .all(|(left, right)| {
                artifacts_match_for_bundle_diff_entry(left, right)
                    && (expected.len() == 1
                        || (left.capability_profile == right.capability_profile
                            && left.stage_requirement == right.stage_requirement))
            })
}

fn artifacts_match_for_bundle_diff_entry(
    left: &PluginRuntimeArtifact,
    right: &PluginRuntimeArtifact,
) -> bool {
    left.kind.eq_ignore_ascii_case(&right.kind)
        && left.target.eq_ignore_ascii_case(&right.target)
        && left.abi_version == right.abi_version
        && runtime_artifact_paths_match(&left.path_or_uri, &right.path_or_uri)
}

/// Converts a `PluginRuntimeArtifactEntry` into its internal comparison representation.
fn plugin_runtime_artifact_from_entry(entry: &PluginRuntimeArtifactEntry) -> PluginRuntimeArtifact {
    PluginRuntimeArtifact {
        kind: entry.kind.clone(),
        target: entry.target.clone(),
        path_or_uri: entry.path_or_uri.clone(),
        abi_version: entry.abi_version.clone(),
        digest: entry.digest.clone(),
        signature: entry.signature.clone(),
        capability_profile: entry.capability_profile.clone(),
        stage_requirement: entry.stage_requirement,
    }
}

fn runtime_artifact_paths_match(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    if left.contains("://") || right.contains("://") {
        return false;
    }
    let left_path = Path::new(left);
    let right_path = Path::new(right);
    left_path.ends_with(right_path) || right_path.ends_with(left_path)
}

/// Resolved plugin bundle metadata.
///
/// # Examples
///
/// ```
/// use std::path::PathBuf;
///
/// use reml_runtime::config::manifest::Manifest;
/// use reml_runtime::runtime::plugin::{PluginBundleManifest, PluginModuleInfo};
///
/// let bundle = PluginBundleManifest {
///     bundle_id: "example.bundle".to_string(),
///     bundle_version: "0.1.0".to_string(),
///     plugins: vec![Manifest::default()],
///     plugin_capability_classes: vec![reml_runtime::capability::PluginCapabilityClass::Safe],
///     signature: None,
///     bundle_hash: None,
///     modules: vec![PluginModuleInfo {
///         plugin_id: "example.plugin".to_string(),
///         module_path: PathBuf::from("plugin.wasm"),
///         module_hash: "sha256:deadbeef".to_string(),
///         expected_digest: Some("sha256:deadbeef".to_string()),
///         legacy_format: false,
///     }],
///     manifest_paths: vec![PathBuf::from("reml.toml")],
/// };
/// let _ = bundle;
/// ```
#[derive(Debug, Clone)]
pub struct PluginBundleManifest {
    /// Bundle ID.
    pub bundle_id: String,
    /// Bundle version.
    pub bundle_version: String,
    /// Plugins in the bundle.
    pub plugins: Vec<Manifest>,
    /// Capability class resolution results for the entries in `plugins`.
    pub plugin_capability_classes: Vec<PluginCapabilityClass>,
    /// Signature information.
    pub signature: Option<PluginSignature>,
    /// Bundle hash.
    pub bundle_hash: Option<String>,
    /// Module information.
    pub modules: Vec<PluginModuleInfo>,
    /// Manifest paths.
    pub manifest_paths: Vec<PathBuf>,
}

pub(super) type BundleRuntimeArtifacts = BTreeMap<String, Vec<PluginRuntimeArtifact>>;

/// Plugin registration result.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::PluginRegistration;
///
/// let registration = PluginRegistration {
///     plugin_id: "example.plugin".to_string(),
///     capabilities: vec!["example.capability".to_string()],
/// };
/// let _ = registration;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluginRegistration {
    /// Plugin ID.
    pub plugin_id: String,
    /// Registered capabilities.
    pub capabilities: Vec<String>,
}

pub(super) struct PendingPluginRegistration {
    pub(super) registration: PluginRegistration,
    capabilities: ManifestCapabilities,
    handles: Vec<CapabilityHandle>,
}

/// Bundle registration result.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::{
///     IntegrityStatus, PluginBundleRegistration, PluginRegistration,
/// };
///
/// let registration = PluginBundleRegistration {
///     bundle_id: "example.bundle".to_string(),
///     bundle_version: "0.1.0".to_string(),
///     plugins: vec![PluginRegistration {
///         plugin_id: "example.plugin".to_string(),
///         capabilities: vec!["example.capability".to_string()],
///     }],
///     integrity_status: IntegrityStatus::Checked,
///     signature_status: None,
/// };
/// let _ = registration;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluginBundleRegistration {
    /// Bundle ID.
    pub bundle_id: String,
    /// Bundle version.
    pub bundle_version: String,
    /// Registered plugins.
    pub plugins: Vec<PluginRegistration>,
    /// Bundle integrity verification result.
    pub integrity_status: IntegrityStatus,
    /// Cryptographic signature verification result, set only when a G3 envelope is present.
    pub signature_status: Option<SignatureStatus>,
}

/// Bundle verification result.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::{IntegrityStatus, PluginBundleVerification};
///
/// let verification = PluginBundleVerification {
///     bundle_id: "example.bundle".to_string(),
///     bundle_version: "0.1.0".to_string(),
///     integrity_status: IntegrityStatus::Checked,
///     signature_status: None,
///     bundle_hash: Some("sha256:deadbeef".to_string()),
///     manifest_paths: vec!["reml.toml".to_string()],
/// };
/// let _ = verification;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluginBundleVerification {
    /// Bundle ID.
    pub bundle_id: String,
    /// Bundle version.
    pub bundle_version: String,
    /// Bundle integrity verification result.
    pub integrity_status: IntegrityStatus,
    /// Cryptographic signature verification result, set only when a G3 envelope is present.
    pub signature_status: Option<SignatureStatus>,
    /// Bundle hash.
    pub bundle_hash: Option<String>,
    /// Manifest paths used during verification.
    pub manifest_paths: Vec<String>,
}

/// Resolved metadata for a module in a bundle.
///
/// # Examples
///
/// ```
/// use std::path::PathBuf;
///
/// use reml_runtime::runtime::plugin::PluginModuleInfo;
///
/// let module = PluginModuleInfo {
///     plugin_id: "example.plugin".to_string(),
///     module_path: PathBuf::from("plugin.wasm"),
///     module_hash: "sha256:deadbeef".to_string(),
///     expected_digest: Some("sha256:deadbeef".to_string()),
///     legacy_format: false,
/// };
/// let _ = module;
/// ```
#[derive(Debug, Clone)]
pub struct PluginModuleInfo {
    /// Plugin ID.
    pub plugin_id: String,
    /// Module path.
    pub module_path: PathBuf,
    /// Module hash.
    pub module_hash: String,
    /// Optional expected digest declared in the metadata.
    pub expected_digest: Option<String>,
    /// Whether this entry came from legacy `module_path` input.
    pub legacy_format: bool,
}

impl PluginModuleInfo {
    /// Builds a JSON value for the audit log.
    fn as_audit_value(&self) -> Value {
        let mut value = JsonMap::new();
        value.insert("plugin.id".into(), Value::String(self.plugin_id.clone()));
        value.insert(
            "plugin.module_path".into(),
            Value::String(self.module_path.to_string_lossy().to_string()),
        );
        value.insert(
            "plugin.module_hash".into(),
            Value::String(self.module_hash.clone()),
        );
        if let Some(expected_digest) = self.expected_digest.as_ref() {
            value.insert(
                "plugin.module_expected_digest".into(),
                Value::String(expected_digest.clone()),
            );
        }
        value.insert(
            "plugin.legacy_format".into(),
            Value::Bool(self.legacy_format),
        );
        Value::Object(value)
    }
}

impl PluginBundleManifest {
    /// Returns module information for a plugin ID.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    ///
    /// use reml_runtime::config::manifest::Manifest;
    /// use reml_runtime::runtime::plugin::{PluginBundleManifest, PluginModuleInfo};
    ///
    /// let manifest = Manifest::default();
    /// let module = PluginModuleInfo {
    ///     plugin_id: "example.plugin".to_string(),
    ///     module_path: PathBuf::from("plugin.wasm"),
    ///     module_hash: "sha256:deadbeef".to_string(),
    ///     expected_digest: Some("sha256:deadbeef".to_string()),
    ///     legacy_format: false,
    /// };
    /// let bundle = PluginBundleManifest {
    ///     bundle_id: "example.bundle".to_string(),
    ///     bundle_version: "0.1.0".to_string(),
    ///     plugins: vec![manifest],
    ///     plugin_capability_classes: vec![reml_runtime::capability::PluginCapabilityClass::Safe],
    ///     signature: None,
    ///     bundle_hash: None,
    ///     modules: vec![module.clone()],
    ///     manifest_paths: vec![PathBuf::from("reml.toml")],
    /// };
    ///
    /// assert!(bundle.module_info_for("example.plugin").is_some());
    /// assert!(bundle.module_info_for("missing").is_none());
    /// ```
    pub fn module_info_for(&self, plugin_id: &str) -> Option<&PluginModuleInfo> {
        self.modules
            .iter()
            .find(|module| module.plugin_id == plugin_id)
    }

    /// Checks whether the bundle uses legacy `module_path` input.
    pub fn uses_legacy_module_path(&self) -> bool {
        self.modules.iter().any(|module| module.legacy_format)
    }
}

/// Plugin loader error.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::PluginLoadError;
///
/// let error = PluginLoadError::IntegrityMissing;
/// let _ = error;
/// ```
#[derive(Debug, Error)]
pub enum PluginLoadError {
    /// The manifest's `project.kind` is invalid for a plugin.
    #[error("manifest project.kind が plugin ではありません: {kind}")]
    NotPluginProject { kind: String },
    /// Failed to load the manifest.
    #[error("manifest 読み込みに失敗しました: {message}")]
    ManifestLoad { message: String },
    /// Failed to parse the capability declaration in the manifest.
    #[error("manifest capability 解析に失敗しました: {0}")]
    ManifestCapability(#[from] ManifestCapabilityError),
    /// Failed to register a capability.
    #[error("capability 登録に失敗しました: {0}")]
    CapabilityRegistration(#[from] CapabilityError),
    /// 仮登録を公開するときに既存の名前と衝突した。
    #[error("plugin.registration.not_applied: {plugin_id} publish: {reason}")]
    RegistrationConflict {
        plugin_id: String,
        #[source]
        reason: CapabilityError,
    },
    /// Failed to load the bundle.
    #[error("bundle 読み込みに失敗しました: {message}")]
    BundleLoad { message: String },
    /// The integrity envelope required by strict mode is missing.
    #[error("plugin integrity envelope が見つかりません (Strict モード)")]
    IntegrityMissing,
    /// Canonical digest verification failed.
    #[error("plugin bundle integrity の検証に失敗しました: {reason}")]
    IntegrityInvalid { reason: String },
    /// The required cryptographic signature is missing.
    #[error("plugin signature が見つかりません")]
    SignatureMissing,
    /// Cryptographic signature verification failed.
    #[error("plugin signature の検証に失敗しました: {reason}")]
    SignatureInvalid { reason: String },
}

/// Plugin runtime error.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::{PluginError, PluginLoadError};
///
/// let error = PluginError::Load(PluginLoadError::SignatureMissing);
/// let _ = error;
/// ```
#[derive(Debug, Error)]
pub enum PluginError {
    /// Loading failed.
    #[error("plugin load error: {0}")]
    Load(#[from] PluginLoadError),
    /// Capability registration or lookup failed.
    #[error("plugin capability error: {0}")]
    Capability(#[from] CapabilityError),
    /// Verification failed.
    #[error("plugin verification failed: {message}")]
    VerificationFailed { message: String },
    /// A policy violation was detected.
    #[error("plugin policy violation: {message}")]
    PolicyViolation { message: String },
    /// An I/O operation failed.
    #[error("plugin io error: {message}")]
    Io { message: String },
    /// The plugin is already loaded.
    #[error("plugin already loaded: {plugin_id}")]
    AlreadyLoaded { plugin_id: String },
    /// The requested plugin is not loaded.
    #[error("plugin not loaded: {plugin_id}")]
    NotLoaded { plugin_id: String },
    /// A bridge operation failed.
    #[error("plugin bridge error: {message}")]
    Bridge { message: String },
    /// The plugin entry point failed with a stable error classification.
    #[error("plugin invocation failed ({code}): {message}")]
    InvocationFailed {
        /// Invocation failure classification.
        code: PluginInvokeErrorCode,
        /// User-facing details.
        message: String,
    },
    /// Bundle installation failed.
    #[error("plugin bundle install failed: {message}")]
    BundleInstallFailed {
        message: String,
        capability_error: Option<CapabilityError>,
    },
}

/// Stable failure classifications returned at the plugin invocation boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginInvokeErrorCode {
    NativeUnsupported,
    NativeCapabilityDenied,
    NativeLoadFailed,
    NativeIntegrityMismatch,
    NativeCallFailed,
    NativeCloseFailed,
    EntrypointNotAllowed,
    AbiMismatch,
    PayloadTooLarge,
    InvalidResponseLength,
    ResponseTooLarge,
    MemoryOutOfBounds,
    MissingExport,
    SignatureMismatch,
    Trap,
    ResourceExhausted,
    InternalState,
}

/// Public two-field representation of `std.system.runtime.PluginInvokeError`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInvokeError {
    pub code: String,
    pub message: String,
}

impl From<&PluginError> for PluginInvokeError {
    fn from(error: &PluginError) -> Self {
        let code = match error {
            PluginError::Load(_) => "runtime.plugin.load_failed",
            PluginError::Capability(error) => error.code(),
            PluginError::VerificationFailed { .. } => "runtime.plugin.verify_failed",
            PluginError::PolicyViolation { .. } => "runtime.plugin.policy_violation",
            PluginError::Io { .. } => "runtime.plugin.io_error",
            PluginError::AlreadyLoaded { .. } => "runtime.plugin.already_loaded",
            PluginError::NotLoaded { .. } => "runtime.plugin.not_loaded",
            PluginError::Bridge { .. } => "runtime.plugin.bridge_error",
            PluginError::InvocationFailed { code, .. } => code.diagnostic_code(),
            PluginError::BundleInstallFailed { .. } => "runtime.plugin.bundle_install_failed",
        };
        Self {
            code: code.to_string(),
            message: error.to_string(),
        }
    }
}

impl PluginInvokeErrorCode {
    /// Snake case name used in diagnostics and audit records.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NativeUnsupported => "native_unsupported",
            Self::NativeCapabilityDenied => "native_capability_denied",
            Self::NativeLoadFailed => "native_load_failed",
            Self::NativeIntegrityMismatch => "native_integrity_mismatch",
            Self::NativeCallFailed => "native_call_failed",
            Self::NativeCloseFailed => "native_close_failed",
            Self::EntrypointNotAllowed => "entrypoint_not_allowed",
            Self::AbiMismatch => "abi_mismatch",
            Self::PayloadTooLarge => "payload_too_large",
            Self::InvalidResponseLength => "invalid_response_length",
            Self::ResponseTooLarge => "response_too_large",
            Self::MemoryOutOfBounds => "memory_out_of_bounds",
            Self::MissingExport => "missing_export",
            Self::SignatureMismatch => "signature_mismatch",
            Self::Trap => "trap",
            Self::ResourceExhausted => "resource_exhausted",
            Self::InternalState => "internal_state",
        }
    }

    /// Stable fully qualified code used in public diagnostics.
    pub const fn diagnostic_code(self) -> &'static str {
        match self {
            Self::NativeUnsupported => "runtime.plugin.invoke.native_unsupported",
            Self::NativeCapabilityDenied => "runtime.plugin.invoke.native_capability_denied",
            Self::NativeLoadFailed => "runtime.plugin.invoke.native_load_failed",
            Self::NativeIntegrityMismatch => "runtime.plugin.invoke.native_integrity_mismatch",
            Self::NativeCallFailed => "runtime.plugin.invoke.native_call_failed",
            Self::NativeCloseFailed => "runtime.plugin.invoke.native_close_failed",
            Self::EntrypointNotAllowed => "runtime.plugin.invoke.entrypoint_not_allowed",
            Self::AbiMismatch => "runtime.plugin.invoke.abi_mismatch",
            Self::PayloadTooLarge => "runtime.plugin.invoke.payload_too_large",
            Self::InvalidResponseLength => "runtime.plugin.invoke.invalid_response_length",
            Self::ResponseTooLarge => "runtime.plugin.invoke.response_too_large",
            Self::MemoryOutOfBounds => "runtime.plugin.invoke.memory_out_of_bounds",
            Self::MissingExport => "runtime.plugin.invoke.missing_export",
            Self::SignatureMismatch => "runtime.plugin.invoke.signature_mismatch",
            Self::Trap => "runtime.plugin.invoke.trap",
            Self::ResourceExhausted => "runtime.plugin.invoke.resource_exhausted",
            Self::InternalState => "runtime.plugin.invoke.internal_state",
        }
    }
}

impl std::fmt::Display for PluginInvokeErrorCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Common plugin operation failure classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginFailureClass {
    /// Policy violation, such as a permission or contract violation.
    PolicyViolation,
    /// Integrity violation, such as a signature error or detected tampering.
    IntegrityFailure,
    /// Compatibility violation, such as inconsistent state or unmet installation requirements.
    CompatibilityFailure,
    /// Runtime failure, such as an I/O, bridge, or internal execution failure.
    RuntimeFailure,
}

impl PluginFailureClass {
    /// Returns the string representation.
    pub fn as_str(self) -> &'static str {
        match self {
            PluginFailureClass::PolicyViolation => "policy_violation",
            PluginFailureClass::IntegrityFailure => "integrity_failure",
            PluginFailureClass::CompatibilityFailure => "compatibility_failure",
            PluginFailureClass::RuntimeFailure => "runtime_failure",
        }
    }

    /// Classifies a `PluginError`.
    ///
    /// Error classification mapping.
    /// - `Load(SignatureMissing|SignatureInvalid)` / `VerificationFailed` => `integrity_failure`
    /// - `Capability` / `PolicyViolation` => `policy_violation`
    /// - `AlreadyLoaded` / `NotLoaded` / `Load(NotPluginProject)` => `compatibility_failure`
    /// - `Load(ManifestLoad|ManifestCapability|CapabilityRegistration|BundleLoad)` / `Io` / `Bridge` / `BundleInstallFailed` => `runtime_failure`
    pub fn from_plugin_error(error: &PluginError) -> Self {
        match error {
            PluginError::Load(load_error) => match load_error {
                PluginLoadError::IntegrityMissing
                | PluginLoadError::IntegrityInvalid { .. }
                | PluginLoadError::SignatureMissing
                | PluginLoadError::SignatureInvalid { .. } => PluginFailureClass::IntegrityFailure,
                PluginLoadError::NotPluginProject { .. } => {
                    PluginFailureClass::CompatibilityFailure
                }
                PluginLoadError::RegistrationConflict { .. } => {
                    PluginFailureClass::CompatibilityFailure
                }
                PluginLoadError::ManifestLoad { .. }
                | PluginLoadError::ManifestCapability(_)
                | PluginLoadError::CapabilityRegistration(_)
                | PluginLoadError::BundleLoad { .. } => PluginFailureClass::RuntimeFailure,
            },
            PluginError::Capability(_) => PluginFailureClass::PolicyViolation,
            PluginError::PolicyViolation { .. } => PluginFailureClass::PolicyViolation,
            PluginError::VerificationFailed { .. } => PluginFailureClass::IntegrityFailure,
            PluginError::AlreadyLoaded { .. } | PluginError::NotLoaded { .. } => {
                PluginFailureClass::CompatibilityFailure
            }
            PluginError::Io { .. }
            | PluginError::Bridge { .. }
            | PluginError::InvocationFailed { .. }
            | PluginError::BundleInstallFailed { .. } => PluginFailureClass::RuntimeFailure,
        }
    }
}

impl From<&PluginError> for PluginFailureClass {
    fn from(value: &PluginError) -> Self {
        Self::from_plugin_error(value)
    }
}

impl From<PluginError> for PluginFailureClass {
    fn from(value: PluginError) -> Self {
        Self::from_plugin_error(&value)
    }
}

impl PluginError {
    /// Produces a diagnostic with bridge information.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::plugin::PluginError;
    ///
    /// let error = PluginError::VerificationFailed {
    ///     message: "signature mismatch".to_string(),
    /// };
    /// let diagnostic = error.into_diagnostic_with_bridge(None, None);
    /// let _ = diagnostic;
    /// ```
    ///
    /// # Notes
    ///
    /// - When a `capability` is provided, adds bridge stage information to the audit record.
    /// - On a capability stage mismatch, replaces the diagnostic code and message.
    pub fn into_diagnostic_with_bridge(
        self,
        bridge_id: Option<&str>,
        capability: Option<&str>,
    ) -> GuardDiagnostic {
        let (mut code, kind, mut message, capability_error) = match &self {
            PluginError::Load(error) => (
                "runtime.plugin.load_failed",
                "load",
                error.to_string(),
                None,
            ),
            PluginError::Capability(error) => (
                error.code(),
                "capability",
                error.detail().into(),
                Some(error),
            ),
            PluginError::VerificationFailed { message } => (
                "runtime.plugin.verify_failed",
                "verify",
                message.clone(),
                None,
            ),
            PluginError::PolicyViolation { message } => (
                "runtime.plugin.policy_violation",
                "policy_violation",
                message.clone(),
                None,
            ),
            PluginError::Io { message } => ("runtime.plugin.io_error", "io", message.clone(), None),
            PluginError::AlreadyLoaded { plugin_id } => (
                "runtime.plugin.already_loaded",
                "already_loaded",
                format!("plugin already loaded: {plugin_id}"),
                None,
            ),
            PluginError::NotLoaded { plugin_id } => (
                "runtime.plugin.not_loaded",
                "not_loaded",
                format!("plugin not loaded: {plugin_id}"),
                None,
            ),
            PluginError::Bridge { message } => (
                "runtime.plugin.bridge_error",
                "bridge",
                message.clone(),
                None,
            ),
            PluginError::InvocationFailed { code, message } => {
                (code.diagnostic_code(), "invoke", message.clone(), None)
            }
            PluginError::BundleInstallFailed {
                message,
                capability_error,
            } => (
                "runtime.plugin.bundle_install_failed",
                "bundle_install_failed",
                message.clone(),
                capability_error.as_ref(),
            ),
        };

        let stage_snapshot = capability_error.and_then(stage_mismatch_snapshot);
        if let Some(snapshot) = stage_snapshot.as_ref() {
            code = "effects.contract.stage_mismatch";
            message = snapshot.detail.clone();
        }

        let mut extensions = JsonMap::new();
        let mut plugin_meta = JsonMap::new();
        plugin_meta.insert("kind".into(), Value::String(kind.to_string()));
        plugin_meta.insert("message".into(), Value::String(message.clone()));
        if let Some(capability) = capability {
            plugin_meta.insert("capability".into(), Value::String(capability.to_string()));
        }
        if let Some(bridge_id) = bridge_id {
            plugin_meta.insert("bridge_id".into(), Value::String(bridge_id.to_string()));
        }
        extensions.insert("plugin".into(), Value::Object(plugin_meta));
        extensions.insert("message".into(), Value::String(message.clone()));

        let mut audit_metadata = JsonMap::new();
        audit_metadata.insert("plugin.error.kind".into(), Value::String(kind.to_string()));
        audit_metadata.insert(
            "plugin.error.message".into(),
            Value::String(message.clone()),
        );

        if let Some(snapshot) = stage_snapshot {
            extensions.insert(
                "effects.contract.capability".into(),
                Value::String(snapshot.capability_id.clone()),
            );
            extensions.insert(
                "effects.contract.stage.required".into(),
                Value::String(stage_requirement_label(snapshot.required)),
            );
            extensions.insert(
                "effects.contract.stage.actual".into(),
                Value::String(snapshot.actual.as_str().into()),
            );
            if !snapshot.required_effects.is_empty() {
                extensions.insert(
                    "effects.contract.required_effects".into(),
                    Value::Array(
                        snapshot
                            .required_effects
                            .iter()
                            .cloned()
                            .map(Value::String)
                            .collect(),
                    ),
                );
            }
            if !snapshot.missing_effects.is_empty() {
                extensions.insert(
                    "effects.contract.missing_effects".into(),
                    Value::Array(
                        snapshot
                            .missing_effects
                            .iter()
                            .cloned()
                            .map(Value::String)
                            .collect(),
                    ),
                );
            }
            extensions.insert(
                "effects.contract.detail".into(),
                Value::String(snapshot.detail.clone()),
            );

            audit_metadata.insert(
                "effect.capability".into(),
                Value::String(snapshot.capability_id.clone()),
            );
            audit_metadata.insert(
                "effect.stage.required".into(),
                Value::String(stage_requirement_label(snapshot.required)),
            );
            audit_metadata.insert(
                "effect.stage.actual".into(),
                Value::String(snapshot.actual.as_str().into()),
            );
            if !snapshot.required_effects.is_empty() {
                audit_metadata.insert(
                    "effect.required_effects".into(),
                    Value::Array(
                        snapshot
                            .required_effects
                            .iter()
                            .cloned()
                            .map(Value::String)
                            .collect(),
                    ),
                );
            }
            if !snapshot.missing_effects.is_empty() {
                audit_metadata.insert(
                    "effect.missing_effects".into(),
                    Value::Array(
                        snapshot
                            .missing_effects
                            .iter()
                            .cloned()
                            .map(Value::String)
                            .collect(),
                    ),
                );
            }
            audit_metadata.insert(
                "effects.contract.detail".into(),
                Value::String(snapshot.detail.clone()),
            );
        }
        if let Some(capability) = capability {
            let bridge_id = bridge_id
                .map(str::to_string)
                .unwrap_or_else(|| format!("plugin::{capability}"));
            attach_bridge_stage_metadata(&bridge_id, capability, &mut audit_metadata);
        }

        GuardDiagnostic {
            code,
            domain: "runtime",
            severity: DiagnosticSeverity::Error,
            message,
            notes: Vec::new(),
            extensions,
            audit_metadata,
        }
    }
}

impl IntoDiagnostic for PluginError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        self.into_diagnostic_with_bridge(None, None)
    }
}

/// Loader for plugin registration.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::PluginLoader;
///
/// let _loader = PluginLoader::new();
/// ```
#[derive(Debug, Clone)]
pub struct PluginLoader {
    /// Global registry for capability registration.
    registry: &'static CapabilityRegistry,
    /// Local trust store for publisher signatures.
    trust_store: PluginTrustStore,
    /// Fixed time for tests and reproducible verification. Defaults to the current time.
    verification_time: Option<OffsetDateTime>,
}

impl PluginLoader {
    /// Creates a loader.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::plugin::PluginLoader;
    ///
    /// let _loader = PluginLoader::new();
    /// ```
    pub fn new() -> Self {
        Self {
            registry: CapabilityRegistry::registry(),
            trust_store: PluginTrustStore::default(),
            verification_time: None,
        }
    }

    /// Sets the local trusted key set.
    pub fn with_trust_store(
        mut self,
        trust_store: PluginTrustStore,
    ) -> Result<Self, PluginLoadError> {
        trust_store.validate()?;
        self.trust_store = trust_store;
        Ok(self)
    }

    /// Sets a fixed RFC 3339 time for reproducible verification.
    pub fn with_verification_time(mut self, timestamp: &str) -> Result<Self, PluginLoadError> {
        self.verification_time = Some(parse_plugin_timestamp(
            timestamp,
            "plugin.signature.verification_time_invalid",
        )?);
        Ok(self)
    }

    /// Verifies the bundle's canonical digest and records an audit event.
    pub(crate) fn verify_bundle_trust(
        &self,
        bundle: &PluginBundleManifest,
        policy: VerificationPolicy,
    ) -> Result<(IntegrityStatus, Option<SignatureStatus>), PluginLoadError> {
        self.verify_bundle_trust_for(bundle, policy, SignatureRequirement::Unspecified)
    }

    pub(crate) fn verify_bundle_trust_for(
        &self,
        bundle: &PluginBundleManifest,
        policy: VerificationPolicy,
        requirement: SignatureRequirement,
    ) -> Result<(IntegrityStatus, Option<SignatureStatus>), PluginLoadError> {
        let policy = match requirement {
            SignatureRequirement::Unspecified => policy,
            _ => VerificationPolicy::Strict,
        };
        let integrity_status = verify_plugin_integrity(bundle, policy)?;
        record_integrity_audit(bundle, &integrity_status);
        let signature_status = verify_plugin_signature(
            bundle,
            &self.trust_store,
            self.verification_time
                .unwrap_or_else(OffsetDateTime::now_utc),
            requirement,
        )?;
        Ok((integrity_status, signature_status))
    }

    /// Registers the plugins in a bundle and verifies its integrity.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    ///
    /// use reml_runtime::config::manifest::Manifest;
    /// use reml_runtime::runtime::plugin::{
    ///     PluginBundleManifest, PluginLoader, VerificationPolicy,
    /// };
    ///
    /// let loader = PluginLoader::new();
    /// let bundle = PluginBundleManifest {
    ///     bundle_id: "example.bundle".to_string(),
    ///     bundle_version: "0.1.0".to_string(),
    ///     plugins: vec![Manifest::default()],
    ///     plugin_capability_classes: vec![reml_runtime::capability::PluginCapabilityClass::Safe],
    ///     signature: None,
    ///     bundle_hash: None,
    ///     modules: Vec::new(),
    ///     manifest_paths: vec![PathBuf::from("reml.toml")],
    /// };
    /// let _ = loader.register_bundle(bundle, VerificationPolicy::Permissive);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if bundle signature verification or capability registration fails.
    pub fn register_bundle(
        &self,
        bundle: PluginBundleManifest,
        policy: VerificationPolicy,
    ) -> Result<PluginBundleRegistration, PluginLoadError> {
        let (integrity_status, signature_status) = self.verify_bundle_trust(&bundle, policy)?;
        let context = BundleContext::new(&bundle, integrity_status.clone());
        let pending = self.prepare_bundle_registration(&bundle, &context)?;
        let registered = self.publish_registrations(pending, Some(&context))?;
        Ok(PluginBundleRegistration {
            bundle_id: bundle.bundle_id,
            bundle_version: bundle.bundle_version,
            plugins: registered,
            integrity_status,
            signature_status,
        })
    }

    /// Loads and registers a bundle from a file.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::runtime::plugin::{PluginLoader, VerificationPolicy};
    ///
    /// let loader = PluginLoader::new();
    /// let _ = loader.register_bundle_path("bundle.json", VerificationPolicy::Permissive);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if bundle loading, integrity verification, or capability registration fails.
    pub fn register_bundle_path(
        &self,
        path: impl AsRef<Path>,
        policy: VerificationPolicy,
    ) -> Result<PluginBundleRegistration, PluginLoadError> {
        let (bundle, _) = load_bundle_from_path(path)?;
        self.register_bundle(bundle, policy)
    }

    /// Loads a bundle file and verifies its integrity.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::runtime::plugin::{PluginLoader, VerificationPolicy};
    ///
    /// let loader = PluginLoader::new();
    /// let _ = loader.verify_bundle_path("bundle.json", VerificationPolicy::Strict);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if bundle loading or integrity verification fails.
    pub fn verify_bundle_path(
        &self,
        path: impl AsRef<Path>,
        policy: VerificationPolicy,
    ) -> Result<PluginBundleVerification, PluginLoadError> {
        let (bundle, _) = load_bundle_from_path(path)?;
        self.verify_loaded_bundle(&bundle, policy, SignatureRequirement::Unspecified)
    }

    pub(crate) fn verify_loaded_bundle(
        &self,
        bundle: &PluginBundleManifest,
        policy: VerificationPolicy,
        requirement: SignatureRequirement,
    ) -> Result<PluginBundleVerification, PluginLoadError> {
        let (integrity_status, signature_status) =
            self.verify_bundle_trust_for(bundle, policy, requirement)?;
        let manifest_paths = bundle
            .manifest_paths
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect::<Vec<_>>();
        Ok(PluginBundleVerification {
            bundle_id: bundle.bundle_id.clone(),
            bundle_version: bundle.bundle_version.clone(),
            integrity_status,
            signature_status,
            bundle_hash: bundle.bundle_hash.clone(),
            manifest_paths,
        })
    }

    /// Loads a bundle file without registering its plugins.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::runtime::plugin::PluginLoader;
    ///
    /// let loader = PluginLoader::new();
    /// let _ = loader.load_bundle_manifest("bundle.json");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if bundle loading fails.
    pub fn load_bundle_manifest(
        &self,
        path: impl AsRef<Path>,
    ) -> Result<PluginBundleManifest, PluginLoadError> {
        load_bundle_from_path(path).map(|(manifest, _)| manifest)
    }

    pub(super) fn load_bundle_for_action(
        &self,
        path: impl AsRef<Path>,
    ) -> Result<(PluginBundleManifest, BundleRuntimeArtifacts), PluginLoadError> {
        load_bundle_from_path(path)
    }

    /// Registers plugin capabilities from a manifest file.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::runtime::plugin::PluginLoader;
    ///
    /// let loader = PluginLoader::new();
    /// let _ = loader.register_manifest_path("reml.toml");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if manifest loading or capability registration fails.
    pub fn register_manifest_path(
        &self,
        path: impl AsRef<Path>,
    ) -> Result<PluginRegistration, PluginLoadError> {
        let manifest = load_manifest(path).map_err(|diagnostic| PluginLoadError::ManifestLoad {
            message: diagnostic.message,
        })?;
        self.register_manifest_with_context(&manifest, None, None)
    }

    /// Registers plugin capabilities from an already loaded manifest.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::config::manifest::Manifest;
    /// use reml_runtime::runtime::plugin::PluginLoader;
    ///
    /// let manifest = Manifest::default();
    /// let loader = PluginLoader::new();
    /// let _ = loader.register_manifest(&manifest);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if capability registration fails.
    pub fn register_manifest(
        &self,
        manifest: &Manifest,
    ) -> Result<PluginRegistration, PluginLoadError> {
        self.register_manifest_with_context(manifest, None, None)
    }

    /// Registers a capability using additional information from the bundle.
    pub(crate) fn register_manifest_with_context(
        &self,
        manifest: &Manifest,
        context: Option<&BundleContext>,
        bundle_class_hint: Option<PluginCapabilityClass>,
    ) -> Result<PluginRegistration, PluginLoadError> {
        let pending = Self::prepare_manifest_registration(manifest, context, bundle_class_hint)?;
        self.publish_registrations(vec![pending], context)
            .map(|mut registrations| registrations.remove(0))
    }

    pub(super) fn prepare_bundle_registration(
        &self,
        bundle: &PluginBundleManifest,
        context: &BundleContext,
    ) -> Result<Vec<PendingPluginRegistration>, PluginLoadError> {
        bundle
            .plugins
            .iter()
            .enumerate()
            .map(|(index, manifest)| {
                let class_hint = bundle.plugin_capability_classes.get(index).copied();
                Self::prepare_manifest_registration(manifest, Some(context), class_hint)
                    .inspect_err(|error| {
                        record_registration_rollback(
                            context,
                            Some(&manifest.project.name.0),
                            "prepare",
                            &error.to_string(),
                        );
                    })
            })
            .collect()
    }

    fn prepare_manifest_registration(
        manifest: &Manifest,
        context: Option<&BundleContext>,
        bundle_class_hint: Option<PluginCapabilityClass>,
    ) -> Result<PendingPluginRegistration, PluginLoadError> {
        if !matches!(manifest.project.kind, ProjectKind::Plugin) {
            return Err(PluginLoadError::NotPluginProject {
                kind: manifest.project.kind.as_str().to_string(),
            });
        }

        let capabilities = ManifestCapabilities::from_manifest(manifest)?;
        let package = manifest.project.name.0.clone();
        // 公式の資源提供元は既存のCapabilityを起動条件として宣言する。
        // 登録所有権を取得しないため、提供元の終了でも標準の登録を外さない。
        let builtin_requirement = if manifest.plugin.abi_version.as_deref()
            == Some(reml_contracts::native_plugin::ABI_VERSION)
        {
            reml_contracts::resource_plugin::required_capability(&package)
        } else {
            None
        };
        let capability_ids: Vec<_> = capabilities
            .ids()
            .into_iter()
            .filter(|id| builtin_requirement != Some(id.as_str()))
            .collect();
        let version = normalize_version(&manifest.project.version.0);
        let capability_class =
            bundle_class_hint.unwrap_or_else(|| resolve_manifest_capability_class(manifest));
        let mut metadata =
            PluginCapabilityMetadata::new(package.clone(), version.clone(), capability_ids.clone())
                .with_capability_class(capability_class);
        if let Some(context) = context {
            metadata.bundle_id = Some(context.bundle_id.clone());
            metadata.bundle_version = Some(context.bundle_version.clone());
        }

        let handles = capability_ids
            .iter()
            .filter_map(|id| {
                let record = capabilities.get(id)?;
                let effects: Vec<&str> =
                    record.declared_effects.iter().map(String::as_str).collect();
                Some(CapabilityRegistry::prepare_plugin_capability(
                    id,
                    stage_from_requirement(record.stage),
                    &effects,
                    metadata.clone(),
                    manifest.manifest_path().cloned(),
                ))
            })
            .collect();
        Ok(PendingPluginRegistration {
            registration: PluginRegistration {
                plugin_id: package,
                capabilities: capability_ids,
            },
            capabilities,
            handles,
        })
    }

    pub(super) fn publish_registrations(
        &self,
        pending: Vec<PendingPluginRegistration>,
        context: Option<&BundleContext>,
    ) -> Result<Vec<PluginRegistration>, PluginLoadError> {
        self.publish_plugin_registrations(pending, Vec::new(), context)
    }

    pub(crate) fn publish_plugin_registrations(
        &self,
        mut pending: Vec<PendingPluginRegistration>,
        definitions: Vec<PluginDefinition>,
        context: Option<&BundleContext>,
    ) -> Result<Vec<PluginRegistration>, PluginLoadError> {
        let owners: BTreeMap<_, _> = definitions
            .iter()
            .map(|definition| {
                (
                    format!("{}:{}", definition.kind.as_str(), definition.name),
                    definition.plugin_id.clone(),
                )
            })
            .collect();
        let handles = pending
            .iter_mut()
            .flat_map(|entry| std::mem::take(&mut entry.handles))
            .collect();
        if let Err(error) = self.registry.register_plugin_batch(handles, definitions) {
            if let Some(context) = context {
                let failed_plugin = match &error {
                    CapabilityError::AlreadyRegistered { capability_id, .. } => {
                        owners.get(capability_id).map(String::as_str).or_else(|| {
                            pending
                                .iter()
                                .rev()
                                .find(|entry| {
                                    entry.registration.capabilities.contains(capability_id)
                                })
                                .map(|entry| entry.registration.plugin_id.as_str())
                        })
                    }
                    _ => None,
                };
                record_registration_rollback(context, failed_plugin, "publish", &error.to_string());
                if let Some(plugin_id) = failed_plugin {
                    return Err(PluginLoadError::RegistrationConflict {
                        plugin_id: plugin_id.into(),
                        reason: error,
                    });
                }
            }
            return Err(error.into());
        }
        Ok(pending
            .into_iter()
            .map(|entry| {
                for id in &entry.registration.capabilities {
                    if let Some(record) = entry.capabilities.get(id) {
                        record_register_capability_audit(
                            &entry.registration.plugin_id,
                            id,
                            record.stage,
                            &record.declared_effects,
                            context,
                        );
                    }
                }
                record_install_audit(&entry.registration, context);
                entry.registration
            })
            .collect())
    }
}

impl Default for PluginLoader {
    fn default() -> Self {
        Self::new()
    }
}

/// Normalizes a version string by trimming whitespace.
fn normalize_version(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Extracts the stage ID to register from a stage requirement.
fn stage_from_requirement(requirement: StageRequirement) -> StageId {
    match requirement {
        StageRequirement::Exact(stage) | StageRequirement::AtLeast(stage) => stage,
    }
}

/// Converts the stage requirement into an audit label.
fn stage_requirement_label(requirement: StageRequirement) -> String {
    match requirement {
        StageRequirement::Exact(stage) => stage.as_str().into(),
        StageRequirement::AtLeast(stage) => format!("at_least {}", stage.as_str()),
    }
}

/// Infers a capability class from the manifest's declared effects.
pub(super) fn resolve_manifest_capability_class(manifest: &Manifest) -> PluginCapabilityClass {
    let mut resolved = PluginCapabilityClass::Safe;
    for entry in &manifest.run.target.capabilities {
        for effect in &entry.declared_effects {
            resolved = resolved.max(class_from_declared_effect(effect));
            if resolved == PluginCapabilityClass::Unsafe {
                return resolved;
            }
        }
    }
    resolved
}

/// Returns the minimum capability class for an effect tag.
fn class_from_declared_effect(effect: &str) -> PluginCapabilityClass {
    let normalized = effect.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "unsafe" => PluginCapabilityClass::Unsafe,
        "security" | "syscall" | "ffi" | "native" | "network" | "net" => {
            PluginCapabilityClass::Privileged
        }
        _ => PluginCapabilityClass::Safe,
    }
}

/// Resolves the capability class from a bundle entry.
fn resolve_bundle_entry_capability_class(
    entry: &PluginBundleEntry,
    manifest: &Manifest,
    selected: Option<&PluginRuntimeArtifact>,
) -> Result<PluginCapabilityClass, PluginLoadError> {
    let mut resolved = resolve_manifest_capability_class(manifest);
    for artifact in &entry.runtime_artifacts {
        if let Some(profile) = artifact.capability_profile.as_deref() {
            let class = PluginCapabilityClass::from_profile_label(profile).ok_or_else(|| {
                PluginLoadError::BundleLoad {
                    message: format!("unknown capability_profile `{profile}`"),
                }
            })?;
            if selected.is_none_or(|selected| selected.path_or_uri == artifact.path_or_uri) {
                resolved = resolved.max(class);
            }
        }
    }
    Ok(resolved)
}

/// Compares the bundle's declared digest with its computed canonical digest.
///
/// This check covers the digest alone and never returns `SignatureStatus::Verified`.
fn verify_plugin_integrity(
    bundle: &PluginBundleManifest,
    policy: VerificationPolicy,
) -> Result<IntegrityStatus, PluginLoadError> {
    let signature = match bundle.signature.as_ref() {
        Some(signature) => signature,
        None => {
            return match policy {
                VerificationPolicy::Strict => {
                    record_integrity_failure_audit(bundle, "integrity envelope が見つかりません");
                    Err(PluginLoadError::IntegrityMissing)
                }
                VerificationPolicy::Permissive => Ok(IntegrityStatus::Skipped),
            };
        }
    };

    if signature.algorithm.as_str().trim().is_empty() {
        record_integrity_failure_audit(bundle, "algorithm が空です");
        return Err(PluginLoadError::IntegrityInvalid {
            reason: "algorithm が空です".to_string(),
        });
    }

    if matches!(signature.algorithm, SignatureAlgorithm::Unknown(_)) {
        record_signature_failure_audit(
            bundle,
            &format!(
                "plugin.signature.algorithm_unknown: {}",
                signature.algorithm.as_str()
            ),
        );
        return Err(PluginLoadError::SignatureInvalid {
            reason: format!(
                "plugin.signature.algorithm_unknown: {}",
                signature.algorithm.as_str()
            ),
        });
    }

    let signature_hash = signature.bundle_hash.as_deref();
    if signature_hash.is_none() || bundle.bundle_hash.is_none() {
        return match policy {
            VerificationPolicy::Strict => {
                record_integrity_failure_audit(bundle, "bundle_hash が不足しています");
                Err(PluginLoadError::IntegrityInvalid {
                    reason: "bundle_hash が不足しています".to_string(),
                })
            }
            VerificationPolicy::Permissive => Ok(IntegrityStatus::Skipped),
        };
    }

    if signature_hash != bundle.bundle_hash.as_deref() {
        record_integrity_failure_audit(bundle, "bundle_hash が一致しません");
        return Err(PluginLoadError::IntegrityInvalid {
            reason: "bundle_hash が一致しません".to_string(),
        });
    }

    Ok(IntegrityStatus::Checked)
}

/// Verifies a versioned Ed25519 envelope with a local trusted key.
fn verify_plugin_signature(
    bundle: &PluginBundleManifest,
    trust_store: &PluginTrustStore,
    now: OffsetDateTime,
    requirement: SignatureRequirement,
) -> Result<Option<SignatureStatus>, PluginLoadError> {
    let fail = |reason: String| {
        record_signature_failure_audit(bundle, &reason);
        PluginLoadError::SignatureInvalid { reason }
    };
    let signature = bundle
        .signature
        .as_ref()
        .filter(|envelope| !matches!(envelope.algorithm, SignatureAlgorithm::DigestOnlyV1));
    let Some(signature) = signature else {
        return match requirement {
            SignatureRequirement::Unspecified => Ok(None),
            SignatureRequirement::Development => Ok(Some(SignatureStatus::UnsignedDevelopment)),
            SignatureRequirement::Publisher => Err(fail(
                "plugin.signature.required: 対象プラグインの発行元署名が必要です".into(),
            )),
        };
    };
    if !matches!(signature.algorithm, SignatureAlgorithm::Ed25519) {
        return Err(fail("plugin.signature.algorithm_unsupported".into()));
    }
    if signature.envelope_version.as_deref() != Some("reml.plugin.signature/1") {
        return Err(fail(
            "plugin.signature.envelope_version_unsupported".to_string(),
        ));
    }
    let key_id = signature
        .key_id
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| fail("plugin.signature.key_id_missing".to_string()))?;
    let signature_hex = signature
        .signature_bytes
        .as_deref()
        .ok_or_else(|| fail("plugin.signature.bytes_missing".to_string()))?;
    let bundle_hash = signature
        .bundle_hash
        .as_deref()
        .ok_or_else(|| fail("plugin.signature.bundle_hash_missing".to_string()))?;
    if let Some(expires_at) = signature.expires_at.as_deref() {
        let expiry = parse_plugin_timestamp(expires_at, "plugin.signature.expiry_invalid")
            .map_err(|error| fail(error.to_string()))?;
        if now >= expiry {
            return Err(fail("plugin.signature.envelope_expired".to_string()));
        }
    }
    let trusted_key = trust_store
        .key(key_id)
        .ok_or_else(|| fail(format!("plugin.signature.key_unknown: {key_id}")))?;
    if let Some(revoked_at) = trusted_key.revoked_at.as_deref() {
        let revoked = parse_plugin_timestamp(revoked_at, "plugin.signature.revoked_at_invalid")
            .map_err(|error| fail(error.to_string()))?;
        if now >= revoked {
            return Err(fail(format!("plugin.signature.key_revoked: {key_id}")));
        }
    }
    if let Some(expires_at) = trusted_key.expires_at.as_deref() {
        let expiry = parse_plugin_timestamp(expires_at, "plugin.signature.key_expiry_invalid")
            .map_err(|error| fail(error.to_string()))?;
        if now >= expiry {
            return Err(fail(format!("plugin.signature.key_expired: {key_id}")));
        }
    }
    let public_key = decode_hex_array::<32>(&trusted_key.public_key)
        .map_err(|_| fail(format!("plugin.signature.public_key_invalid: {key_id}")))?;
    let signature_bytes = decode_hex_array::<64>(signature_hex)
        .map_err(|_| fail("plugin.signature.bytes_invalid".to_string()))?;
    let verifying_key = VerifyingKey::from_bytes(&public_key)
        .map_err(|_| fail(format!("plugin.signature.public_key_invalid: {key_id}")))?;
    verifying_key
        .verify(
            &plugin_signature_payload_v1(&bundle.bundle_id, &bundle.bundle_version, bundle_hash),
            &Signature::from_bytes(&signature_bytes),
        )
        .map_err(|_| fail("plugin.signature.mismatch".to_string()))?;
    if !matches!(requirement, SignatureRequirement::Unspecified) {
        if let Some(plugin) = bundle
            .plugins
            .iter()
            .find(|manifest| !trusted_key.plugin_ids.contains(&manifest.project.name.0))
        {
            return Err(fail(format!(
                "plugin.signature.publisher_mismatch: {key_id} ({})",
                plugin.project.name.0
            )));
        }
    }

    record_signature_audit(bundle, key_id, SignatureStatus::Verified);
    Ok(Some(SignatureStatus::Verified))
}

/// Builds the domain-separated payload signed by the Ed25519 v1 envelope.
pub fn plugin_signature_payload_v1(
    bundle_id: &str,
    bundle_version: &str,
    bundle_hash: &str,
) -> Vec<u8> {
    let mut payload = b"reml.plugin.signature.v1\0".to_vec();
    for field in [
        bundle_id.as_bytes(),
        bundle_version.as_bytes(),
        bundle_hash.as_bytes(),
    ] {
        payload.extend_from_slice(&(field.len() as u64).to_be_bytes());
        payload.extend_from_slice(field);
    }
    payload
}

/// Records a bundle integrity verification audit event.
fn record_integrity_audit(bundle: &PluginBundleManifest, status: &IntegrityStatus) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(PLUGIN_AUDIT_EVENT_VERIFY_INTEGRITY.to_string()),
    );
    metadata.insert(
        "event.domain".into(),
        Value::String(PLUGIN_DOMAIN.to_string()),
    );
    metadata.insert(
        "plugin.bundle_id".into(),
        Value::String(bundle.bundle_id.clone()),
    );
    metadata.insert(
        "plugin.bundle_version".into(),
        Value::String(bundle.bundle_version.clone()),
    );
    if let Some(bundle_hash) = &bundle.bundle_hash {
        metadata.insert(
            "plugin.bundle_hash".into(),
            Value::String(bundle_hash.clone()),
        );
    }
    if !bundle.modules.is_empty() {
        metadata.insert(
            "plugin.modules".into(),
            Value::Array(
                bundle
                    .modules
                    .iter()
                    .map(PluginModuleInfo::as_audit_value)
                    .collect(),
            ),
        );
    }
    metadata.insert(
        "plugin.integrity.status".into(),
        Value::String(
            match status {
                IntegrityStatus::Checked => "integrity_checked",
                IntegrityStatus::Skipped => "skipped",
            }
            .to_string(),
        ),
    );
    if let Some(signature) = &bundle.signature {
        metadata.insert(
            "plugin.signature.algorithm".into(),
            Value::String(signature.algorithm.as_str().to_string()),
        );
        if let Some(bundle_hash) = &signature.bundle_hash {
            metadata.insert(
                "plugin.signature.bundle_hash".into(),
                Value::String(bundle_hash.clone()),
            );
        }
        if let Some(issued_to) = &signature.issued_to {
            metadata.insert(
                "plugin.signature.issued_to".into(),
                Value::String(issued_to.clone()),
            );
        }
        if let Some(valid_until) = &signature.valid_until {
            metadata.insert(
                "plugin.signature.valid_until".into(),
                Value::String(valid_until.clone()),
            );
        }
    }
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("plugin.bundle".into()));
    let event = AuditEvent::new(timestamp, envelope);
    PLUGIN_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(event);
}

/// Records an audit event for bundle integrity verification failure.
fn record_integrity_failure_audit(bundle: &PluginBundleManifest, reason: &str) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(PLUGIN_EVENT_INTEGRITY_FAILURE.to_string()),
    );
    metadata.insert(
        "event.domain".into(),
        Value::String(PLUGIN_DOMAIN.to_string()),
    );
    metadata.insert(
        "plugin.bundle_id".into(),
        Value::String(bundle.bundle_id.clone()),
    );
    metadata.insert(
        "plugin.bundle_version".into(),
        Value::String(bundle.bundle_version.clone()),
    );
    if let Some(bundle_hash) = &bundle.bundle_hash {
        metadata.insert(
            "plugin.bundle_hash".into(),
            Value::String(bundle_hash.clone()),
        );
    }
    metadata.insert(
        "plugin.integrity.status".into(),
        Value::String("failed".to_string()),
    );
    metadata.insert(
        "plugin.integrity.reason".into(),
        Value::String(reason.to_string()),
    );
    if let Some(signature) = &bundle.signature {
        metadata.insert(
            "plugin.signature.algorithm".into(),
            Value::String(signature.algorithm.as_str().to_string()),
        );
        if let Some(bundle_hash) = &signature.bundle_hash {
            metadata.insert(
                "plugin.signature.bundle_hash".into(),
                Value::String(bundle_hash.clone()),
            );
        }
        if let Some(issued_to) = &signature.issued_to {
            metadata.insert(
                "plugin.signature.issued_to".into(),
                Value::String(issued_to.clone()),
            );
        }
        if let Some(valid_until) = &signature.valid_until {
            metadata.insert(
                "plugin.signature.valid_until".into(),
                Value::String(valid_until.clone()),
            );
        }
    }
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("plugin.integrity".into()));
    let event = AuditEvent::new(timestamp, envelope);
    PLUGIN_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(event);
}

/// Records successful cryptographic signature verification separately from bundle integrity.
fn record_signature_audit(bundle: &PluginBundleManifest, key_id: &str, status: SignatureStatus) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(PLUGIN_AUDIT_EVENT_VERIFY_SIGNATURE.to_string()),
    );
    metadata.insert(
        "event.domain".into(),
        Value::String(PLUGIN_DOMAIN.to_string()),
    );
    metadata.insert(
        "plugin.bundle_id".into(),
        Value::String(bundle.bundle_id.clone()),
    );
    metadata.insert(
        "plugin.bundle_version".into(),
        Value::String(bundle.bundle_version.clone()),
    );
    metadata.insert(
        "plugin.signature.algorithm".into(),
        Value::String("ed25519".to_string()),
    );
    metadata.insert(
        "plugin.signature.key_id".into(),
        Value::String(key_id.to_string()),
    );
    metadata.insert(
        "plugin.signature.status".into(),
        Value::String(
            match status {
                SignatureStatus::Verified => "signature_verified",
                SignatureStatus::Skipped => "skipped",
                SignatureStatus::UnsignedDevelopment => "unsigned_development",
            }
            .to_string(),
        ),
    );
    if let Some(bundle_hash) = &bundle.bundle_hash {
        metadata.insert(
            "plugin.bundle_hash".into(),
            Value::String(bundle_hash.clone()),
        );
    }
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("plugin.signature".into()));
    let event = AuditEvent::new(timestamp, envelope);
    PLUGIN_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(event);
}

/// Records cryptographic signature envelope failures separately from bundle integrity failures.
fn record_signature_failure_audit(bundle: &PluginBundleManifest, reason: &str) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(PLUGIN_EVENT_SIGNATURE_FAILURE.to_string()),
    );
    metadata.insert(
        "event.domain".into(),
        Value::String(PLUGIN_DOMAIN.to_string()),
    );
    metadata.insert(
        "plugin.bundle_id".into(),
        Value::String(bundle.bundle_id.clone()),
    );
    metadata.insert(
        "plugin.bundle_version".into(),
        Value::String(bundle.bundle_version.clone()),
    );
    metadata.insert(
        "plugin.signature.status".into(),
        Value::String("failed".to_string()),
    );
    metadata.insert(
        "plugin.signature.reason".into(),
        Value::String(reason.to_string()),
    );
    if let Some(signature) = &bundle.signature {
        metadata.insert(
            "plugin.signature.algorithm".into(),
            Value::String(signature.algorithm.as_str().to_string()),
        );
    }
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("plugin.signature".into()));
    let event = AuditEvent::new(timestamp, envelope);
    PLUGIN_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(event);
}

/// Records an audit event for an action phase.
pub(crate) struct ActionPhaseAuditContext<'a> {
    pub(crate) action: PluginActionKind,
    pub(crate) request_id: &'a str,
    pub(crate) plugin_ref: &'a str,
    pub(crate) route_context: Option<&'a PluginInstallRouteContext>,
    pub(crate) outcome: &'a str,
    pub(crate) register_api: Option<&'a str>,
    pub(crate) failure_class: Option<PluginFailureClass>,
    pub(crate) resolved_stage: Option<&'a str>,
    pub(crate) resolved_stage_source: Option<&'a str>,
    pub(crate) resolved_policy: Option<&'a str>,
    pub(crate) resolved_policy_source: Option<&'a str>,
    pub(crate) legacy_format: Option<bool>,
}

/// Records an audit event for an action phase.
pub(crate) fn record_action_phase_audit(event_kind: &str, context: ActionPhaseAuditContext<'_>) {
    let ActionPhaseAuditContext {
        action,
        request_id,
        plugin_ref,
        route_context,
        outcome,
        register_api,
        failure_class,
        resolved_stage,
        resolved_stage_source,
        resolved_policy,
        resolved_policy_source,
        legacy_format,
    } = context;
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata = JsonMap::new();
    metadata.insert("event.kind".into(), Value::String(event_kind.to_string()));
    metadata.insert(
        "event.domain".into(),
        Value::String(PLUGIN_DOMAIN.to_string()),
    );
    metadata.insert(
        "plugin.action".into(),
        Value::String(
            match action {
                PluginActionKind::Install => "install",
                PluginActionKind::Verify => "verify",
                PluginActionKind::DryRun => "dry_run",
            }
            .to_string(),
        ),
    );
    metadata.insert(
        "plugin.request_id".into(),
        Value::String(request_id.to_string()),
    );
    metadata.insert("plugin.ref".into(), Value::String(plugin_ref.to_string()));
    metadata.insert(
        "plugin.action.outcome".into(),
        Value::String(outcome.to_string()),
    );
    apply_install_route_metadata(&mut metadata, route_context);
    if event_kind == PLUGIN_AUDIT_EVENT_RESOLVE {
        if let Some(context) = route_context {
            metadata.insert(
                "plugin.resolve.source".into(),
                Value::String(context.route_label().to_string()),
            );
        }
    }
    if let Some(stage) = resolved_stage {
        metadata.insert(
            "plugin.policy.stage".into(),
            Value::String(stage.to_string()),
        );
    }
    if let Some(stage_source) = resolved_stage_source {
        metadata.insert(
            "plugin.policy.stage_source".into(),
            Value::String(stage_source.to_string()),
        );
    }
    if let Some(policy) = resolved_policy {
        metadata.insert(
            "plugin.policy.mode".into(),
            Value::String(policy.to_string()),
        );
    }
    if let Some(policy_source) = resolved_policy_source {
        metadata.insert(
            "plugin.policy.mode_source".into(),
            Value::String(policy_source.to_string()),
        );
    }
    if let Some(register_api) = register_api {
        metadata.insert("status".into(), Value::String(register_api.to_string()));
        metadata.insert(
            "plugin.register_api".into(),
            Value::String(register_api.to_string()),
        );
    }
    if let Some(failure_class) = failure_class {
        metadata.insert(
            "plugin.failure_class".into(),
            Value::String(failure_class.as_str().to_string()),
        );
    }
    if let Some(legacy_format) = legacy_format {
        metadata.insert(
            "plugin.resolve.legacy_format".into(),
            Value::Bool(legacy_format),
        );
    }
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("plugin.action".into()));
    let event = AuditEvent::new(timestamp, envelope);
    PLUGIN_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(event);
}

/// Records a capability registration audit event.
fn record_register_capability_audit(
    plugin_id: &str,
    capability_id: &str,
    stage_requirement: StageRequirement,
    declared_effects: &[String],
    context: Option<&BundleContext>,
) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(PLUGIN_EVENT_REGISTER_CAPABILITY.to_string()),
    );
    metadata.insert(
        "event.domain".into(),
        Value::String(PLUGIN_DOMAIN.to_string()),
    );
    metadata.insert("plugin.id".into(), Value::String(plugin_id.to_string()));
    metadata.insert(
        "capability.id".into(),
        Value::String(capability_id.to_string()),
    );
    metadata.insert(
        "effect.capability".into(),
        Value::String(capability_id.to_string()),
    );
    metadata.insert(
        "effect.stage.required".into(),
        Value::String(stage_requirement_label(stage_requirement)),
    );
    metadata.insert(
        "effect.stage.actual".into(),
        Value::String(stage_from_requirement(stage_requirement).as_str().into()),
    );
    metadata.insert(
        "effect.required_effects".into(),
        Value::Array(
            declared_effects
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        ),
    );
    if let Some(context) = context {
        metadata.insert(
            "plugin.bundle_id".into(),
            Value::String(context.bundle_id.clone()),
        );
        metadata.insert(
            "plugin.bundle_version".into(),
            Value::String(context.bundle_version.clone()),
        );
        if let Some(bundle_hash) = context.bundle_hash.as_ref() {
            metadata.insert(
                "plugin.bundle_hash".into(),
                Value::String(bundle_hash.clone()),
            );
        }
        apply_install_route_metadata(&mut metadata, Some(context.route_context()));
    }

    let envelope = AuditEnvelope::from_parts(
        metadata,
        None,
        None,
        Some("plugin.register_capability".into()),
    );
    let event = AuditEvent::new(timestamp, envelope);
    PLUGIN_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(event);
}

pub(super) fn record_registration_rollback(
    context: &BundleContext,
    plugin: Option<&str>,
    operation: &str,
    cause: &str,
) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata: JsonMap<_, _> = [
        ("event.kind", "plugin.registration.rollback"),
        ("event.domain", PLUGIN_DOMAIN),
        ("plugin.bundle_id", context.bundle_id.as_str()),
        ("plugin.bundle_version", context.bundle_version.as_str()),
        ("plugin.api_mode", context.api_mode),
        ("plugin.registration.operation", operation),
        ("plugin.registration.cause", cause),
    ]
    .into_iter()
    .map(|(key, value)| (key.into(), Value::String(value.into())))
    .collect();
    metadata.insert("plugin.registration.applied".into(), Value::Bool(false));
    if let Some(plugin) = plugin {
        metadata.insert("plugin.id".into(), Value::String(plugin.into()));
    }
    apply_install_route_metadata(&mut metadata, Some(context.route_context()));
    let envelope =
        AuditEnvelope::from_parts(metadata, None, None, Some("plugin.registration".into()));
    PLUGIN_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(AuditEvent::new(timestamp, envelope));
}

/// Records a plugin installation audit event.
fn record_install_audit(registration: &PluginRegistration, context: Option<&BundleContext>) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(PLUGIN_EVENT_INSTALL.to_string()),
    );
    metadata.insert(
        "event.domain".into(),
        Value::String(PLUGIN_DOMAIN.to_string()),
    );
    metadata.insert(
        "plugin.api_mode".into(),
        Value::String(
            context
                .map_or("manifest_only", |context| context.api_mode)
                .into(),
        ),
    );
    metadata.insert(
        "plugin.id".into(),
        Value::String(registration.plugin_id.clone()),
    );
    metadata.insert(
        "plugin.capabilities".into(),
        Value::Array(
            registration
                .capabilities
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        ),
    );
    if let Some(capability_id) = registration.capabilities.first() {
        metadata.insert(
            "effect.capability".into(),
            Value::String(capability_id.clone()),
        );
        if let Ok(descriptor) = CapabilityRegistry::registry().describe(capability_id) {
            metadata.insert(
                "effect.stage.actual".into(),
                Value::String(descriptor.stage().as_str().into()),
            );
            metadata.insert(
                "effect.stage.required".into(),
                Value::String(stage_requirement_label(StageRequirement::AtLeast(
                    descriptor.stage(),
                ))),
            );
        }
    }
    if let Some(context) = context {
        metadata.insert(
            "plugin.bundle_id".into(),
            Value::String(context.bundle_id.clone()),
        );
        metadata.insert(
            "plugin.bundle_version".into(),
            Value::String(context.bundle_version.clone()),
        );
        if let Some(bundle_hash) = context.bundle_hash.as_ref() {
            metadata.insert(
                "plugin.bundle_hash".into(),
                Value::String(bundle_hash.clone()),
            );
        }
        metadata.insert(
            "plugin.integrity.status".into(),
            Value::String(context.integrity_status_label().to_string()),
        );
        if let Some(module) = context.module_info_for(&registration.plugin_id) {
            metadata.insert(
                "plugin.module_path".into(),
                Value::String(module.module_path.to_string_lossy().to_string()),
            );
            metadata.insert(
                "plugin.module_hash".into(),
                Value::String(module.module_hash.clone()),
            );
        }
        apply_install_route_metadata(&mut metadata, Some(context.route_context()));
    }
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("plugin.install".into()));
    let event = AuditEvent::new(timestamp, envelope);
    PLUGIN_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(event);
}

/// Adds installation source context to audit metadata.
fn apply_install_route_metadata(
    metadata: &mut JsonMap<String, Value>,
    route_context: Option<&PluginInstallRouteContext>,
) {
    if let Some(context) = route_context {
        metadata.insert(
            "plugin.install.route".into(),
            Value::String(context.route_label().to_string()),
        );
        if let Some(locator) = context.locator.as_ref() {
            metadata.insert(
                "plugin.install.locator".into(),
                Value::String(locator.clone()),
            );
        }
    }
}

/// Records a capability revocation audit event.
pub(crate) fn record_revoke_audit(
    plugin_id: &str,
    capabilities: &[String],
    bundle_id: Option<&str>,
    bundle_version: Option<&str>,
    integrity_status: Option<&IntegrityStatus>,
    route_context: Option<&PluginInstallRouteContext>,
) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(PLUGIN_EVENT_REVOKE.to_string()),
    );
    metadata.insert(
        "event.domain".into(),
        Value::String(PLUGIN_DOMAIN.to_string()),
    );
    metadata.insert("plugin.id".into(), Value::String(plugin_id.to_string()));
    metadata.insert(
        "plugin.capabilities".into(),
        Value::Array(capabilities.iter().cloned().map(Value::String).collect()),
    );
    if let Some(bundle_id) = bundle_id {
        metadata.insert(
            "plugin.bundle_id".into(),
            Value::String(bundle_id.to_string()),
        );
    }
    if let Some(bundle_version) = bundle_version {
        metadata.insert(
            "plugin.bundle_version".into(),
            Value::String(bundle_version.to_string()),
        );
    }
    if let Some(integrity_status) = integrity_status {
        metadata.insert(
            "plugin.integrity.status".into(),
            Value::String(integrity_status_label(integrity_status).to_string()),
        );
    }
    apply_install_route_metadata(&mut metadata, route_context);
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("plugin.revoke".into()));
    let event = AuditEvent::new(timestamp, envelope);
    PLUGIN_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(event);
}

#[derive(Debug, Clone)]
pub(crate) struct BundleContext {
    /// Bundle ID.
    bundle_id: String,
    /// Bundle version.
    bundle_version: String,
    /// Bundle hash.
    bundle_hash: Option<String>,
    /// Bundle integrity verification result.
    integrity_status: IntegrityStatus,
    /// Module information for the bundle.
    modules: Vec<PluginModuleInfo>,
    /// Installation source context.
    route_context: PluginInstallRouteContext,
    api_mode: &'static str,
}

impl BundleContext {
    /// Builds context from bundle information.
    pub(crate) fn new(bundle: &PluginBundleManifest, integrity_status: IntegrityStatus) -> Self {
        Self::with_route_context(
            bundle,
            integrity_status,
            PluginInstallRouteContext::bundle(None),
        )
    }

    /// Builds bundle context for a specified installation source.
    pub(crate) fn with_route_context(
        bundle: &PluginBundleManifest,
        integrity_status: IntegrityStatus,
        route_context: PluginInstallRouteContext,
    ) -> Self {
        Self {
            bundle_id: bundle.bundle_id.clone(),
            bundle_version: bundle.bundle_version.clone(),
            bundle_hash: bundle.bundle_hash.clone(),
            integrity_status,
            modules: bundle.modules.clone(),
            route_context,
            api_mode: "manifest_only",
        }
    }

    #[cfg(feature = "wasm_plugin_host")]
    pub(super) fn register_enabled(mut self) -> Self {
        self.api_mode = "register_enabled";
        self
    }

    /// Converts the bundle integrity verification result to an audit label.
    fn integrity_status_label(&self) -> &str {
        integrity_status_label(&self.integrity_status)
    }

    /// Returns module information for a plugin ID.
    fn module_info_for(&self, plugin_id: &str) -> Option<&PluginModuleInfo> {
        self.modules
            .iter()
            .find(|module| module.plugin_id == plugin_id)
    }

    /// Returns the installation source context.
    pub(crate) fn route_context(&self) -> &PluginInstallRouteContext {
        &self.route_context
    }
}

#[derive(Debug, Clone)]
struct StageMismatchSnapshot {
    /// Capability ID.
    capability_id: String,
    /// Required stage.
    required: StageRequirement,
    /// Actual stage.
    actual: StageId,
    /// Required effects.
    required_effects: Vec<String>,
    /// Missing effects.
    missing_effects: Vec<String>,
    /// The detailed message.
    detail: String,
}

/// Extracts stage mismatch information from a capability error.
fn stage_mismatch_snapshot(error: &CapabilityError) -> Option<StageMismatchSnapshot> {
    match error {
        CapabilityError::StageViolation {
            capability_id,
            required,
            actual,
            message,
            ..
        } => Some(StageMismatchSnapshot {
            capability_id: capability_id.clone(),
            required: *required,
            actual: *actual,
            required_effects: Vec::new(),
            missing_effects: Vec::new(),
            detail: message.clone(),
        }),
        CapabilityError::EffectScopeMismatch {
            capability_id,
            required_stage,
            actual_stage,
            required_effects,
            missing_effects,
            message,
            ..
        } => Some(StageMismatchSnapshot {
            capability_id: capability_id.clone(),
            required: *required_stage,
            actual: *actual_stage,
            required_effects: required_effects.to_vec(),
            missing_effects: missing_effects.to_vec(),
            detail: message.clone(),
        }),
        _ => None,
    }
}

/// Converts the bundle integrity verification result to an audit label.
fn integrity_status_label(integrity_status: &IntegrityStatus) -> &'static str {
    match integrity_status {
        IntegrityStatus::Checked => "integrity_checked",
        IntegrityStatus::Skipped => "skipped",
    }
}

/// Drains the plugin audit events.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::take_plugin_audit_events;
///
/// let events = take_plugin_audit_events();
/// let _ = events;
/// ```
///
/// # Notes
///
/// - The internal audit buffer is empty after this call.
pub fn take_plugin_audit_events() -> Vec<AuditEvent> {
    PLUGIN_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .drain(..)
        .collect()
}

#[derive(Debug, Deserialize)]
struct PluginBundleFile {
    /// Bundle ID.
    bundle_id: String,
    /// Bundle version.
    bundle_version: String,
    /// Plugins in the bundle.
    plugins: Vec<PluginBundleEntry>,
    /// Optional signature information.
    signature: Option<PluginSignatureFile>,
}

#[derive(Debug, Deserialize)]
struct PluginBundleEntry {
    /// Relative path to the manifest.
    manifest_path: PathBuf,
    /// Runtime artifact definition in the current format.
    #[serde(default)]
    runtime_artifacts: Vec<PluginRuntimeArtifactFile>,
    /// Optional relative path to the executable module.
    #[serde(default)]
    module_path: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct PluginRuntimeArtifactFile {
    /// Artifact kind.
    kind: String,
    /// The target.
    target: String,
    /// Artifact path or URI.
    path_or_uri: String,
    #[serde(default)]
    abi_version: Option<String>,
    /// Optional digest.
    #[serde(default)]
    digest: Option<String>,
    /// Optional signature.
    #[serde(default)]
    signature: Option<String>,
    /// Optional capability profile.
    #[serde(default)]
    capability_profile: Option<String>,
    /// Optional stage requirement.
    #[serde(default, deserialize_with = "deserialize_bundle_stage_requirement")]
    stage_requirement: Option<StageRequirement>,
}

fn deserialize_bundle_stage_requirement<'de, D>(
    deserializer: D,
) -> Result<Option<StageRequirement>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    if !matches!(
        value.split_once(':'),
        Some(("exact" | "at_least", "experimental" | "beta" | "stable"))
    ) {
        return Err(serde::de::Error::custom("invalid bundle stage_requirement"));
    }
    value.parse().map(Some).map_err(serde::de::Error::custom)
}

#[derive(Debug, Deserialize)]
struct PluginSignatureFile {
    /// Signature algorithm.
    algorithm: Option<String>,
    /// envelope schema version.
    version: Option<String>,
    /// trusted key ID.
    key_id: Option<String>,
    /// Ed25519 signature hex.
    signature: Option<String>,
    /// envelope expiry.
    expires_at: Option<String>,
    /// Certificate information.
    certificate: Option<String>,
    /// Signed subject.
    issued_to: Option<String>,
    /// Expiration time.
    valid_until: Option<String>,
    /// Bundle hash.
    bundle_hash: Option<String>,
}

/// Builds plugin information from a bundle file.
fn load_bundle_from_path(
    path: impl AsRef<Path>,
) -> Result<(PluginBundleManifest, BundleRuntimeArtifacts), PluginLoadError> {
    let bundle_path = path.as_ref();
    let body = fs::read_to_string(bundle_path).map_err(|err| PluginLoadError::BundleLoad {
        message: err.to_string(),
    })?;
    let bundle_file: PluginBundleFile =
        serde_json::from_str(&body).map_err(|err| PluginLoadError::BundleLoad {
            message: err.to_string(),
        })?;
    let base_dir = bundle_path.parent().unwrap_or_else(|| Path::new("."));
    let mut manifests = Vec::new();
    let mut plugin_capability_classes = Vec::new();
    let mut digest_sources = Vec::new();
    let mut seen_paths = BTreeSet::new();
    let mut manifest_paths = Vec::new();
    let mut modules = Vec::new();
    let mut bundle_artifacts = BTreeMap::new();

    for entry in &bundle_file.plugins {
        if entry.module_path.is_some() {
            return Err(PluginLoadError::BundleLoad {
                message: "bundle module_path is retired; use runtime_artifacts".into(),
            });
        }
        let normalized_artifacts = normalize_bundle_runtime_artifacts(entry);
        let manifest_relative = normalize_bundle_relative_path(&entry.manifest_path)?;
        register_canonical_bundle_path(&mut seen_paths, &manifest_relative)?;
        let manifest_path = base_dir.join(&manifest_relative);
        manifest_paths.push(PathBuf::from(&manifest_relative));
        let manifest_bytes =
            fs::read(&manifest_path).map_err(|err| PluginLoadError::BundleLoad {
                message: err.to_string(),
            })?;
        let manifest_text =
            std::str::from_utf8(&manifest_bytes).map_err(|err| PluginLoadError::BundleLoad {
                message: format!("manifest is not UTF-8: {manifest_relative}: {err}"),
            })?;
        let manifest = decode_manifest(manifest_text, &manifest_path).map_err(|diagnostic| {
            PluginLoadError::BundleLoad {
                message: diagnostic.message,
            }
        })?;
        let legacy_format = bundle_entry_uses_legacy_module_path(entry);
        let selected_wasm = select_compatible_runtime_artifact(&normalized_artifacts);
        plugin_capability_classes.push(resolve_bundle_entry_capability_class(
            entry,
            &manifest,
            selected_wasm,
        )?);
        let mut verified_artifacts = Vec::with_capacity(normalized_artifacts.len());
        for (index, artifact) in normalized_artifacts.iter().enumerate() {
            if !artifact.kind.eq_ignore_ascii_case("wasm")
                && !artifact.kind.eq_ignore_ascii_case("native")
            {
                return Err(PluginLoadError::BundleLoad {
                    message: format!("unsupported runtime artifact kind: {}", artifact.kind),
                });
            }
            let relative = normalize_bundle_relative_path(Path::new(&artifact.path_or_uri))?;
            register_canonical_bundle_path(&mut seen_paths, &relative)?;
            let resolved_path = base_dir.join(&relative);
            let bytes = fs::read(&resolved_path).map_err(|error| PluginLoadError::BundleLoad {
                message: format!("{}: {error}", resolved_path.display()),
            })?;
            let hash = compute_module_hash(&bytes);
            verify_runtime_artifact_digest(artifact.digest.as_deref(), &hash)?;
            digest_sources.push((
                format!(
                    "artifact\0{}\0{}\0{relative}",
                    artifact.kind, artifact.target
                ),
                bytes,
            ));
            if let Some(abi_version) = &artifact.abi_version {
                digest_sources.push((
                    format!("artifact-abi\0{relative}"),
                    abi_version.as_bytes().to_vec(),
                ));
            }
            if normalized_artifacts.len() > 1
                || (artifact.kind == "native"
                    && manifest.plugin.abi_version.as_deref()
                        == Some(reml_contracts::native_plugin::ABI_VERSION))
            {
                let contract = serde_json::to_vec(&(
                    index,
                    artifact.capability_profile.as_deref(),
                    artifact.stage_requirement,
                ))
                .expect("成果物の序数・プロファイル・成熟度はJSONで表現できる");
                digest_sources.push((
                    format!("artifact-contract\0{manifest_relative}\0{relative}"),
                    contract,
                ));
            }
            let mut resolved_artifact = artifact.clone();
            resolved_artifact.path_or_uri = resolved_path.to_string_lossy().into_owned();
            resolved_artifact.digest = Some(hash.clone());
            verified_artifacts.push(resolved_artifact);
            if selected_wasm.is_some_and(|selected| std::ptr::eq(selected, artifact)) {
                modules.push(PluginModuleInfo {
                    plugin_id: manifest.project.name.0.clone(),
                    module_path: resolved_path,
                    module_hash: hash,
                    expected_digest: artifact.digest.clone(),
                    legacy_format,
                });
            }
        }
        bundle_artifacts.insert(manifest.project.name.0.clone(), verified_artifacts);
        manifests.push(manifest);
        digest_sources.push((format!("manifest\0{manifest_relative}"), manifest_bytes));
    }

    let bundle_hash = Some(compute_bundle_hash(
        &bundle_file.bundle_id,
        &bundle_file.bundle_version,
        &digest_sources,
    ));

    let signature = bundle_file.signature.map(|sig| PluginSignature {
        algorithm: parse_signature_algorithm(sig.algorithm),
        envelope_version: sig.version,
        key_id: sig.key_id,
        signature_bytes: sig.signature,
        expires_at: sig.expires_at,
        certificate: sig.certificate,
        issued_to: sig.issued_to,
        valid_until: sig.valid_until,
        bundle_hash: sig.bundle_hash,
    });

    let manifest = PluginBundleManifest {
        bundle_id: bundle_file.bundle_id,
        bundle_version: bundle_file.bundle_version,
        plugins: manifests,
        plugin_capability_classes,
        signature,
        bundle_hash,
        modules,
        manifest_paths,
    };
    Ok((manifest, bundle_artifacts))
}

/// Normalizes `runtime_artifacts[]` and legacy `module_path` input.
fn normalize_bundle_runtime_artifacts(entry: &PluginBundleEntry) -> Vec<PluginRuntimeArtifact> {
    if !entry.runtime_artifacts.is_empty() {
        return entry
            .runtime_artifacts
            .iter()
            .map(|artifact| PluginRuntimeArtifact {
                kind: artifact.kind.clone(),
                target: artifact.target.clone(),
                path_or_uri: artifact.path_or_uri.clone(),
                abi_version: artifact.abi_version.clone(),
                digest: artifact.digest.clone(),
                signature: artifact.signature.clone(),
                capability_profile: artifact.capability_profile.clone(),
                stage_requirement: artifact.stage_requirement,
            })
            .collect();
    }

    entry
        .module_path
        .as_ref()
        .map(|path| PluginRuntimeArtifact {
            kind: "wasm".to_string(),
            target: "native".to_string(),
            path_or_uri: path.to_string_lossy().to_string(),
            abi_version: None,
            digest: None,
            signature: None,
            capability_profile: None,
            stage_requirement: None,
        })
        .into_iter()
        .collect()
}

/// Selects a Wasm-loader-compatible artifact from normalized `runtime_artifacts[]`.
fn select_compatible_runtime_artifact(
    artifacts: &[PluginRuntimeArtifact],
) -> Option<&PluginRuntimeArtifact> {
    artifacts
        .iter()
        .find(|artifact| is_supported_plugin_wasm(artifact))
}

pub(super) fn is_supported_plugin_wasm(artifact: &PluginRuntimeArtifact) -> bool {
    artifact.kind.eq_ignore_ascii_case("wasm")
        && matches!(
            artifact.target.as_str(),
            "native" | "wasm32-unknown-unknown"
        )
        && artifact
            .abi_version
            .as_deref()
            .is_none_or(|abi| abi == "reml.bytes.v1")
        && !artifact.path_or_uri.contains("://")
}

/// Checks the expected digest (`sha256:<hex>`) against the computed hash.
fn verify_runtime_artifact_digest(
    expected_digest: Option<&str>,
    actual_hash: &str,
) -> Result<(), PluginLoadError> {
    let Some(expected) = expected_digest else {
        return Ok(());
    };

    if !expected.starts_with("sha256:") {
        return Err(PluginLoadError::IntegrityInvalid {
            reason: format!("unsupported digest algorithm: {expected}"),
        });
    }
    if expected != actual_hash {
        return Err(PluginLoadError::IntegrityInvalid {
            reason: format!("artifact digest mismatch: expected={expected}, actual={actual_hash}"),
        });
    }
    Ok(())
}

/// Checks whether the bundle entry uses legacy `module_path` input.
fn bundle_entry_uses_legacy_module_path(entry: &PluginBundleEntry) -> bool {
    entry.runtime_artifacts.is_empty() && entry.module_path.is_some()
}

/// Converts the signature algorithm string to an enum.
fn parse_signature_algorithm(value: Option<String>) -> SignatureAlgorithm {
    match value.as_deref() {
        Some("digest-only-v1") => SignatureAlgorithm::DigestOnlyV1,
        Some("ed25519") => SignatureAlgorithm::Ed25519,
        Some(other) => SignatureAlgorithm::Unknown(other.to_string()),
        None => SignatureAlgorithm::Unknown("unknown".to_string()),
    }
}

fn parse_plugin_timestamp(
    value: &str,
    error_code: &str,
) -> Result<OffsetDateTime, PluginLoadError> {
    OffsetDateTime::parse(value, &Rfc3339).map_err(|_| PluginLoadError::SignatureInvalid {
        reason: format!("{error_code}: {value}"),
    })
}

fn decode_hex_array<const N: usize>(value: &str) -> Result<[u8; N], ()> {
    if value.len() != N * 2 {
        return Err(());
    }
    let bytes = value.as_bytes();
    let mut decoded = [0_u8; N];
    for (index, output) in decoded.iter_mut().enumerate() {
        let high = decode_hex_nibble(bytes[index * 2]).ok_or(())?;
        let low = decode_hex_nibble(bytes[index * 2 + 1]).ok_or(())?;
        *output = (high << 4) | low;
    }
    Ok(decoded)
}

fn decode_hex_nibble(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

/// Normalizes bundle-relative paths to use platform-independent `/` separators.
fn normalize_bundle_relative_path(path: &Path) -> Result<String, PluginLoadError> {
    if path.as_os_str().is_empty() || path.is_absolute() {
        return Err(PluginLoadError::BundleLoad {
            message: format!("plugin.integrity.path_invalid: {}", path.display()),
        });
    }
    let raw = path.to_string_lossy();
    if raw.contains('\\') {
        return Err(PluginLoadError::BundleLoad {
            message: format!("plugin.integrity.path_invalid: {}", path.display()),
        });
    }
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(value) => parts.push(value.to_string_lossy().to_string()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(PluginLoadError::BundleLoad {
                    message: format!("plugin.integrity.path_invalid: {}", path.display()),
                });
            }
        }
    }
    if parts.is_empty() {
        return Err(PluginLoadError::BundleLoad {
            message: format!("plugin.integrity.path_invalid: {}", path.display()),
        });
    }
    Ok(parts.join("/"))
}

/// Rejects duplicate bundle paths so lookup is unambiguous on case-insensitive file systems.
fn register_canonical_bundle_path(
    seen: &mut BTreeSet<String>,
    path: &str,
) -> Result<(), PluginLoadError> {
    let collision_key = path.to_lowercase();
    if !seen.insert(collision_key) {
        return Err(PluginLoadError::BundleLoad {
            message: format!("plugin.integrity.path_duplicate: {path}"),
        });
    }
    Ok(())
}

/// Computes a versioned canonical digest of the bundle contents independently of its location.
fn compute_bundle_hash(
    bundle_id: &str,
    bundle_version: &str,
    sources: &[(String, Vec<u8>)],
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"reml.plugin.bundle-digest.v1\0");
    update_digest_field(&mut hasher, bundle_id.as_bytes());
    update_digest_field(&mut hasher, bundle_version.as_bytes());
    let mut ordered = sources.iter().collect::<Vec<_>>();
    ordered.sort_by(|left, right| left.0.cmp(&right.0));
    for (identity, bytes) in ordered {
        update_digest_field(&mut hasher, identity.as_bytes());
        update_digest_field(&mut hasher, bytes);
    }
    let digest = hasher.finalize();
    format!("sha256:{}", bytes_to_hex(digest.as_slice()))
}

fn update_digest_field(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

/// Computes the hash of the module bytes.
fn compute_module_hash(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    format!("sha256:{}", bytes_to_hex(digest.as_slice()))
}

/// Encodes bytes as a lowercase hexadecimal string.
fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for value in bytes {
        out.push(hex_nibble(value >> 4));
        out.push(hex_nibble(value & 0x0f));
    }
    out
}

/// Converts a 4-bit value into a hexadecimal character.
fn hex_nibble(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        10..=15 => (b'a' + (value - 10)) as char,
        _ => '0',
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_install_route_metadata, evaluate_sandbox, is_permissive_exception_expired,
        normalize_bundle_runtime_artifacts, normalize_sandbox_constraint, PluginBundleEntry,
        PluginError, PluginFailureClass, PluginInstallRoute, PluginInstallRouteContext,
        PluginLoadError, PluginSandboxOverrides, SandboxRejectReason, VerificationPolicy,
        PLUGIN_AUDIT_EVENT_PHASES, PLUGIN_AUDIT_EVENT_RESOLVE,
    };
    use crate::{
        capability::{PluginCapabilityClass, PluginSandboxProfile},
        config::manifest::{
            CapabilityId, Manifest, PackageName, ProjectKind, ProjectSection, RunCapabilityEntry,
            RunSection, RunTargetSection, SemanticVersion,
        },
        runtime::plugin_bridge::{PluginSandboxFileAccess, PluginSandboxNetworkAccess},
        runtime::plugin_contract::PluginVerificationPolicyContract,
        stage::{StageId, StageRequirement},
    };
    use serde_json::{json, Map as JsonMap, Value};
    use std::collections::BTreeSet;
    use time::{format_description::well_known::Rfc3339, OffsetDateTime};

    #[test]
    fn native_resources_keep_builtin_capability_registration() {
        let loader = super::PluginLoader::new();
        for (plugin, capability) in [("core.process", "process"), ("core.memory", "memory")] {
            let manifest = Manifest::parse_toml(&format!(
                r#"
[project]
name = "{plugin}"
version = "0.1.0"
kind = "plugin"

[plugin]
abi_version = "reml.native.v1"

[run.target]
capabilities = [{{ id = "{capability}", stage = "stable", declared_effects = ["native"] }}]
"#
            ))
            .unwrap();
            let builtin = loader.registry.describe(capability).ok();
            let registered = loader.register_manifest(&manifest).unwrap();
            assert_eq!(registered.plugin_id, plugin);
            assert!(registered.capabilities.is_empty());
            assert_eq!(loader.registry.describe(capability).ok(), builtin);
        }
    }

    #[test]
    fn failure_category_maps_signature_missing_to_integrity() {
        let error = PluginError::Load(PluginLoadError::SignatureMissing);
        assert_eq!(
            PluginFailureClass::from_plugin_error(&error),
            PluginFailureClass::IntegrityFailure
        );
    }

    #[test]
    fn failure_category_maps_not_loaded_to_compatibility() {
        let error = PluginError::NotLoaded {
            plugin_id: "example.plugin".to_string(),
        };
        assert_eq!(
            PluginFailureClass::from_plugin_error(&error),
            PluginFailureClass::CompatibilityFailure
        );
    }

    #[test]
    fn failure_category_maps_bridge_to_runtime() {
        let error = PluginError::Bridge {
            message: "bridge failure".to_string(),
        };
        assert_eq!(
            PluginFailureClass::from_plugin_error(&error),
            PluginFailureClass::RuntimeFailure
        );
    }

    #[test]
    fn failure_category_maps_policy_violation_to_policy() {
        let error = PluginError::PolicyViolation {
            message: "missing permissive audit fields".to_string(),
        };
        assert_eq!(
            PluginFailureClass::from_plugin_error(&error),
            PluginFailureClass::PolicyViolation
        );
    }

    #[test]
    fn plugin_audit_event_phases_define_six_distinct_stages() {
        assert_eq!(PLUGIN_AUDIT_EVENT_PHASES.len(), 6);
        assert_eq!(PLUGIN_AUDIT_EVENT_PHASES[0], PLUGIN_AUDIT_EVENT_RESOLVE);

        let unique = PLUGIN_AUDIT_EVENT_PHASES
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        assert_eq!(unique.len(), 6);
    }

    #[test]
    fn install_route_context_can_be_written_to_audit_metadata() {
        let route = PluginInstallRouteContext::registry(Some("reml:pkg/demo@1.0.0".to_string()));
        assert_eq!(route.route, PluginInstallRoute::Registry);
        assert_eq!(route.route_label(), "registry");

        let mut metadata = JsonMap::new();
        apply_install_route_metadata(&mut metadata, Some(&route));
        assert_eq!(
            metadata.get("plugin.install.route"),
            Some(&Value::String("registry".to_string()))
        );
        assert_eq!(
            metadata.get("plugin.install.locator"),
            Some(&Value::String("reml:pkg/demo@1.0.0".to_string()))
        );
    }

    #[test]
    fn module_path_is_normalized_into_runtime_artifact() {
        let entry = PluginBundleEntry {
            manifest_path: "reml.toml".into(),
            runtime_artifacts: Vec::new(),
            module_path: Some("plugins/sample.wasm".into()),
        };

        let artifacts = normalize_bundle_runtime_artifacts(&entry);
        assert_eq!(artifacts.len(), 1);
        assert_eq!(artifacts[0].kind, "wasm");
        assert_eq!(artifacts[0].path_or_uri, "plugins/sample.wasm");
    }

    #[test]
    fn bundle_entry_deserializes_runtime_artifacts_fields() {
        let entry: PluginBundleEntry = serde_json::from_value(json!({
            "manifest_path": "plugin/reml.toml",
            "runtime_artifacts": [
                {
                    "kind": "wasm",
                    "target": "wasm32-wasip2",
                    "path_or_uri": "plugin/plugin.wasm",
                    "digest": "sha256:deadbeef",
                    "signature": "sig:abc123",
                    "capability_profile": "balanced",
                    "stage_requirement": "exact:stable"
                }
            ]
        }))
        .expect("bundle entry should deserialize");

        assert_eq!(entry.runtime_artifacts.len(), 1);
        let artifact = &entry.runtime_artifacts[0];
        assert_eq!(artifact.kind, "wasm");
        assert_eq!(artifact.target, "wasm32-wasip2");
        assert_eq!(artifact.path_or_uri, "plugin/plugin.wasm");
        assert_eq!(artifact.digest.as_deref(), Some("sha256:deadbeef"));
        assert_eq!(artifact.signature.as_deref(), Some("sig:abc123"));
        assert_eq!(artifact.capability_profile.as_deref(), Some("balanced"));
        assert_eq!(
            artifact.stage_requirement,
            Some(StageRequirement::Exact(StageId::Stable))
        );
    }

    #[test]
    fn verification_policy_can_convert_to_sandbox_profile() {
        assert_eq!(
            VerificationPolicy::Strict.sandbox_profile(),
            PluginSandboxProfile::Strict
        );
        assert_eq!(
            VerificationPolicy::Permissive.sandbox_profile(),
            PluginSandboxProfile::Permissive
        );
    }

    #[test]
    fn sandbox_profile_resolution_defaults_to_balanced() {
        assert_eq!(
            VerificationPolicy::resolve_sandbox_profile(None),
            PluginSandboxProfile::Balanced
        );
        assert_eq!(
            VerificationPolicy::resolve_sandbox_profile(Some(
                PluginVerificationPolicyContract::Strict
            )),
            PluginSandboxProfile::Strict
        );
    }

    fn test_manifest_with_effects(effects: &[&str]) -> Manifest {
        let mut manifest = Manifest::default();
        manifest.project = ProjectSection {
            name: PackageName("plugin.demo".to_string()),
            version: SemanticVersion("0.1.0".to_string()),
            kind: ProjectKind::Plugin,
            ..ProjectSection::default()
        };
        manifest.run = RunSection {
            target: RunTargetSection {
                capabilities: vec![RunCapabilityEntry {
                    id: CapabilityId("plugin.demo.audit".to_string()),
                    stage: Some("beta".to_string()),
                    declared_effects: effects.iter().map(|value| (*value).to_string()).collect(),
                    source_span: None,
                    provider: None,
                }],
            },
        };
        manifest
    }

    #[test]
    fn manifest_capability_class_defaults_to_safe() {
        let manifest = test_manifest_with_effects(&["audit"]);
        assert_eq!(
            super::resolve_manifest_capability_class(&manifest),
            PluginCapabilityClass::Safe
        );
    }

    #[test]
    fn manifest_capability_class_escalates_for_privileged_and_unsafe_effects() {
        let privileged = test_manifest_with_effects(&["security"]);
        assert_eq!(
            super::resolve_manifest_capability_class(&privileged),
            PluginCapabilityClass::Privileged
        );

        let unsafe_manifest = test_manifest_with_effects(&["unsafe"]);
        assert_eq!(
            super::resolve_manifest_capability_class(&unsafe_manifest),
            PluginCapabilityClass::Unsafe
        );
    }

    #[test]
    fn bundle_capability_profile_rejects_unknown_value() {
        let manifest = test_manifest_with_effects(&["audit"]);
        let entry = PluginBundleEntry {
            manifest_path: "reml.toml".into(),
            runtime_artifacts: vec![super::PluginRuntimeArtifactFile {
                abi_version: None,
                kind: "wasm".to_string(),
                target: "native".to_string(),
                path_or_uri: "plugins/sample.wasm".to_string(),
                digest: None,
                signature: None,
                capability_profile: Some("unknown-profile".to_string()),
                stage_requirement: None,
            }],
            module_path: None,
        };

        let error = super::resolve_bundle_entry_capability_class(&entry, &manifest, None)
            .expect_err("unknown profile should fail");
        assert!(
            matches!(error, PluginLoadError::BundleLoad { .. }),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn normalize_sandbox_constraint_fills_missing_limits_in_strict_profile() {
        let constraint = normalize_sandbox_constraint(
            PluginCapabilityClass::Safe,
            PluginSandboxProfile::Strict,
            PluginSandboxOverrides::default(),
            true,
        );
        assert_eq!(constraint.network_access, PluginSandboxNetworkAccess::None);
        assert_eq!(
            constraint.file_access,
            PluginSandboxFileAccess::ReadOnlyScoped
        );
        assert_eq!(constraint.memory_limit_mb, Some(128));
        assert_eq!(constraint.cpu_limit_millis, Some(500));
    }

    #[test]
    fn evaluate_sandbox_returns_unique_reason_for_safe_network_violation() {
        let constraint = normalize_sandbox_constraint(
            PluginCapabilityClass::Safe,
            PluginSandboxProfile::Strict,
            PluginSandboxOverrides {
                network_access: Some(PluginSandboxNetworkAccess::Full),
                ..PluginSandboxOverrides::default()
            },
            true,
        );
        let error = evaluate_sandbox("plugin.demo", constraint).expect_err("must reject");
        let PluginError::PolicyViolation { message } = error else {
            panic!("unexpected error kind");
        };
        assert!(
            message.contains(SandboxRejectReason::SafeNetworkMustBeNone.code()),
            "reason code must be stable: {message}"
        );
    }

    #[test]
    fn permissive_exception_expiration_detects_expired_timestamp() {
        let now = OffsetDateTime::parse("2026-02-12T00:00:00Z", &Rfc3339).expect("timestamp parse");
        let expired = is_permissive_exception_expired("2020-01-01T00:00:00Z", now)
            .expect("valid expires_at should parse");
        assert!(expired);
    }

    #[test]
    fn permissive_exception_expiration_rejects_invalid_format() {
        let now = OffsetDateTime::parse("2026-02-12T00:00:00Z", &Rfc3339).expect("timestamp parse");
        let error = is_permissive_exception_expired("not-rfc3339", now)
            .expect_err("invalid expires_at should fail");
        assert!(
            error.to_string().contains("RFC3339"),
            "invalid format should be reported: {error}"
        );
    }
}
