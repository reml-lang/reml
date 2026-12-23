//! Registry for runtime FFI capability validation and bridge signals.
//!
//! The registry tracks stage and backpressure signals from the runtime bridge and
//! validates capability requirements against their descriptors in one place.
//! Use [`CapabilityRegistry::registry`] and [`RuntimeBridgeRegistry::registry`]
//! to obtain validation results and audit metadata.

use std::{
    collections::{HashMap, HashSet},
    fmt,
    path::Path,
    sync::{Arc, Mutex},
    time::SystemTime,
};

use once_cell::sync::OnceCell;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::{
    audit::{AuditError, AuditSink},
    capability_handle::CapabilityHandle,
    manifest_contract::{
        CapabilityRequirement, CapabilityRequirementSet, ManifestCapabilities,
        ManifestCapabilityEntry, ManifestError,
    },
    CapabilityDescriptor, CapabilityId, StageId, StageRequirement,
};

/// One frame of a stage trace from the bridge or streaming parser.
#[derive(Debug, Clone, Serialize)]
pub struct BridgeStageTraceStep {
    /// Identifier of the component that emitted the frame.
    pub source: String,
    /// Stage observed at the time of this frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Associated capability ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// Additional message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Path of the associated file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Associated target identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// Intent of the streaming parser or runtime bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BridgeIntent {
    /// Waiting for stream input.
    Await,
    /// Resuming the stream.
    Resume,
    /// Applying backpressure.
    Backpressure,
}

impl BridgeIntent {
    /// Returns the identifier defined by the specification.
    pub fn as_str(&self) -> &'static str {
        match self {
            BridgeIntent::Await => "await",
            BridgeIntent::Resume => "resume",
            BridgeIntent::Backpressure => "backpressure",
        }
    }
}

/// Metadata collected from the runtime for stage mismatch and backpressure diagnostics.
#[derive(Debug, Clone, Serialize)]
pub struct RuntimeBridgeStreamSignal {
    /// Bridge identifier.
    pub bridge_id: String,
    /// Requested stage name.
    pub required_stage: String,
    /// Observed stage name.
    pub actual_stage: String,
    /// Intent of the bridge.
    pub intent: BridgeIntent,
    /// Original diagnostic reason.
    pub reason: String,
    /// Number of await events.
    pub await_count: u32,
    /// Number of resume events.
    pub resume_count: u32,
    /// Number of backpressure events.
    pub backpressure_count: u32,
    /// Parser offset.
    pub parser_offset: Option<u32>,
    /// Sequence number in the stream.
    pub stream_sequence: Option<u64>,
    /// Stage trace leading up to the diagnostic.
    pub stage_trace: Vec<BridgeStageTraceStep>,
    /// Time when the signal was received.
    pub timestamp: SystemTime,
}

impl RuntimeBridgeStreamSignal {
    /// Returns the reason string for display.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result does not borrow the internal string.
    /// - Reads through shared references are thread-safe.
    pub fn normalized_reason(&self) -> String {
        self.reason.clone()
    }
}

/// Runtime registry that caches stage and backpressure signals.
pub struct RuntimeBridgeRegistry {
    /// Internal cache of the latest signal for each `bridge_id`.
    signals: Mutex<HashMap<String, RuntimeBridgeStreamSignal>>,
}

impl RuntimeBridgeRegistry {
    /// Returns the global instance.
    ///
    /// # Notes
    ///
    /// - The caller borrows the returned instance.
    /// - The reference has a static lifetime and is valid until process exit.
    /// - A [`Mutex`] protects the internal state.
    pub fn registry() -> &'static RuntimeBridgeRegistry {
        static INSTANCE: OnceCell<RuntimeBridgeRegistry> = OnceCell::new();
        INSTANCE.get_or_init(|| RuntimeBridgeRegistry {
            signals: Mutex::new(HashMap::new()),
        })
    }

    /// Registers the latest signal.
    ///
    /// Replaces the existing signal for the same `bridge_id`.
    ///
    /// # Panics
    ///
    /// Panics if the internal `Mutex` is poisoned.
    pub fn stream_signal(&self, signal: RuntimeBridgeStreamSignal) {
        let mut lock = self
            .signals
            .lock()
            .expect("RuntimeBridgeRegistry mutex がロックできません");
        lock.insert(signal.bridge_id.clone(), signal);
    }

    /// Returns the latest signal for the given `bridge_id`.
    ///
    /// Returns `None` if locking fails.
    pub fn latest_signal(&self, bridge_id: &str) -> Option<RuntimeBridgeStreamSignal> {
        if let Ok(lock) = self.signals.lock() {
            lock.get(bridge_id).cloned()
        } else {
            None
        }
    }
}

