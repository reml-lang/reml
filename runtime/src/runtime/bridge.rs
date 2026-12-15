//! Records runtime bridge stages and attaches them to audit metadata.
//!
//! Keeps stage information for capabilities accessed by the runtime bridge
//! and provides helpers for adding that information to audit records.
//! Use [`RuntimeBridgeRegistry`](crate::runtime::bridge::RuntimeBridgeRegistry) to update records and
//! [`attach_bridge_stage_metadata`](crate::runtime::bridge::attach_bridge_stage_metadata) to attach them to audits.

use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::{Map as JsonMap, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;
use thiserror::Error;

use crate::capability::registry::{CapabilityError, CapabilityRegistry};
use crate::stage::{StageId, StageRequirement};

/// Record of a runtime bridge stage check.
///
/// Holds both the stage required by the capability and the actual stage.
/// The audit log uses this record to populate stage metadata.
///
/// # Examples
///
/// ```
/// use std::time::SystemTime;
/// use reml_runtime::runtime::bridge::BridgeStageRecord;
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let record = BridgeStageRecord {
///     capability: "io.fs.read".to_string(),
///     required: StageRequirement::AtLeast(StageId::Beta),
///     actual: StageId::Stable,
///     timestamp: SystemTime::now(),
///     kind: Some("wasm".to_string()),
///     engine: Some("wasmtime".to_string()),
///     bundle_hash: None,
///     module_hash: None,
/// };
/// assert_eq!(record.requirement_label(), "at_least beta");
/// ```
///
/// # Notes
///
/// - The record owns its strings and hashes.
/// - `timestamp` retains the time of recording.
/// - The record holds no mutable references and can safely be shared between threads.
#[derive(Debug, Clone, Serialize)]
pub struct BridgeStageRecord {
    /// Capability ID.
    pub capability: String,
    /// Required stage.
    pub required: StageRequirement,
    /// Actual stage.
    pub actual: StageId,
    /// Time of recording.
    pub timestamp: SystemTime,
    /// Bridge kind.
    pub kind: Option<String>,
    /// Execution engine name.
    pub engine: Option<String>,
    /// Bundle hash.
    pub bundle_hash: Option<String>,
    /// Module hash.
    pub module_hash: Option<String>,
}

impl BridgeStageRecord {
    /// Converts the stage requirement to a human-readable label.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::SystemTime;
    /// use reml_runtime::runtime::bridge::BridgeStageRecord;
    /// use reml_runtime::stage::{StageId, StageRequirement};
    ///
    /// let record = BridgeStageRecord {
    ///     capability: "io.fs.read".to_string(),
    ///     required: StageRequirement::Exact(StageId::Stable),
    ///     actual: StageId::Stable,
    ///     timestamp: SystemTime::now(),
    ///     kind: None,
    ///     engine: None,
    ///     bundle_hash: None,
    ///     module_hash: None,
    /// };
    /// assert_eq!(record.requirement_label(), "stable");
    /// ```
    pub fn requirement_label(&self) -> String {
        match self.required {
            StageRequirement::Exact(stage) => stage.as_str().into(),
            StageRequirement::AtLeast(stage) => format!("at_least {}", stage.as_str()),
        }
    }
}

/// Registry of runtime bridge stage records.
///
/// Keeps the latest record for each capability and provides
/// snapshots for audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::bridge::RuntimeBridgeRegistry;
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let registry = RuntimeBridgeRegistry::global();
/// registry.clear();
/// registry.record_stage_probe(
///     "io.fs.read",
///     StageRequirement::AtLeast(StageId::Beta),
///     StageId::Stable,
/// );
/// let record = registry
///     .latest_stage_record("io.fs.read")
///     .expect("record should exist");
/// assert_eq!(record.actual, StageId::Stable);
/// ```
///
/// # Notes
///
/// - The caller owns copies of the returned records.
/// - Copies can outlive the registry.
/// - A `Mutex` synchronizes concurrent access through shared references.
pub struct RuntimeBridgeRegistry {
    stage_records: Mutex<Vec<BridgeStageRecord>>,
    bridge_descriptors: Mutex<Vec<RuntimeBridgeDescriptor>>,
}

/// Global registry of runtime bridge stage records.
static REGISTRY: Lazy<RuntimeBridgeRegistry> = Lazy::new(|| RuntimeBridgeRegistry {
    stage_records: Mutex::new(Vec::new()),
    bridge_descriptors: Mutex::new(Vec::new()),
});
#[cfg(test)]
/// Lock that serializes runtime bridge tests.
static BRIDGE_TEST_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

impl RuntimeBridgeRegistry {
    /// Returns the global registry.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::bridge::RuntimeBridgeRegistry;
    ///
    /// let registry = RuntimeBridgeRegistry::global();
    /// let _ = registry.stage_records();
    /// ```
    pub fn global() -> &'static Self {
        &REGISTRY
    }

    /// Records a stage probe.
    ///
    /// Uses `BridgeMetadata::none()` and replaces any existing
    /// record for the same capability.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::bridge::RuntimeBridgeRegistry;
    /// use reml_runtime::stage::{StageId, StageRequirement};
    ///
    /// let registry = RuntimeBridgeRegistry::global();
    /// registry.clear();
    /// registry.record_stage_probe(
    ///     "io.fs.read",
    ///     StageRequirement::Exact(StageId::Stable),
    ///     StageId::Stable,
    /// );
    /// assert!(registry.latest_stage_record("io.fs.read").is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the input text into an owned string.
    /// - Stores the record in the registry and clones it on lookup.
    /// - A `Mutex` synchronizes access through shared references.
    pub fn record_stage_probe(
        &self,
        capability: impl Into<String>,
        requirement: StageRequirement,
        actual: StageId,
    ) {
        self.record_stage_probe_with_metadata(
            capability,
            requirement,
            actual,
            BridgeMetadata::none(),
        );
    }

    /// Records a stage probe with metadata.
    ///
    /// Replaces any existing record for the same capability.
    /// The metadata is used when populating audit logs.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::bridge::{BridgeMetadata, RuntimeBridgeRegistry};
    /// use reml_runtime::stage::{StageId, StageRequirement};
    ///
    /// let registry = RuntimeBridgeRegistry::global();
    /// registry.clear();
    /// registry.record_stage_probe_with_metadata(
    ///     "io.fs.read",
    ///     StageRequirement::AtLeast(StageId::Beta),
    ///     StageId::Stable,
    ///     BridgeMetadata::wasm(None, None),
    /// );
    /// let record = registry
    ///     .latest_stage_record("io.fs.read")
    ///     .expect("record should exist");
    /// assert_eq!(record.kind.as_deref(), Some("wasm"));
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves the supplied metadata into the record.
    /// - Stores the record in the registry and clones it on lookup.
    /// - A `Mutex` synchronizes access through shared references.
    pub fn record_stage_probe_with_metadata(
        &self,
        capability: impl Into<String>,
        requirement: StageRequirement,
        actual: StageId,
        metadata: BridgeMetadata,
    ) {
        let capability = capability.into();
        let mut records = self
            .stage_records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        records.retain(|entry| entry.capability != capability);
        records.push(BridgeStageRecord {
            capability,
            required: requirement,
            actual,
            timestamp: SystemTime::now(),
            kind: metadata.kind,
            engine: metadata.engine,
            bundle_hash: metadata.bundle_hash,
            module_hash: metadata.module_hash,
        });
    }

    /// Gets the most recently recorded stage.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::bridge::RuntimeBridgeRegistry;
    /// use reml_runtime::stage::{StageId, StageRequirement};
    ///
    /// let registry = RuntimeBridgeRegistry::global();
    /// registry.clear();
    /// registry.record_stage_probe(
    ///     "io.fs.read",
    ///     StageRequirement::Exact(StageId::Stable),
    ///     StageId::Stable,
    /// );
    /// let record = registry.latest_stage_record("io.fs.read");
    /// assert!(record.is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns a copy of the returned record.
    /// - The copy can outlive the registry.
    /// - A `Mutex` synchronizes concurrent access through shared references.
    pub fn latest_stage_record(&self, capability: &str) -> Option<BridgeStageRecord> {
        let records = self
            .stage_records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        records
            .iter()
            .rev()
            .find(|entry| entry.capability == capability)
            .cloned()
    }

    /// Returns all current records.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::bridge::RuntimeBridgeRegistry;
    ///
    /// let registry = RuntimeBridgeRegistry::global();
    /// registry.clear();
    /// let records = registry.stage_records();
    /// assert!(records.is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - Clones the records stored in the registry.
    /// - A `Mutex` synchronizes access through shared references.
    pub fn stage_records(&self) -> Vec<BridgeStageRecord> {
        self.stage_records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Clears all records.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::bridge::RuntimeBridgeRegistry;
    ///
    /// let registry = RuntimeBridgeRegistry::global();
    /// registry.clear();
    /// assert!(registry.stage_records().is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - Drops the registry's records in place.
    /// - A `Mutex` synchronizes concurrent access through shared references.
    pub fn clear(&self) {
        self.stage_records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        self.bridge_descriptors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }

    #[cfg(test)]
    /// Returns the lock used to serialize tests.
    pub(crate) fn test_lock() -> &'static Mutex<()> {
        &BRIDGE_TEST_LOCK
    }

    /// Registers a runtime bridge descriptor.
    pub fn register_bridge(
        &self,
        descriptor: RuntimeBridgeDescriptor,
    ) -> Result<(), RuntimeBridgeError> {
        if descriptor.id.is_empty() {
            return Err(RuntimeBridgeError::NotFound { id: descriptor.id });
        }
        if descriptor.reload.is_some() {
            return Err(RuntimeBridgeError::ReloadUnsupported { id: descriptor.id });
        }
        let mut descriptors = self
            .bridge_descriptors
            .lock()
            .map_err(|_| RuntimeBridgeError::RegistryUnavailable)?;
        if descriptors.iter().any(|entry| entry.id == descriptor.id) {
            return Err(RuntimeBridgeError::AlreadyRegistered {
                id: descriptor.id.clone(),
            });
        }
        descriptors.push(descriptor);
        Ok(())
    }

    /// Gets a runtime bridge descriptor.
    pub fn describe_bridge(&self, id: &str) -> Option<RuntimeBridgeDescriptor> {
        self.try_describe_bridge(id).ok().flatten()
    }

    /// Gets a runtime bridge descriptor and reports registry failures explicitly.
    pub fn try_describe_bridge(
        &self,
        id: &str,
    ) -> Result<Option<RuntimeBridgeDescriptor>, RuntimeBridgeError> {
        let descriptors = self
            .bridge_descriptors
            .lock()
            .map_err(|_| RuntimeBridgeError::RegistryUnavailable)?;
        Ok(descriptors.iter().find(|entry| entry.id == id).cloned())
    }

    /// Looks up a runtime bridge, validates its contract, and returns a handle.
    pub fn acquire_bridge(&self, id: &str) -> Result<RuntimeBridgeHandle, RuntimeBridgeError> {
        let descriptor = self
            .try_describe_bridge(id)?
            .ok_or_else(|| RuntimeBridgeError::NotFound { id: id.to_string() })?;
        let registry = CapabilityRegistry::registry();
        for capability in descriptor.required_capabilities.iter() {
            let actual = registry
                .verify_capability_stage(
                    capability,
                    descriptor.required_stage,
                    &descriptor.required_effects,
                )
                .map_err(|source| {
                    RuntimeBridgeError::capability_violation(
                        id.to_string(),
                        capability.to_string(),
                        descriptor.required_stage,
                        &source,
                    )
                })?;
            self.record_stage_probe_with_metadata(
                capability.clone(),
                descriptor.required_stage,
                actual,
                descriptor.metadata.clone(),
            );
        }
        Ok(RuntimeBridgeHandle {
            id: descriptor.id,
            stage: descriptor.stage,
            reload: None,
        })
    }
}

/// Runtime Bridge ID.
pub type RuntimeBridgeId = String;

/// Hot reload configuration reserved for a provider that supports construction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuntimeBridgeReloadSpec {
    _provider_token: (),
}

/// Hot reload handle reserved for a provider that supports construction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuntimeBridgeReloadHandle {
    _provider_token: (),
}

/// Public audit contract for a runtime bridge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct RuntimeBridgeAuditSpec {
    pub audit_domain: String,
    pub mandatory_events: BTreeSet<String>,
    pub requires_audit_effect: bool,
    pub rollout_checklist: Vec<String>,
}

/// Minimal runtime bridge descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuntimeBridgeDescriptor {
    /// Bridge identifier.
    pub id: RuntimeBridgeId,
    /// Bridge stage.
    pub stage: StageId,
    /// Capability IDs to check on lookup.
    pub required_capabilities: Vec<String>,
    /// Effects required when validating capabilities.
    pub required_effects: Vec<String>,
    /// Stage requirement used in capability validation.
    pub required_stage: StageRequirement,
    /// Supported target profiles.
    pub target_profiles: Vec<String>,
    /// Hot reload configuration. The current provider accepts only `None`.
    pub reload: Option<RuntimeBridgeReloadSpec>,
    /// Audit contract.
    pub audit: RuntimeBridgeAuditSpec,
    /// Source manifest path.
    pub manifest_path: Option<PathBuf>,
    /// Bridge metadata to copy into stage records.
    #[serde(skip)]
    pub(crate) metadata: BridgeMetadata,
}