/// Singleton that stores registered capabilities.
#[derive(Clone)]
pub struct CapabilityRegistry {
    /// Handles keyed by capability ID.
    handles: Arc<Mutex<HashMap<CapabilityId, CapabilityHandle>>>,
}

impl CapabilityRegistry {
    /// Returns the global instance.
    ///
    /// # Notes
    ///
    /// - The internal singleton owns the registry.
    /// - Clones of the result share the same internal map.
    /// - The internal [`Mutex`] serializes concurrent access.
    pub fn registry() -> CapabilityRegistry {
        static INSTANCE: OnceCell<Arc<Mutex<HashMap<CapabilityId, CapabilityHandle>>>> =
            OnceCell::new();
        let handles = INSTANCE
            .get_or_init(|| Arc::new(Mutex::new(HashMap::new())))
            .clone();
        #[cfg(feature = "prelude")]
        {
            let mut entries = handles
                .lock()
                .expect("CapabilityRegistry mutex がロックできません");
            entries
                .entry("collections.ref".to_string())
                .or_insert_with(|| {
                    CapabilityHandle::reference(crate::CapabilityDescriptor::new(
                        "collections.ref",
                        StageId::Stable,
                        vec!["mem".to_string(), "write".to_string(), "rc".to_string()],
                        crate::CapabilityProvider::RuntimeComponent {
                            name: "collections.ref".to_string(),
                        },
                    ))
                });
        }
        CapabilityRegistry { handles }
    }

    /// Registers a capability descriptor.
    ///
    /// # Errors
    ///
    /// Returns [`CapabilityError::AlreadyRegistered`] if the ID is already registered.
    ///
    /// # Panics
    ///
    /// Panics if the internal `Mutex` is poisoned.
    pub fn register(&self, handle: CapabilityHandle) -> Result<(), CapabilityError> {
        let id = handle.descriptor().id.clone();
        let mut lock = self
            .handles
            .lock()
            .expect("CapabilityRegistry mutex がロックできません");
        if lock.contains_key(&id) {
            return Err(CapabilityError::AlreadyRegistered { id });
        }
        lock.insert(id, handle);
        Ok(())
    }

    /// Returns a clone of a registered capability.
    ///
    /// # Panics
    ///
    /// Panics if the internal `Mutex` is poisoned.
    pub fn get(&self, id: &CapabilityId) -> Option<CapabilityDescriptor> {
        let lock = self
            .handles
            .lock()
            .expect("CapabilityRegistry mutex がロックできません");
        lock.get(id).map(|handle| handle.descriptor().clone())
    }

    /// Returns the capability descriptor.
    ///
    /// Alias for [`CapabilityRegistry::get`].
    pub fn describe(&self, id: &str) -> Result<CapabilityDescriptor, CapabilityError> {
        self.get(&id.to_string())
            .ok_or_else(|| CapabilityError::MissingCapability { id: id.to_string() })
    }

    /// Validates the stage requirement and effect scope, then returns the capability's stage.
    ///
    /// # Errors
    ///
    /// - Returns [`CapabilityError::MissingCapability`] if the capability is unregistered.
    /// - Returns [`CapabilityError::StageViolation`] if the stage fails to meet the requirement.
    /// - Returns [`CapabilityError::EffectViolation`] if `required_effects` are unavailable.
    ///
    /// # Panics
    ///
    /// Panics if the internal `Mutex` is poisoned.
    pub fn verify_capability_stage(
        &self,
        id: impl AsRef<str>,
        requirement: StageRequirement,
        required_effects: &[String],
    ) -> Result<StageId, CapabilityError> {
        self.verify_capability_handle(id, requirement, required_effects)
            .map(|handle| handle.descriptor().stage)
    }

    /// Validates the stage requirement and effect scope, then returns the handle.
    ///
    /// On success, returns a clone of the handle with `last_verified_at` set to the current time.
    ///
    /// # Errors
    ///
    /// - Returns [`CapabilityError::MissingCapability`] if the capability is unregistered.
    /// - Returns [`CapabilityError::StageViolation`] if the stage fails to meet the requirement.
    /// - Returns [`CapabilityError::EffectViolation`] if `required_effects` are unavailable.
    ///
    /// # Panics
    ///
    /// Panics if the internal `Mutex` is poisoned.
    pub fn verify_capability_handle(
        &self,
        id: impl AsRef<str>,
        requirement: StageRequirement,
        required_effects: &[String],
    ) -> Result<CapabilityHandle, CapabilityError> {
        let mut lock = self
            .handles
            .lock()
            .expect("CapabilityRegistry mutex がロックできません");

        let key = id.as_ref();
        let requested_id = key.to_string();
        let handle = lock
            .get_mut(key)
            .ok_or_else(|| CapabilityError::MissingCapability {
                id: requested_id.clone(),
            })?;

        {
            let descriptor = handle.descriptor();
            if !requirement.matches(descriptor.stage) {
                return Err(CapabilityError::StageViolation {
                    id: descriptor.id.clone(),
                    required: requirement,
                    actual: descriptor.stage,
                });
            }

            let missing_effects: Vec<String> = required_effects
                .iter()
                .filter(|effect| {
                    !descriptor
                        .effect_scope
                        .iter()
                        .any(|actual| actual == effect.as_str())
                })
                .cloned()
                .collect();
            if !missing_effects.is_empty() {
                let actual_scope: Vec<String> =
                    Vec::from_iter(descriptor.effect_scope.iter().cloned());
                return Err(CapabilityError::EffectViolation {
                    id: descriptor.id.clone(),
                    required: required_effects.to_vec(),
                    missing: missing_effects,
                    actual_scope,
                });
            }
        }

        #[cfg(feature = "runtime_support")]
        {
            use crate::capability::CapabilityTimestamp;

            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default();
            handle.descriptor_mut().metadata_mut().last_verified_at = Some(
                CapabilityTimestamp::new(now.as_secs() as i64, now.subsec_nanos() as i32),
            );
        }
        #[cfg(not(feature = "runtime_support"))]
        {
            handle.descriptor_mut().last_verified_at = Some(SystemTime::now());
        }
        Ok(handle.clone())
    }

    /// Returns only the stage information needed by I/O adapters.
    ///
    /// # Errors
    ///
    /// Fails under the same conditions as [`CapabilityRegistry::verify_capability_stage`].
    pub fn verify_stage_for_io(
        &self,
        capability: &'static str,
        requirement: StageRequirement,
    ) -> Result<StageId, CapabilityError> {
        self.verify_capability_stage(capability, requirement, &[])
    }

    /// Validates requirements supplied by an execution plan or DSL.
    ///
    /// Loads the manifest if needed and compares the stage, effects, and source span against the contract.
    ///
    /// # Errors
    ///
    /// - Returns [`CapabilityError::MissingCapability`], [`CapabilityError::StageViolation`], or
    ///   [`CapabilityError::EffectViolation`] if a capability requirement is violated.
    /// - Returns [`CapabilityError::ManifestLoadFailure`] if loading the manifest fails.
    /// - Returns [`CapabilityError::ManifestMismatch`] if the manifest differs from the contract.
    /// - Returns [`CapabilityError::AuditFailure`] if writing the audit log fails.
    pub fn verify_requirement_set(
        &self,
        contract: CapabilityRequirementSet,
        audit_sink: Option<&AuditSink>,
    ) -> Result<(), CapabilityError> {
        let manifest_path_buf = contract.manifest_path.clone();
        let manifest_path_label = manifest_path_buf
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned());
        let manifest_data = if let Some(path) = manifest_path_buf.as_deref() {
            Some(ManifestCapabilities::load(path).map_err(|source| {
                CapabilityError::ManifestLoadFailure {
                    manifest_path: manifest_path_label.clone(),
                    source,
                }
            })?)
        } else {
            None
        };