impl RuntimeBridgeDescriptor {
    /// Creates a minimal descriptor.
    pub fn new(id: impl Into<String>, stage: StageId) -> Self {
        Self {
            id: id.into(),
            stage,
            required_capabilities: Vec::new(),
            required_effects: Vec::new(),
            required_stage: StageRequirement::AtLeast(stage),
            target_profiles: Vec::new(),
            reload: None,
            audit: RuntimeBridgeAuditSpec::default(),
            manifest_path: None,
            metadata: BridgeMetadata::none(),
        }
    }

    /// Sets capability requirements.
    pub fn with_required_capabilities(
        mut self,
        required_capabilities: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.required_capabilities = required_capabilities.into_iter().map(Into::into).collect();
        self
    }

    /// Sets effect requirements.
    pub fn with_required_effects(
        mut self,
        required_effects: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.required_effects = required_effects.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the stage requirement.
    pub fn with_required_stage(mut self, required_stage: StageRequirement) -> Self {
        self.required_stage = required_stage;
        self
    }

    /// Sets the supported target profiles.
    pub fn with_target_profiles(
        mut self,
        target_profiles: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.target_profiles = target_profiles.into_iter().map(Into::into).collect();
        self
    }

    /// Sets bridge metadata.
    pub fn with_metadata(mut self, metadata: BridgeMetadata) -> Self {
        self.metadata = metadata;
        self
    }

    /// Converts a public eight-field record into an internal descriptor without losing information.
    #[allow(clippy::too_many_arguments)]
    pub fn from_public(
        id: RuntimeBridgeId,
        stage: StageId,
        required_capabilities: BTreeSet<String>,
        required_effects: BTreeSet<String>,
        target_profiles: BTreeSet<String>,
        reload: Option<RuntimeBridgeReloadSpec>,
        audit: RuntimeBridgeAuditSpec,
        manifest_path: Option<PathBuf>,
    ) -> Self {
        Self {
            id,
            stage,
            required_capabilities: required_capabilities.into_iter().collect(),
            required_effects: required_effects.into_iter().collect(),
            required_stage: StageRequirement::AtLeast(stage),
            target_profiles: target_profiles.into_iter().collect(),
            reload,
            audit,
            manifest_path,
            metadata: BridgeMetadata::none(),
        }
    }
}

/// Result of looking up a runtime bridge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuntimeBridgeHandle {
    /// Bridge identifier.
    pub id: RuntimeBridgeId,
    /// Stage resolved on lookup.
    pub stage: StageId,
    /// Hot reload handle. The current provider always returns `None`.
    pub reload: Option<RuntimeBridgeReloadHandle>,
}