        for requirement in &contract.requirements {
            let handle = self.verify_capability_handle(
                &requirement.id,
                requirement.stage,
                &requirement.declared_effects,
            )?;
            log_contract_audit(
                audit_sink,
                requirement,
                handle.descriptor(),
                manifest_path_buf.as_deref(),
            )?;

            if let Some(manifest) = manifest_data.as_ref() {
                if let Some(entry) = manifest.get(&requirement.id) {
                    if entry.stage != requirement.stage {
                        log_manifest_mismatch_event(
                            audit_sink,
                            manifest_path_buf.as_deref(),
                            requirement,
                            Some(entry),
                            "stage mismatch",
                        )?;
                        return Err(CapabilityError::ManifestMismatch {
                            id: requirement.id.clone(),
                            manifest_path: manifest_path_label.clone(),
                            reason: format!(
                                "manifest stage={} vs contract stage={}",
                                entry.stage, requirement.stage
                            ),
                        });
                    }

                    let requirement_effects: HashSet<_> =
                        requirement.declared_effects.iter().cloned().collect();
                    let manifest_effects: HashSet<_> =
                        entry.declared_effects.iter().cloned().collect();
                    if requirement_effects != manifest_effects {
                        log_manifest_mismatch_event(
                            audit_sink,
                            manifest_path_buf.as_deref(),
                            requirement,
                            Some(entry),
                            "declared_effects mismatch",
                        )?;
                        return Err(CapabilityError::ManifestMismatch {
                            id: requirement.id.clone(),
                            manifest_path: manifest_path_label.clone(),
                            reason: format!(
                                "manifest effects {:?} vs contract {:?}",
                                manifest_effects, requirement_effects
                            ),
                        });
                    }

                    if entry.source_span != requirement.source_span {
                        log_manifest_mismatch_event(
                            audit_sink,
                            manifest_path_buf.as_deref(),
                            requirement,
                            Some(entry),
                            "source span mismatch",
                        )?;
                        return Err(CapabilityError::ManifestMismatch {
                            id: requirement.id.clone(),
                            manifest_path: manifest_path_label.clone(),
                            reason: "manifest と source_span が一致しません".into(),
                        });
                    }
                } else {
                    log_manifest_mismatch_event(
                        audit_sink,
                        manifest_path_buf.as_deref(),
                        requirement,
                        None,
                        "missing manifest entry",
                    )?;
                    return Err(CapabilityError::ManifestMismatch {
                        id: requirement.id.clone(),
                        manifest_path: manifest_path_label.clone(),
                        reason: "manifest entry が見つかりません".into(),
                    });
                }
            }
        }

        Ok(())
    }
}

impl reml_runtime_core::capability_gate::CapabilityGate for CapabilityRegistry {
    fn verify_capability(
        &self,
        check: reml_runtime_core::capability_gate::CapabilityCheck<'_>,
    ) -> Result<StageId, reml_runtime_core::capability_gate::CapabilityGateFailure> {
        self.verify_capability_stage(check.id, check.stage, check.required_effects)
            .map_err(|error| {
                reml_runtime_core::capability_gate::CapabilityGateFailure::new(
                    check.id,
                    error.to_string(),
                )
            })
    }
}