/// Normalized runtime bridge failure data used to build a public diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BridgeDiagnosticInfo {
    /// Bridge identifier.
    pub id: RuntimeBridgeId,
    /// Required stage.
    pub stage_required: Option<StageRequirement>,
    /// Actual stage.
    pub stage_actual: Option<StageId>,
    /// Required target profile.
    pub target_requested: Option<String>,
    /// Actual target profile.
    pub target_detected: Option<String>,
    /// Associated manifest path.
    pub manifest_path: Option<PathBuf>,
    /// Missing checklist items.
    pub checklist_missing: Vec<String>,
}

impl BridgeDiagnosticInfo {
    /// Creates minimal bridge diagnostic information.
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            stage_required: None,
            stage_actual: None,
            target_requested: None,
            target_detected: None,
            manifest_path: None,
            checklist_missing: Vec::new(),
        }
    }

    /// Normalizes a `RuntimeBridgeError`.
    pub fn from_error(error: &RuntimeBridgeError) -> Self {
        match error {
            RuntimeBridgeError::RegistryUnavailable => Self::new("runtime.bridge.registry"),
            RuntimeBridgeError::AlreadyRegistered { id } | RuntimeBridgeError::NotFound { id } => {
                Self::new(id.clone())
            }
            RuntimeBridgeError::CapabilityViolation {
                id,
                required_stage,
                actual_stage,
                ..
            } => Self {
                id: id.clone(),
                stage_required: Some(*required_stage),
                stage_actual: *actual_stage,
                target_requested: None,
                target_detected: None,
                manifest_path: None,
                checklist_missing: Vec::new(),
            },
            RuntimeBridgeError::TargetMismatch {
                id,
                expected,
                actual,
            } => Self::new(id.clone())
                .with_target_profiles(Some(expected.clone()), Some(actual.clone())),
            RuntimeBridgeError::StageViolation {
                id,
                required,
                actual,
            } => Self {
                id: id.clone(),
                stage_required: Some(*required),
                stage_actual: Some(*actual),
                target_requested: None,
                target_detected: None,
                manifest_path: None,
                checklist_missing: Vec::new(),
            },
            RuntimeBridgeError::ReloadUnsupported { id }
            | RuntimeBridgeError::ReloadFailure { id, .. } => Self::new(id.clone()),
        }
    }

    /// Adds target profile information.
    pub fn with_target_profiles(
        mut self,
        requested: Option<impl Into<String>>,
        detected: Option<impl Into<String>>,
    ) -> Self {
        self.target_requested = requested.map(Into::into);
        self.target_detected = detected.map(Into::into);
        self
    }

    /// Adds the manifest path.
    pub fn with_manifest_path(mut self, manifest_path: impl Into<PathBuf>) -> Self {
        self.manifest_path = Some(manifest_path.into());
        self
    }

    /// Adds missing checklist items.
    pub fn with_checklist_missing(
        mut self,
        checklist_missing: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.checklist_missing = checklist_missing.into_iter().map(Into::into).collect();
        self
    }

    /// Returns metadata for diagnostics and auditing.
    pub fn to_metadata(&self) -> JsonMap<String, Value> {
        let mut metadata = JsonMap::new();
        metadata.insert("bridge.id".into(), Value::String(self.id.clone()));
        metadata.insert(
            "bridge.status".into(),
            Value::String(self.status().to_string()),
        );
        if let Some(required) = self.stage_required {
            metadata.insert(
                "bridge.stage.required".into(),
                Value::String(requirement_label(required)),
            );
        }
        if let Some(actual) = self.stage_actual {
            metadata.insert(
                "bridge.stage.actual".into(),
                Value::String(actual.as_str().into()),
            );
        }
        if let Some(requested) = self.target_requested.as_ref() {
            metadata.insert(
                "bridge.target.requested".into(),
                Value::String(requested.clone()),
            );
        }
        if let Some(detected) = self.target_detected.as_ref() {
            metadata.insert(
                "bridge.target.detected".into(),
                Value::String(detected.clone()),
            );
        }
        if let Some(manifest_path) = self.manifest_path.as_ref() {
            metadata.insert(
                "bridge.manifest_path".into(),
                Value::String(manifest_path.display().to_string()),
            );
        }
        if !self.checklist_missing.is_empty() {
            metadata.insert(
                "bridge.checklist_missing".into(),
                Value::Array(
                    self.checklist_missing
                        .iter()
                        .cloned()
                        .map(Value::String)
                        .collect(),
                ),
            );
        }
        metadata
    }

    fn status(&self) -> &'static str {
        if !self.checklist_missing.is_empty() {
            return "checklist_missing";
        }
        if self.target_requested.is_some() || self.target_detected.is_some() {
            return "target_mismatch";
        }
        if self.stage_required.is_some() || self.stage_actual.is_some() {
            return "contract_violation";
        }
        "bridge_unavailable"
    }
}

/// Runtime bridge operation error.
#[derive(Debug, Clone, Error)]
pub enum RuntimeBridgeError {
    /// The registry's internal state could not be accessed safely.
    #[error("runtime bridge registry is unavailable")]
    RegistryUnavailable,
    /// A bridge with the same ID is already registered.
    #[error("runtime bridge '{id}' is already registered")]
    AlreadyRegistered { id: RuntimeBridgeId },
    /// No bridge exists for the requested ID.
    #[error("runtime bridge '{id}' is not registered")]
    NotFound { id: RuntimeBridgeId },
    /// Capability contract validation failed.
    #[error(
        "runtime bridge '{id}' capability '{capability}' violates stage requirement {required_stage}: {detail} ({source_code})"
    )]
    CapabilityViolation {
        id: RuntimeBridgeId,
        capability: String,
        required_stage: StageRequirement,
        actual_stage: Option<StageId>,
        source_code: &'static str,
        detail: String,
    },
    /// The target profile did not match.
    #[error("runtime bridge '{id}' target mismatch: expected {expected}, actual {actual}")]
    TargetMismatch {
        id: RuntimeBridgeId,
        expected: String,
        actual: String,
    },
    /// The bridge's own stage requirement was violated.
    #[error("runtime bridge '{id}' stage mismatch: required {required}, actual {actual}")]
    StageViolation {
        id: RuntimeBridgeId,
        required: StageRequirement,
        actual: StageId,
    },
    /// The current provider has no hot reload support.
    #[error("runtime bridge '{id}' does not support reload")]
    ReloadUnsupported { id: RuntimeBridgeId },
    /// Hot reload failed.
    #[error("runtime bridge '{id}' reload failed: {message:?}")]
    ReloadFailure {
        id: RuntimeBridgeId,
        message: Option<String>,
    },
}