/// Capability validation error.
#[derive(Debug, Clone)]
pub enum CapabilityError {
    /// A capability with the same ID is already registered.
    AlreadyRegistered {
        /// Duplicate capability ID.
        id: CapabilityId,
    },
    /// A required ID is unregistered.
    MissingCapability {
        /// Missing capability ID.
        id: CapabilityId,
    },
    /// The stage requirement was not met.
    StageViolation {
        /// Capability ID.
        id: CapabilityId,
        /// Requested stage requirement.
        required: StageRequirement,
        /// Actual stage.
        actual: StageId,
    },
    /// The effect scope was insufficient.
    EffectViolation {
        /// Capability ID.
        id: CapabilityId,
        /// Required effect scope.
        required: Vec<String>,
        /// Missing effect scope.
        missing: Vec<String>,
        /// Available effect scope.
        actual_scope: Vec<String>,
    },
    /// The manifest could not be loaded.
    ManifestLoadFailure {
        /// Path of the manifest to load.
        manifest_path: Option<String>,
        /// Underlying error.
        source: ManifestError,
    },
    /// The manifest did not match the contract.
    ManifestMismatch {
        /// Capability ID for which the mismatch occurred.
        id: CapabilityId,
        /// Path of the manifest being validated.
        manifest_path: Option<String>,
        /// Reason for the mismatch.
        reason: String,
    },
    /// Writing the audit log failed.
    AuditFailure {
        /// Underlying error.
        source: AuditError,
    },
}

impl fmt::Display for CapabilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CapabilityError::AlreadyRegistered { id } => {
                write!(f, "Capability '{}' はすでに登録済みです", id)
            }
            CapabilityError::MissingCapability { id } => {
                write!(f, "Capability '{}' は未登録です", id)
            }
            CapabilityError::StageViolation {
                id,
                required,
                actual,
            } => write!(
                f,
                "Capability '{}' の stage が一致しません (required={}, actual={})",
                id, required, actual
            ),
            CapabilityError::EffectViolation {
                id,
                missing,
                actual_scope,
                ..
            } => write!(
                f,
                "Capability '{}' に required effects {} が含まれていません (available={})",
                id,
                missing.join(", "),
                actual_scope.join(", ")
            ),
            CapabilityError::ManifestLoadFailure {
                manifest_path,
                source,
            } => {
                if let Some(path) = manifest_path {
                    write!(f, "manifest '{}' の読み込みに失敗: {}", path, source)
                } else {
                    write!(f, "manifest の読み込みに失敗しました: {}", source)
                }
            }
            CapabilityError::ManifestMismatch {
                id,
                manifest_path,
                reason,
            } => {
                if let Some(path) = manifest_path {
                    write!(
                        f,
                        "Capability '{}': manifest '{}' と不一致 ({})",
                        id, path, reason
                    )
                } else {
                    write!(f, "Capability '{}': manifest と不一致 ({})", id, reason)
                }
            }
            CapabilityError::AuditFailure { source } => {
                write!(f, "監査ログへの記録に失敗しました: {}", source)
            }
        }
    }
}

impl std::error::Error for CapabilityError {}

/// Records successful capability contract validation in the audit log.
fn log_contract_audit(
    sink: Option<&AuditSink>,
    requirement: &CapabilityRequirement,
    descriptor: &CapabilityDescriptor,
    manifest_path: Option<&Path>,
) -> Result<(), CapabilityError> {
    if let Some(sink) = sink {
        let mut metadata = Map::new();
        metadata.insert(
            "effect.capability".into(),
            Value::String(requirement.id.clone()),
        );
        metadata.insert(
            "effect.stage.required".into(),
            Value::String(requirement.stage.to_string()),
        );
        metadata.insert(
            "effect.stage.actual".into(),
            Value::String(descriptor.stage.to_string()),
        );
        metadata.insert(
            "effect.stage.required_effects".into(),
            Value::Array(
                requirement
                    .declared_effects
                    .iter()
                    .map(|effect| Value::String(effect.clone()))
                    .collect(),
            ),
        );
        metadata.insert(
            "effect.scope".into(),
            Value::Array(
                descriptor
                    .effect_scope
                    .iter()
                    .map(|scope| Value::String(scope.clone()))
                    .collect(),
            ),
        );
        if let Some(path) = manifest_path {
            metadata.insert(
                "effect.manifest_path".into(),
                Value::String(path.to_string_lossy().into_owned()),
            );
        }
        if let Some(span) = requirement.source_span {
            metadata.insert(
                "effect.stage.source".into(),
                json!({
                    "start": span.start,
                    "end": span.end,
                    "length": span.len(),
                }),
            );
        }
        sink.log("effect.stage.contract", Value::Null, metadata)
            .map_err(|source| CapabilityError::AuditFailure { source })?;
    }
    Ok(())
}