impl RuntimeBridgeError {
    /// Builds a bridge error from a capability validation failure.
    fn capability_violation(
        id: RuntimeBridgeId,
        capability: String,
        required_stage: StageRequirement,
        source: &CapabilityError,
    ) -> Self {
        RuntimeBridgeError::CapabilityViolation {
            id,
            capability,
            required_stage,
            actual_stage: source.actual_stage(),
            source_code: source.code(),
            detail: source.detail().to_string(),
        }
    }

    /// Normalizes the bridge information for a public diagnostic.
    pub fn diagnostic_info(&self) -> BridgeDiagnosticInfo {
        BridgeDiagnosticInfo::from_error(self)
    }
}

/// Returns the global runtime bridge registry.
pub fn runtime_bridge_registry() -> &'static RuntimeBridgeRegistry {
    RuntimeBridgeRegistry::global()
}

/// Registers a runtime bridge descriptor.
pub fn register_bridge(descriptor: RuntimeBridgeDescriptor) -> Result<(), RuntimeBridgeError> {
    runtime_bridge_registry().register_bridge(descriptor)
}

/// Gets a runtime bridge descriptor.
pub fn describe_bridge(id: &str) -> Option<RuntimeBridgeDescriptor> {
    runtime_bridge_registry().describe_bridge(id)
}

/// Looks up a runtime bridge and returns a contract-validated handle.
pub fn acquire_bridge(id: &str) -> Result<RuntimeBridgeHandle, RuntimeBridgeError> {
    runtime_bridge_registry().acquire_bridge(id)
}

/// Attaches a runtime bridge stage record to audit metadata.
///
/// Updates metadata only if a record exists for the capability
/// and the metadata does not already contain `bridge.stage.required`.
///
/// # Examples
///
/// ```
/// use serde_json::{Map as JsonMap, Value};
/// use reml_runtime::runtime::bridge::{
///     attach_bridge_stage_metadata, BridgeMetadata, RuntimeBridgeRegistry,
/// };
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let registry = RuntimeBridgeRegistry::global();
/// registry.clear();
/// registry.record_stage_probe_with_metadata(
///     "io.fs.read",
///     StageRequirement::Exact(StageId::Stable),
///     StageId::Stable,
///     BridgeMetadata::none(),
/// );
///
/// let mut metadata = JsonMap::new();
/// attach_bridge_stage_metadata("bridge-1", "io.fs.read", &mut metadata);
/// assert_eq!(
///     metadata.get("bridge.stage.required"),
///     Some(&Value::String("stable".to_string()))
/// );
/// ```
///
/// # Notes
///
/// - Updates `metadata` through a mutable borrow.
/// - Clones the record, so its lifetime is independent of the caller's borrow.
/// - A `Mutex` synchronizes access through shared references.
pub fn attach_bridge_stage_metadata(
    bridge_id: &str,
    capability: &str,
    metadata: &mut JsonMap<String, Value>,
) {
    let snapshot = RuntimeBridgeRegistry::global().latest_stage_record(capability);
    let Some(snapshot) = snapshot else {
        return;
    };

    if metadata.contains_key("bridge.stage.required") {
        return;
    }

    metadata.insert("bridge.id".into(), Value::String(bridge_id.to_string()));
    metadata.insert(
        "bridge.capability".into(),
        Value::String(capability.to_string()),
    );
    metadata.insert(
        "bridge.stage.required".into(),
        Value::String(requirement_label(snapshot.required)),
    );
    metadata.insert(
        "bridge.stage.actual".into(),
        Value::String(snapshot.actual.as_str().into()),
    );
    if let Some(kind) = snapshot.kind.as_ref() {
        metadata.insert("bridge.kind".into(), Value::String(kind.to_string()));
    }
    if let Some(engine) = snapshot.engine.as_ref() {
        metadata.insert("bridge.engine".into(), Value::String(engine.to_string()));
    }
    if let Some(bundle_hash) = snapshot.bundle_hash.as_ref() {
        metadata.insert(
            "bridge.bundle_hash".into(),
            Value::String(bundle_hash.to_string()),
        );
    }
    if let Some(module_hash) = snapshot.module_hash.as_ref() {
        metadata.insert(
            "bridge.module_hash".into(),
            Value::String(module_hash.to_string()),
        );
    }
}

/// Supplemental metadata from a runtime bridge.
///
/// Holds the bridge kind, hashes, and other details associated with a stage record
/// for use in audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::bridge::BridgeMetadata;
///
/// let metadata = BridgeMetadata::wasm(None, None);
/// assert_eq!(metadata.kind.as_deref(), Some("wasm"));
/// ```
///
/// # Notes
///
/// - Construction takes ownership of the caller's strings.
/// - The metadata holds no mutable references and can safely be shared between threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BridgeMetadata {
    /// Bridge kind.
    pub kind: Option<String>,
    /// Execution engine name.
    pub engine: Option<String>,
    /// Bundle hash.
    pub bundle_hash: Option<String>,
    /// Module hash.
    pub module_hash: Option<String>,
}

impl BridgeMetadata {
    /// Creates empty metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::bridge::BridgeMetadata;
    ///
    /// let metadata = BridgeMetadata::none();
    /// assert!(metadata.kind.is_none());
    /// ```
    pub fn none() -> Self {
        Self {
            kind: None,
            engine: None,
            bundle_hash: None,
            module_hash: None,
        }
    }

    /// Builds metadata for the Wasm execution bridge.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::runtime::bridge::BridgeMetadata;
    ///
    /// let metadata = BridgeMetadata::wasm(Some("bundle".to_string()), None);
    /// assert_eq!(metadata.engine.as_deref(), Some("wasmtime"));
    /// ```
    pub fn wasm(bundle_hash: Option<String>, module_hash: Option<String>) -> Self {
        Self {
            kind: Some("wasm".to_string()),
            engine: Some("wasmtime".to_string()),
            bundle_hash,
            module_hash,
        }
    }
}