/// Records a manifest mismatch in the audit log.
fn log_manifest_mismatch_event(
    sink: Option<&AuditSink>,
    manifest_path: Option<&Path>,
    requirement: &CapabilityRequirement,
    entry: Option<&ManifestCapabilityEntry>,
    reason: &str,
) -> Result<(), CapabilityError> {
    if let Some(sink) = sink {
        let mut metadata = Map::new();
        metadata.insert(
            "effect.capability".into(),
            Value::String(requirement.id.clone()),
        );
        metadata.insert(
            "effect.stage.required".into(),
            Value::String(requirement.stage.to_string()),
        );
        metadata.insert("audit.reason".into(), Value::String(reason.to_string()));
        metadata.insert(
            "effect.stage.required_effects".into(),
            Value::Array(
                requirement
                    .declared_effects
                    .iter()
                    .map(|effect| Value::String(effect.clone()))
                    .collect(),
            ),
        );
        if let Some(entry) = entry {
            metadata.insert(
                "effect.stage.manifest".into(),
                Value::String(entry.stage.to_string()),
            );
            metadata.insert(
                "effect.stage.manifest_effects".into(),
                Value::Array(
                    entry
                        .declared_effects
                        .iter()
                        .map(|effect| Value::String(effect.clone()))
                        .collect(),
                ),
            );
            if let Some(span) = entry.source_span {
                metadata.insert(
                    "effect.stage.manifest_source".into(),
                    json!({
                        "start": span.start,
                        "end": span.end,
                        "length": span.len(),
                    }),
                );
            }
        }
        if let Some(path) = manifest_path {
            metadata.insert(
                "effect.manifest_path".into(),
                Value::String(path.to_string_lossy().into_owned()),
            );
        }
        sink.log("effect.stage.capability_mismatch", Value::Null, metadata)
            .map_err(|source| CapabilityError::AuditFailure { source })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability_handle::CapabilityHandle;
    use crate::{
        AuditSink, CapabilityContractSpan, CapabilityRequirement, CapabilityRequirementSet,
    };
    use crate::{CapabilityDescriptor, CapabilityProvider, StageId};
    use std::{fs, time::SystemTime};

    fn new_gc_handle(id: &str, stage: StageId) -> CapabilityHandle {
        CapabilityHandle::gc(CapabilityDescriptor::new(
            id,
            stage,
            vec![String::from("ffi")],
            CapabilityProvider::Core,
        ))
    }

    #[test]
    fn stage_requirement_matches() {
        assert!(StageRequirement::Exact(StageId::Beta).matches(StageId::Beta));
        assert!(!StageRequirement::Exact(StageId::Beta).matches(StageId::Stable));
        assert!(StageRequirement::AtLeast(StageId::Beta).matches(StageId::Stable));
        assert!(!StageRequirement::AtLeast(StageId::Stable).matches(StageId::Beta));
    }

    #[test]
    fn register_and_verify_capability() {
        let registry = CapabilityRegistry::registry();
        let handle = new_gc_handle("ffi.capability", StageId::Beta);
        let id = handle.descriptor().id.clone();
        let _ = registry.handles.lock().expect("lock").remove(&id);

        registry
            .register(handle.clone())
            .expect("登録に失敗しました");

        let required_effects = vec!["ffi".into()];
        let verified = registry
            .verify_capability_handle(
                &id,
                StageRequirement::Exact(StageId::Beta),
                &required_effects,
            )
            .expect("stage 検証に失敗");
        assert_eq!(verified.descriptor().stage, StageId::Beta);
        assert!(verified.as_gc().is_some());
    }

    #[test]
    fn stage_violation_error() {
        let registry = CapabilityRegistry::registry();
        let handle = new_gc_handle("ffi.stage-test", StageId::Experimental);
        let id = handle.descriptor().id.clone();
        let _ = registry.handles.lock().expect("lock").remove(&id);
        registry.register(handle).expect("登録失敗");

        let required_effects: &[String] = &[];
        let result = registry.verify_capability_stage(
            &id,
            StageRequirement::Exact(StageId::Beta),
            required_effects,
        );
        assert!(matches!(
            result,
            Err(CapabilityError::StageViolation { .. })
        ));
    }
    #[test]
    fn effect_violation_error() {
        let registry = CapabilityRegistry::registry();
        let handle = new_gc_handle("ffi.effect-test", StageId::Beta);
        let id = handle.descriptor().id.clone();
        let _ = registry.handles.lock().expect("lock").remove(&id);
        registry.register(handle).expect("登録失敗");

        let required_effects = vec!["audit".into()];
        let result = registry.verify_capability_stage(
            &id,
            StageRequirement::Exact(StageId::Beta),
            &required_effects,
        );
        assert!(matches!(
            result,
            Err(CapabilityError::EffectViolation { .. })
        ));
    }

    #[test]
    fn requirement_set_logs_stage_metadata() {
        let registry = CapabilityRegistry::registry();
        let handle = new_gc_handle("ffi.contract-test", StageId::Beta);
        let id = handle.descriptor().id.clone();
        let _ = registry.handles.lock().expect("lock").remove(&id);
        registry.register(handle).expect("登録失敗");

        let span = CapabilityContractSpan::new(4, 11);
        let contract = CapabilityRequirementSet {
            requirements: vec![CapabilityRequirement {
                id: id.clone(),
                stage: StageRequirement::Exact(StageId::Beta),
                declared_effects: vec!["ffi".into()],
                source_span: Some(span),
            }],
            manifest_path: None,
        };

        let sink = AuditSink::new();
        registry
            .verify_requirement_set(contract, Some(&sink))
            .expect("契約検証に失敗");

        let entries = sink.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].event, "effect.stage.contract");
        assert_eq!(
            entries[0].metadata["effect.capability"].as_str(),
            Some(id.as_str())
        );
        assert_eq!(
            entries[0].metadata["effect.stage.source"]["length"],
            span.len()
        );
    }

    #[test]
    fn manifest_mismatch_error_logs_audit() {
        let registry = CapabilityRegistry::registry();
        let handle = new_gc_handle("ffi.manifest-mismatch", StageId::Beta);
        let id = handle.descriptor().id.clone();
        let _ = registry.handles.lock().expect("lock").remove(&id);
        registry.register(handle).expect("登録失敗");

        let manifest_path = std::env::temp_dir().join(format!(
            "reml_manifest_contract_{}.toml",
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_file(&manifest_path);
        fs::write(
            &manifest_path,
            r#"
[run.target]
[[run.target.capabilities]]
id = "ffi.manifest-mismatch"
stage = "stable"
declared_effects = ["ffi"]
"#,
        )
        .expect("manifest 書き込み失敗");

        let contract = CapabilityRequirementSet {
            requirements: vec![CapabilityRequirement {
                id: id.clone(),
                stage: StageRequirement::Exact(StageId::Beta),
                declared_effects: vec!["ffi".into()],
                source_span: None,
            }],
            manifest_path: Some(manifest_path.clone()),
        };
        let sink = AuditSink::new();

        let err = registry
            .verify_requirement_set(contract, Some(&sink))
            .expect_err("manifest mismatch で失敗するはず");
        assert!(matches!(err, CapabilityError::ManifestMismatch { .. }));
        let entries = sink.entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].event, "effect.stage.capability_mismatch");
        let _ = fs::remove_file(&manifest_path);
    }
}