/// Converts the stage requirement to a human-readable label.
fn requirement_label(requirement: StageRequirement) -> String {
    match requirement {
        StageRequirement::Exact(stage) => stage.as_str().into(),
        StageRequirement::AtLeast(stage) => format!("at_least {}", stage.as_str()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_and_query_stage_probe() {
        let _guard = RuntimeBridgeRegistry::test_lock().lock().unwrap();
        let registry = RuntimeBridgeRegistry::global();
        registry.clear();
        registry.record_stage_probe(
            "io.fs.bridge_query",
            StageRequirement::AtLeast(StageId::Beta),
            StageId::Stable,
        );
        let record = registry
            .latest_stage_record("io.fs.bridge_query")
            .expect("stage record must exist");
        assert_eq!(record.capability, "io.fs.bridge_query");
        assert_eq!(record.actual, StageId::Stable);
        assert_eq!(
            record.requirement_label(),
            "at_least beta",
            "requirement label should be human readable"
        );
        assert!(
            registry.latest_stage_record("missing").is_none(),
            "unrecorded capability should return None"
        );
    }

    #[test]
    fn stage_records_replace_duplicates() {
        let _guard = RuntimeBridgeRegistry::test_lock().lock().unwrap();
        let registry = RuntimeBridgeRegistry::global();
        registry.clear();
        registry.record_stage_probe(
            "io.fs.bridge_replace",
            StageRequirement::Exact(StageId::Stable),
            StageId::Stable,
        );
        registry.record_stage_probe(
            "io.fs.bridge_replace",
            StageRequirement::AtLeast(StageId::Beta),
            StageId::Stable,
        );
        let records = registry.stage_records();
        assert_eq!(
            records.len(),
            1,
            "duplicate capabilities should be replaced"
        );
        assert_eq!(records[0].capability, "io.fs.bridge_replace");
        assert_eq!(
            records[0].requirement_label(),
            "at_least beta",
            "latest requirement should be stored"
        );
    }

    #[test]
    fn register_bridge_rejects_duplicate_id() {
        let _guard = RuntimeBridgeRegistry::test_lock().lock().unwrap();
        let registry = RuntimeBridgeRegistry::global();
        registry.clear();
        let descriptor = RuntimeBridgeDescriptor::new("bridge.duplicate", StageId::Beta);
        registry
            .register_bridge(descriptor.clone())
            .expect("first registration should succeed");
        let error = registry
            .register_bridge(descriptor)
            .expect_err("duplicate registration should fail");
        assert!(
            matches!(error, RuntimeBridgeError::AlreadyRegistered { id } if id == "bridge.duplicate")
        );
    }

    #[test]
    fn acquire_bridge_validates_required_capability_stage() {
        let _guard = RuntimeBridgeRegistry::test_lock().lock().unwrap();
        let registry = RuntimeBridgeRegistry::global();
        registry.clear();
        registry
            .register_bridge(
                RuntimeBridgeDescriptor::new("bridge.stage-check", StageId::Stable)
                    .with_required_capabilities(["time.timezone.lookup"])
                    .with_required_effects(["time"])
                    .with_required_stage(StageRequirement::AtLeast(StageId::Stable)),
            )
            .expect("bridge registration should succeed");
        let error = registry
            .acquire_bridge("bridge.stage-check")
            .expect_err("beta capability must fail stable requirement");
        match error {
            RuntimeBridgeError::CapabilityViolation {
                id,
                capability,
                required_stage,
                actual_stage,
                ..
            } => {
                assert_eq!(id, "bridge.stage-check");
                assert_eq!(capability, "time.timezone.lookup");
                assert_eq!(required_stage, StageRequirement::AtLeast(StageId::Stable));
                assert_eq!(actual_stage, Some(StageId::Beta));
            }
            other => panic!("unexpected error variant: {other}"),
        }
    }

    #[test]
    fn acquire_bridge_success_records_stage_and_attaches_bridge_metadata() {
        let _guard = RuntimeBridgeRegistry::test_lock().lock().unwrap();
        let registry = RuntimeBridgeRegistry::global();
        registry.clear();
        registry
            .register_bridge(
                RuntimeBridgeDescriptor::new("bridge.audit-ok", StageId::Stable)
                    .with_required_capabilities(["runtime.async"])
                    .with_required_effects(["runtime"])
                    .with_required_stage(StageRequirement::AtLeast(StageId::Stable))
                    .with_metadata(BridgeMetadata::wasm(
                        Some("bundle-123".to_string()),
                        Some("module-xyz".to_string()),
                    )),
            )
            .expect("bridge registration should succeed");
        let handle = registry
            .acquire_bridge("bridge.audit-ok")
            .expect("runtime.async should satisfy stable requirement");
        assert_eq!(handle.id, "bridge.audit-ok");
        assert_eq!(handle.stage, StageId::Stable);

        let record = registry
            .latest_stage_record("runtime.async")
            .expect("acquire should record stage probe");
        assert_eq!(record.required, StageRequirement::AtLeast(StageId::Stable));
        assert_eq!(record.actual, StageId::Stable);

        let mut metadata = JsonMap::new();
        attach_bridge_stage_metadata(&handle.id, "runtime.async", &mut metadata);
        assert_eq!(
            metadata
                .get("bridge.stage.required")
                .and_then(Value::as_str),
            Some("at_least stable")
        );
        assert_eq!(
            metadata.get("bridge.stage.actual").and_then(Value::as_str),
            Some("stable")
        );
        assert_eq!(
            metadata.get("bridge.id").and_then(Value::as_str),
            Some("bridge.audit-ok")
        );
        assert_eq!(
            metadata.get("bridge.bundle_hash").and_then(Value::as_str),
            Some("bundle-123")
        );
    }

    #[test]
    fn capability_violation_maps_to_bridge_diagnostic_info() {
        let error = RuntimeBridgeError::CapabilityViolation {
            id: "bridge.contract".to_string(),
            capability: "runtime.async".to_string(),
            required_stage: StageRequirement::AtLeast(StageId::Stable),
            actual_stage: Some(StageId::Beta),
            source_code: "effects.contract.stage_mismatch",
            detail: "runtime.async is beta".to_string(),
        };

        let info = error.diagnostic_info();
        assert_eq!(info.id, "bridge.contract");
        assert_eq!(
            info.stage_required,
            Some(StageRequirement::AtLeast(StageId::Stable))
        );
        assert_eq!(info.stage_actual, Some(StageId::Beta));
        assert!(info.target_requested.is_none());
        assert!(info.checklist_missing.is_empty());
    }

    #[test]
    fn bridge_diagnostic_info_emits_runtime_metadata() {
        let info = BridgeDiagnosticInfo::new("bridge.target")
            .with_target_profiles(Some("wasm32-wasip2"), Some("native"))
            .with_manifest_path("fixtures/bridge.toml")
            .with_checklist_missing(["audit.event.install", "bridge.diff"]);
        let metadata = info.to_metadata();

        assert_eq!(
            metadata.get("bridge.status").and_then(Value::as_str),
            Some("checklist_missing")
        );
        assert_eq!(
            metadata
                .get("bridge.target.requested")
                .and_then(Value::as_str),
            Some("wasm32-wasip2")
        );
        assert_eq!(
            metadata
                .get("bridge.target.detected")
                .and_then(Value::as_str),
            Some("native")
        );
        assert_eq!(
            metadata.get("bridge.manifest_path").and_then(Value::as_str),
            Some("fixtures/bridge.toml")
        );
        assert_eq!(
            metadata
                .get("bridge.checklist_missing")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(2)
        );
    }
}
