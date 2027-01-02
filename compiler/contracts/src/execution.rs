//! Execution contracts shared by the AOT, JIT, and typed MIR interpreter engines.
//!
//! These definitions keep individual engines from redefining type-checking results, operation IDs, or termination states.

use reml_api_ids::{RuntimeCallId, StdApiId, GENERATOR_FROM_THUNK_KEY};
use reml_mir::MIR_SCHEMA_VERSION;
use crate::stdlib_api::StdApiTargetAvailability;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// Wire-format version for execution requests and outcomes.
pub const EXECUTION_CONTRACT_VERSION: &str = "reml-execution/0.1";
/// ABI version shared by the checked runtime ABI and execution engines.
pub const EXECUTION_RUNTIME_ABI_VERSION: u32 = 2;
/// Schema for mapping source value metadata to runtime layouts.
pub const EXECUTION_VALUE_METADATA_SCHEMA: &str = "reml.execution.value-metadata/1";
/// Schema that describes the architecture, environment, artifact, entry model, and host of a build target.
pub const EXECUTION_TARGET_CONTRACT_SCHEMA: &str = "reml.execution.target/1";

/// 実行要求でC借用を許可する権限ID。
pub const C_BORROW_CAPABILITY_ID: &str = "ffi";
/// ネイティブ実行ファイルの起動元がC借用の権限を渡す環境変数。
pub const C_BORROW_GRANT_ENV: &str = "REML_C_BORROW_GRANT";
/// C借用に必要な権限の最低Stage。
pub const C_BORROW_REQUIRED_STAGE: reml_mir::CapabilityStage =
    reml_mir::CapabilityStage::Stable;

/// ネイティブ実行ファイルの起動元が権限属性向けの付与を渡す環境変数。
pub const NATIVE_LAUNCH_CAPABILITIES_ENV: &str = "REML_LAUNCH_CAPABILITIES";

/// 音声の入出力先を選ぶ環境変数。値は `system`（既定）か `virtual`。
pub const AUDIO_DEVICE_ENV: &str = "REML_AUDIO_DEVICE";

/// 音声の入出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioDevice {
    /// OS の既定の機器。権限が要る。
    System,
    /// 音を出さず、無音を録る試験用の機器。権限は要らない。
    Virtual,
}

impl AudioDevice {
    /// 起動元が指定した入出力先。知らない値なら `None` を返し、実機に切り替えない。
    pub fn from_env() -> Option<Self> {
        match std::env::var_os(AUDIO_DEVICE_ENV) {
            None => Some(Self::System),
            Some(name) if name.is_empty() || name == "system" => Some(Self::System),
            Some(name) if name == "virtual" => Some(Self::Virtual),
            Some(_) => None,
        }
    }
}

/// 実行要求の正準IDを、ネイティブ起動境界が受け取る `ID@STAGE` の列にする。
pub fn native_launch_capabilities(capabilities: &[String]) -> String {
    capabilities
        .iter()
        .filter(|id| reml_mir::is_canonical_capability_id(id))
        .map(|id| format!("{id}@stable"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Kinds of source-level value shapes shared by the engines.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionValueMetadataKind {
    Adt,
    Record,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionSourceFieldMetadata {
    pub name: String,
    pub source_index: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionSourceConstructorMetadata {
    pub name: String,
    pub source_index: u32,
    #[serde(default)]
    pub fields: Vec<ExecutionSourceFieldMetadata>,
}

/// Explicit mapping from source names retained by the frontend to runtime tags and slots.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionValueMetadataContract {
    pub schema: String,
    pub type_name: String,
    pub kind: ExecutionValueMetadataKind,
    #[serde(default)]
    pub source_fields: Vec<ExecutionSourceFieldMetadata>,
    #[serde(default)]
    pub source_constructors: Vec<ExecutionSourceConstructorMetadata>,
    #[serde(default)]
    pub runtime_field_slots: BTreeMap<String, u32>,
    #[serde(default)]
    pub runtime_constructor_tags: BTreeMap<String, u32>,
}

impl ExecutionValueMetadataContract {
    /// Rejects layouts that discard source names in favor of positions, and rejects duplicate tags at the engine boundary.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema != EXECUTION_VALUE_METADATA_SCHEMA {
            return Err("execution.value_metadata.schema_mismatch");
        }
        if self.type_name.is_empty() {
            return Err("execution.value_metadata.type_name_missing");
        }
        match self.kind {
            ExecutionValueMetadataKind::Record => {
                if !self.source_constructors.is_empty() || !self.runtime_constructor_tags.is_empty()
                {
                    return Err("execution.value_metadata.kind_mismatch");
                }
                validate_named_layout(&self.source_fields, &self.runtime_field_slots)
            }
            ExecutionValueMetadataKind::Adt => {
                if !self.source_fields.is_empty() || !self.runtime_field_slots.is_empty() {
                    return Err("execution.value_metadata.kind_mismatch");
                }
                if self.source_constructors.len() != self.runtime_constructor_tags.len() {
                    return Err("execution.value_metadata.constructor_missing");
                }
                let mut seen_tags = std::collections::BTreeSet::new();
                for constructor in &self.source_constructors {
                    let Some(tag) = self.runtime_constructor_tags.get(&constructor.name) else {
                        return Err("execution.value_metadata.constructor_missing");
                    };
                    if !seen_tags.insert(*tag) {
                        return Err("execution.value_metadata.constructor_tag_duplicate");
                    }
                }
                Ok(())
            }
        }
    }
}

fn validate_named_layout(
    source_fields: &[ExecutionSourceFieldMetadata],
    runtime_slots: &BTreeMap<String, u32>,
) -> Result<(), &'static str> {
    if source_fields.len() != runtime_slots.len() {
        return Err("execution.value_metadata.field_missing");
    }
    let mut seen_slots = std::collections::BTreeSet::new();
    for field in source_fields {
        let Some(slot) = runtime_slots.get(&field.name) else {
            return Err("execution.value_metadata.field_missing");
        };
        if !seen_slots.insert(*slot) {
            return Err("execution.value_metadata.field_slot_duplicate");
        }
    }
    Ok(())
}

/// Stable identifier for an execution engine.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionEngineId {
    Aot,
    LlvmJit,
    CraneliftJit,
    Mir,
}

/// Support levels the IDE and CLI can query to determine engine availability.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionEngineSupportLevel {
    Supported,
    Experimental,
    Unavailable,
}

/// Describes how far an engine can execute a source-level feature.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionFeatureSupportLevel {
    Supported,
    Deferred,
    Unsupported,
}

/// Versioned feature capability exposed by engine inspection.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionFeatureCapability {
    pub id: String,
    pub version: u32,
    pub support: ExecutionFeatureSupportLevel,
}

/// Source-level feature required by an execution request.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionFeatureRequirement {
    pub id: String,
    pub min_version: u32,
}

/// Per-engine feature capability contract tracked by the authoring plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExecutionFeatureContract {
    pub id: &'static str,
    pub version: u32,
    pub aot: ExecutionFeatureSupportLevel,
    pub llvm_jit: ExecutionFeatureSupportLevel,
    pub cranelift_jit: ExecutionFeatureSupportLevel,
    pub mir: ExecutionFeatureSupportLevel,
}

pub const EXECUTION_FEATURE_CAPABILITIES: &[ExecutionFeatureContract] = &[
    ExecutionFeatureContract {
        id: "value.closure.capture.v1",
        version: 1,
        aot: ExecutionFeatureSupportLevel::Supported,
        llvm_jit: ExecutionFeatureSupportLevel::Supported,
        cranelift_jit: ExecutionFeatureSupportLevel::Deferred,
        mir: ExecutionFeatureSupportLevel::Supported,
    },
    ExecutionFeatureContract {
        id: "value.parser.handle.v1",
        version: 1,
        aot: ExecutionFeatureSupportLevel::Supported,
        llvm_jit: ExecutionFeatureSupportLevel::Supported,
        cranelift_jit: ExecutionFeatureSupportLevel::Unsupported,
        mir: ExecutionFeatureSupportLevel::Supported,
    },
    ExecutionFeatureContract {
        id: "text.unicode.scalar_span.v1",
        version: 1,
        aot: ExecutionFeatureSupportLevel::Supported,
        llvm_jit: ExecutionFeatureSupportLevel::Supported,
        cranelift_jit: ExecutionFeatureSupportLevel::Unsupported,
        mir: ExecutionFeatureSupportLevel::Supported,
    },
    ExecutionFeatureContract {
        id: "execution.recursion.budget.v1",
        version: 1,
        aot: ExecutionFeatureSupportLevel::Unsupported,
        llvm_jit: ExecutionFeatureSupportLevel::Unsupported,
        cranelift_jit: ExecutionFeatureSupportLevel::Unsupported,
        mir: ExecutionFeatureSupportLevel::Supported,
    },
    ExecutionFeatureContract {
        id: "effect.continuation.v1",
        version: 1,
        aot: ExecutionFeatureSupportLevel::Supported,
        llvm_jit: ExecutionFeatureSupportLevel::Supported,
        cranelift_jit: ExecutionFeatureSupportLevel::Unsupported,
        mir: ExecutionFeatureSupportLevel::Supported,
    },
    ExecutionFeatureContract {
        id: "value.adt.source_metadata.v1",
        version: 1,
        aot: ExecutionFeatureSupportLevel::Supported,
        llvm_jit: ExecutionFeatureSupportLevel::Supported,
        cranelift_jit: ExecutionFeatureSupportLevel::Supported,
        mir: ExecutionFeatureSupportLevel::Supported,
    },
    ExecutionFeatureContract {
        id: "value.record.source_metadata.v1",
        version: 1,
        aot: ExecutionFeatureSupportLevel::Supported,
        llvm_jit: ExecutionFeatureSupportLevel::Supported,
        cranelift_jit: ExecutionFeatureSupportLevel::Supported,
        mir: ExecutionFeatureSupportLevel::Supported,
    },
    ExecutionFeatureContract {
        id: "host.deterministic.v1",
        version: 1,
        aot: ExecutionFeatureSupportLevel::Supported,
        llvm_jit: ExecutionFeatureSupportLevel::Supported,
        cranelift_jit: ExecutionFeatureSupportLevel::Deferred,
        mir: ExecutionFeatureSupportLevel::Supported,
    },
];

pub fn execution_feature_capabilities(
    engine: ExecutionEngineId,
) -> Vec<ExecutionFeatureCapability> {
    EXECUTION_FEATURE_CAPABILITIES
        .iter()
        .map(|contract| ExecutionFeatureCapability {
            id: contract.id.into(),
            version: contract.version,
            support: match engine {
                ExecutionEngineId::Aot => contract.aot,
                ExecutionEngineId::LlvmJit => contract.llvm_jit,
                ExecutionEngineId::CraneliftJit => contract.cranelift_jit,
                ExecutionEngineId::Mir => contract.mir,
            },
        })
        .collect()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecutionFeatureRequirementError {
    pub code: &'static str,
    pub feature: String,
    pub required_version: u32,
    pub available_version: Option<u32>,
    pub support: Option<ExecutionFeatureSupportLevel>,
}

impl ExecutionFeatureRequirementError {
    pub fn message(&self, engine: ExecutionEngineId) -> String {
        format!(
            "engine={engine:?} feature={} required_version={} available_version={:?} support={:?}",
            self.feature, self.required_version, self.available_version, self.support
        )
    }

    /// Details that let IDEs and runners handle feature rejection without parsing text.
    pub fn diagnostic_details(
        &self,
        engine: ExecutionEngineId,
    ) -> BTreeMap<String, serde_json::Value> {
        BTreeMap::from([
            (
                "available_version".into(),
                self.available_version
                    .map_or(serde_json::Value::Null, |value| value.into()),
            ),
            (
                "engine".into(),
                serde_json::Value::String(
                    match engine {
                        ExecutionEngineId::Aot => "aot",
                        ExecutionEngineId::LlvmJit => "llvm_jit",
                        ExecutionEngineId::CraneliftJit => "cranelift_jit",
                        ExecutionEngineId::Mir => "mir",
                    }
                    .into(),
                ),
            ),
            (
                "feature".into(),
                serde_json::Value::String(self.feature.clone()),
            ),
            ("required_version".into(), self.required_version.into()),
            (
                "support".into(),
                self.support.map_or(serde_json::Value::Null, |support| {
                    serde_json::Value::String(
                        match support {
                            ExecutionFeatureSupportLevel::Supported => "supported",
                            ExecutionFeatureSupportLevel::Deferred => "deferred",
                            ExecutionFeatureSupportLevel::Unsupported => "unsupported",
                        }
                        .into(),
                    )
                }),
            ),
        ])
    }
}

/// Checks a request's feature requirements against the engine capability contract.
pub fn validate_execution_feature_requirements(
    engine: ExecutionEngineId,
    requirements: &[ExecutionFeatureRequirement],
) -> Result<(), ExecutionFeatureRequirementError> {
    let capabilities = execution_feature_capabilities(engine);
    for requirement in requirements {
        let capability = capabilities
            .iter()
            .find(|capability| capability.id == requirement.id);
        let Some(capability) = capability else {
            return Err(ExecutionFeatureRequirementError {
                code: "execution.feature.unknown",
                feature: requirement.id.clone(),
                required_version: requirement.min_version,
                available_version: None,
                support: None,
            });
        };
        if capability.version < requirement.min_version {
            return Err(ExecutionFeatureRequirementError {
                code: "execution.feature.version_unsupported",
                feature: requirement.id.clone(),
                required_version: requirement.min_version,
                available_version: Some(capability.version),
                support: Some(capability.support),
            });
        }
        if capability.support != ExecutionFeatureSupportLevel::Supported {
            return Err(ExecutionFeatureRequirementError {
                code: match capability.support {
                    ExecutionFeatureSupportLevel::Deferred => "execution.feature.deferred",
                    ExecutionFeatureSupportLevel::Unsupported => "execution.feature.unsupported",
                    ExecutionFeatureSupportLevel::Supported => unreachable!(),
                },
                feature: requirement.id.clone(),
                required_version: requirement.min_version,
                available_version: Some(capability.version),
                support: Some(capability.support),
            });
        }
    }
    Ok(())
}

/// Adapter kind for an engine that supports source-level debugging.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionDebugAdapterKind {
    LldbDap,
    RemlMirDap,
}

/// Machine-readable descriptor of the current execution capabilities.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionEngineDescriptor {
    pub engine: ExecutionEngineId,
    pub support: ExecutionEngineSupportLevel,
    pub profiles: Vec<ExecutionProfileId>,
    #[serde(default)]
    pub required_capabilities: Vec<String>,
    #[serde(default)]
    pub feature_capabilities: Vec<ExecutionFeatureCapability>,
    pub run_supported: bool,
    pub debug_supported: bool,
    pub trace_supported: bool,
    #[serde(default)]
    pub artifact_kinds: Vec<String>,
    #[serde(default)]
    pub debug_adapter: Option<ExecutionDebugAdapterKind>,
    #[serde(default)]
    pub unavailable_reason: Option<String>,
    #[serde(default)]
    pub unavailable_code: Option<String>,
}

pub const EXECUTION_ENGINE_DESCRIPTORS_SCHEMA: &str = "reml.execution.engine-descriptors/1";
pub const EXECUTION_ENGINE_DESCRIPTORS_V2_SCHEMA: &str = "reml.execution.engine-descriptors/2";
pub const EXECUTION_EVENT_SCHEMA: &str = "reml.execution.event/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionAvailabilityPhase {
    BuildConfiguration,
    ExecutorDiscovery,
    ToolchainDiscovery,
    HostCapability,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionAvailabilityProblem {
    pub phase: ExecutionAvailabilityPhase,
    pub code: String,
    pub component: String,
    pub message: String,
    #[serde(default)]
    pub required: Option<String>,
    #[serde(default)]
    pub actual: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionEngineDescriptorV2 {
    pub engine: ExecutionEngineId,
    pub profiles: Vec<ExecutionProfileId>,
    #[serde(default)]
    pub required_capabilities: Vec<String>,
    #[serde(default)]
    pub feature_capabilities: Vec<ExecutionFeatureCapability>,
    pub debug_supported: bool,
    pub trace_supported: bool,
    #[serde(default)]
    pub artifact_kinds: Vec<String>,
    #[serde(default)]
    pub debug_adapter: Option<ExecutionDebugAdapterKind>,
    #[serde(default)]
    pub availability_problems: Vec<ExecutionAvailabilityProblem>,
}

impl ExecutionEngineDescriptorV2 {
    pub fn support(&self) -> ExecutionEngineSupportLevel {
        if self.availability_problems.is_empty() {
            ExecutionEngineSupportLevel::Supported
        } else {
            ExecutionEngineSupportLevel::Unavailable
        }
    }

    pub fn run_supported(&self) -> bool {
        self.availability_problems.is_empty()
    }

    pub fn project_v1(&self) -> ExecutionEngineDescriptor {
        let first_problem = self.availability_problems.first();
        ExecutionEngineDescriptor {
            engine: self.engine,
            support: self.support(),
            profiles: self.profiles.clone(),
            required_capabilities: self.required_capabilities.clone(),
            feature_capabilities: self.feature_capabilities.clone(),
            run_supported: self.run_supported(),
            debug_supported: self.debug_supported,
            trace_supported: self.trace_supported,
            artifact_kinds: self.artifact_kinds.clone(),
            debug_adapter: self.debug_adapter,
            unavailable_reason: first_problem.map(|problem| problem.message.clone()),
            unavailable_code: first_problem.map(|problem| problem.code.clone()),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionEngineDescriptorsV2 {
    pub schema: String,
    pub compatibility: ExecutionCompatibility,
    pub host_target: String,
    pub engines: Vec<ExecutionEngineDescriptorV2>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wasm_targets: Vec<ExecutionWasmTargetAvailability>,
    /// Availability of `std.parse` operations projected from the canonical generated matrix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub std_parse_availability:
        Option<crate::std_parse_availability::StdParseAvailabilityProjection>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionWasmTargetAvailability {
    pub target: crate::cli::CanonicalTarget,
    pub artifact: ExecutionArtifactKind,
    pub entry: ExecutionEntryModel,
    pub run_host: ExecutionHostProfile,
    pub availability_problems: Vec<ExecutionAvailabilityProblem>,
}

impl ExecutionEngineDescriptorsV2 {
    pub fn project_v1(&self) -> ExecutionEngineDescriptors {
        ExecutionEngineDescriptors {
            schema: EXECUTION_ENGINE_DESCRIPTORS_SCHEMA.into(),
            compatibility: self.compatibility.clone(),
            host_target: self.host_target.clone(),
            engines: self
                .engines
                .iter()
                .map(ExecutionEngineDescriptorV2::project_v1)
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionEvent {
    pub schema: String,
    pub sequence: u64,
    pub engine: ExecutionEngineId,
    pub profile: ExecutionProfileId,
    pub stage: String,
    pub phase: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionEngineDescriptors {
    pub schema: String,
    pub compatibility: ExecutionCompatibility,
    pub host_target: String,
    pub engines: Vec<ExecutionEngineDescriptor>,
}

/// Execution profile ID that determines host effects and observability.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionProfileId {
    Normal,
    Deterministic,
    Debug,
    Const,
}

/// Architecture used for code generation, independent of the deployment environment and host.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionTargetArchitecture {
    X86_64,
    Aarch64,
    Wasm32,
}

/// Generation of the host interface required by the artifact.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionTargetEnvironment {
    Native,
    Unknown,
    WasiP2,
    WasiP3,
}

/// Kind of binary artifact emitted by the compiler.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionArtifactKind {
    NativeExecutable,
    CoreModule,
    Component,
}

/// Model for starting and invoking the artifact.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionEntryModel {
    NativeMain,
    Reactor,
    Command,
}

impl ExecutionEntryModel {
    pub fn parse_wasm(value: &str) -> Result<Self, &'static str> {
        match value {
            "reactor" => Ok(Self::Reactor),
            "command" => Ok(Self::Command),
            _ => Err("execution.entry.unsupported"),
        }
    }
}

/// Execution host profile, independent of the build target.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionHostProfile {
    None,
    Native,
    Wasmtime,
    Browser,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionSelectionSource {
    Default,
    Cli,
    Project,
    Target,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SelectedExecutionValue<T> {
    pub value: T,
    pub source: ExecutionSelectionSource,
}

impl<T> SelectedExecutionValue<T> {
    pub fn new(value: T, source: ExecutionSelectionSource) -> Self {
        Self { value, source }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionSelection {
    pub target: SelectedExecutionValue<crate::cli::CanonicalTarget>,
    pub engine: SelectedExecutionValue<ExecutionEngineId>,
    pub profile: SelectedExecutionValue<ExecutionProfileId>,
    pub entry: SelectedExecutionValue<ExecutionEntryModel>,
    pub host: SelectedExecutionValue<ExecutionHostProfile>,
}

/// Versioned contract that represents each target dimension separately.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionTargetContract {
    pub schema: String,
    pub canonical_target: String,
    pub architecture: ExecutionTargetArchitecture,
    pub environment: ExecutionTargetEnvironment,
    pub artifact_kind: ExecutionArtifactKind,
    pub entry_model: ExecutionEntryModel,
    pub host_profile: ExecutionHostProfile,
}

impl ExecutionTargetContract {
    pub fn native(
        canonical_target: impl Into<String>,
        architecture: ExecutionTargetArchitecture,
        host_profile: ExecutionHostProfile,
    ) -> Self {
        Self {
            schema: EXECUTION_TARGET_CONTRACT_SCHEMA.into(),
            canonical_target: canonical_target.into(),
            architecture,
            environment: ExecutionTargetEnvironment::Native,
            artifact_kind: ExecutionArtifactKind::NativeExecutable,
            entry_model: ExecutionEntryModel::NativeMain,
            host_profile,
        }
    }

    pub fn wasm32_core(host_profile: ExecutionHostProfile) -> Self {
        Self {
            schema: EXECUTION_TARGET_CONTRACT_SCHEMA.into(),
            canonical_target: "wasm32-unknown-unknown".into(),
            architecture: ExecutionTargetArchitecture::Wasm32,
            environment: ExecutionTargetEnvironment::Unknown,
            artifact_kind: ExecutionArtifactKind::CoreModule,
            entry_model: ExecutionEntryModel::Reactor,
            host_profile,
        }
    }

    pub fn wasm32_wasip2(
        entry_model: ExecutionEntryModel,
        host_profile: ExecutionHostProfile,
    ) -> Self {
        Self {
            schema: EXECUTION_TARGET_CONTRACT_SCHEMA.into(),
            canonical_target: "wasm32-wasip2".into(),
            architecture: ExecutionTargetArchitecture::Wasm32,
            environment: ExecutionTargetEnvironment::WasiP2,
            artifact_kind: ExecutionArtifactKind::Component,
            entry_model,
            host_profile,
        }
    }

    /// Allows only supported combinations in the initial target contract.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema != EXECUTION_TARGET_CONTRACT_SCHEMA {
            return Err("execution.target.schema_mismatch");
        }
        match (
            self.canonical_target.as_str(),
            self.architecture,
            self.environment,
            self.artifact_kind,
            self.entry_model,
            self.host_profile,
        ) {
            (
                canonical_target,
                ExecutionTargetArchitecture::X86_64 | ExecutionTargetArchitecture::Aarch64,
                ExecutionTargetEnvironment::Native,
                ExecutionArtifactKind::NativeExecutable,
                ExecutionEntryModel::NativeMain,
                ExecutionHostProfile::None | ExecutionHostProfile::Native,
            ) if !canonical_target.trim().is_empty() => Ok(()),
            (
                "wasm32-unknown-unknown",
                ExecutionTargetArchitecture::Wasm32,
                ExecutionTargetEnvironment::Unknown,
                ExecutionArtifactKind::CoreModule,
                ExecutionEntryModel::Reactor,
                ExecutionHostProfile::None
                | ExecutionHostProfile::Wasmtime
                | ExecutionHostProfile::Browser,
            ) => Ok(()),
            (
                "wasm32-wasip2",
                ExecutionTargetArchitecture::Wasm32,
                ExecutionTargetEnvironment::WasiP2,
                ExecutionArtifactKind::Component,
                ExecutionEntryModel::Reactor | ExecutionEntryModel::Command,
                ExecutionHostProfile::None | ExecutionHostProfile::Wasmtime,
            ) => Ok(()),
            _ => Err("execution.target.combination_unsupported"),
        }
    }
}

/// Set of compiler, MIR, and runtime versions required by a request.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionCompatibility {
    pub contract_version: String,
    pub compiler_version: String,
    pub mir_schema_version: String,
    pub runtime_abi_version: u32,
}

impl ExecutionCompatibility {
    pub fn current(compiler_version: impl Into<String>) -> Self {
        Self {
            contract_version: EXECUTION_CONTRACT_VERSION.into(),
            compiler_version: compiler_version.into(),
            mir_schema_version: MIR_SCHEMA_VERSION.into(),
            runtime_abi_version: EXECUTION_RUNTIME_ABI_VERSION,
        }
    }

    /// Rejects execution before it starts if any version differs.
    pub fn validate_against(&self, expected: &Self) -> Result<(), ExecutionContractError> {
        if self.contract_version != expected.contract_version {
            return Err(ExecutionContractError::ContractVersionMismatch);
        }
        if self.compiler_version != expected.compiler_version {
            return Err(ExecutionContractError::CompilerVersionMismatch);
        }
        if self.mir_schema_version != expected.mir_schema_version {
            return Err(ExecutionContractError::MirSchemaMismatch);
        }
        if self.runtime_abi_version != expected.runtime_abi_version {
            return Err(ExecutionContractError::RuntimeAbiMismatch);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionRequest {
    pub compatibility: ExecutionCompatibility,
    pub engine: ExecutionEngineId,
    pub profile: ExecutionProfileId,
    pub target: String,
    /// Source of truth for the new target pipeline. Legacy requests may omit it only during migration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_contract: Option<ExecutionTargetContract>,
    pub mir_path: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub required_features: Vec<ExecutionFeatureRequirement>,
    /// Inherits the host environment during program execution only when true.
    #[serde(default)]
    pub inherit_environment: bool,
    /// Wall-clock timeout for the program. An omitted value uses the policy default.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionTerminationKind {
    Exited,
    Signaled,
    TimedOut,
    Rejected,
    InternalFailure,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionDiagnostic {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub stage: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub details: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionStageTiming {
    pub stage: String,
    pub elapsed_ns: u64,
}

/// Common observations used to compare execution engines.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionOutcome {
    pub compatibility: ExecutionCompatibility,
    pub engine: ExecutionEngineId,
    pub profile: ExecutionProfileId,
    pub target: String,
    pub termination: ExecutionTerminationKind,
    pub exit_status: Option<i32>,
    #[serde(default)]
    pub signal: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    #[serde(default)]
    pub diagnostics: Vec<ExecutionDiagnostic>,
    #[serde(default)]
    pub audit: Vec<serde_json::Value>,
    #[serde(default)]
    pub timings: Vec<ExecutionStageTiming>,
    #[serde(default)]
    pub artifact_directory: Option<String>,
    #[serde(default)]
    pub cache_key: Option<String>,
    #[serde(default)]
    pub cache_status: ExecutionCacheStatus,
}

pub const EXECUTION_OUTCOME_V2_SCHEMA: &str = "reml.execution.outcome/2";

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionContentIdentity {
    #[serde(default)]
    pub logical_id: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionProvenanceV2 {
    #[serde(default)]
    pub source: ExecutionContentIdentity,
    #[serde(default)]
    pub mir: ExecutionContentIdentity,
    #[serde(default)]
    pub artifact: ExecutionContentIdentity,
    #[serde(default)]
    pub manifest: ExecutionContentIdentity,
    #[serde(default)]
    pub request: ExecutionContentIdentity,
    #[serde(default)]
    pub profile: ExecutionContentIdentity,
    #[serde(default)]
    pub effective_grant: ExecutionContentIdentity,
    #[serde(default)]
    pub correlation_id: Option<String>,
    #[serde(default)]
    pub stage_evidence: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionStreamCapture {
    #[serde(default)]
    pub limit_bytes: Option<u64>,
    #[serde(default)]
    pub captured_bytes: Option<u64>,
    #[serde(default)]
    pub discarded_bytes: Option<u64>,
    #[serde(default)]
    pub complete: Option<bool>,
}

impl ExecutionStreamCapture {
    pub fn unknown() -> Self {
        Self {
            limit_bytes: None,
            captured_bytes: None,
            discarded_bytes: None,
            complete: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionOutputCapture {
    pub policy: String,
    pub stdout: ExecutionStreamCapture,
    pub stderr: ExecutionStreamCapture,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionResourceContract {
    #[serde(default)]
    pub ceilings: BTreeMap<String, u64>,
    #[serde(default)]
    pub observations: BTreeMap<String, u64>,
    #[serde(default)]
    pub not_applicable: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionOutcomeV2 {
    pub schema: String,
    pub compatibility: ExecutionCompatibility,
    pub build_engine: ExecutionEngineId,
    pub execution_host: ExecutionHostProfile,
    pub profile: ExecutionProfileId,
    #[serde(default)]
    pub target_contract: Option<ExecutionTargetContract>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<ExecutionSelection>,
    pub termination: ExecutionTerminationKind,
    pub exit_status: Option<i32>,
    #[serde(default)]
    pub signal: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub output_capture: ExecutionOutputCapture,
    #[serde(default)]
    pub provenance: ExecutionProvenanceV2,
    #[serde(default)]
    pub resources: ExecutionResourceContract,
    #[serde(default)]
    pub diagnostics: Vec<ExecutionDiagnostic>,
    #[serde(default)]
    pub audit: Vec<serde_json::Value>,
    #[serde(default)]
    pub timings: Vec<ExecutionStageTiming>,
    #[serde(default)]
    pub cache_key: Option<String>,
    #[serde(default)]
    pub cache_status: ExecutionCacheStatus,
}

impl ExecutionOutcomeV2 {
    pub fn from_v1_unknown(outcome: &ExecutionOutcome) -> Self {
        Self {
            schema: EXECUTION_OUTCOME_V2_SCHEMA.into(),
            compatibility: outcome.compatibility.clone(),
            build_engine: outcome.engine,
            execution_host: ExecutionHostProfile::None,
            profile: outcome.profile,
            target_contract: None,
            selection: None,
            termination: outcome.termination,
            exit_status: outcome.exit_status,
            signal: outcome.signal,
            stdout: outcome.stdout.clone(),
            stderr: outcome.stderr.clone(),
            output_capture: ExecutionOutputCapture {
                policy: "unknown".into(),
                stdout: ExecutionStreamCapture::unknown(),
                stderr: ExecutionStreamCapture::unknown(),
            },
            provenance: ExecutionProvenanceV2::default(),
            resources: ExecutionResourceContract::default(),
            diagnostics: outcome.diagnostics.clone(),
            audit: outcome.audit.clone(),
            timings: outcome.timings.clone(),
            cache_key: outcome.cache_key.clone(),
            cache_status: outcome.cache_status,
        }
    }

    pub fn project_v1(&self) -> ExecutionOutcome {
        ExecutionOutcome {
            compatibility: self.compatibility.clone(),
            engine: self.build_engine,
            profile: self.profile,
            target: self
                .target_contract
                .as_ref()
                .map(|target| target.canonical_target.clone())
                .unwrap_or_else(|| "unknown".into()),
            termination: self.termination,
            exit_status: self.exit_status,
            signal: self.signal,
            stdout: self.stdout.clone(),
            stderr: self.stderr.clone(),
            diagnostics: self.diagnostics.clone(),
            audit: self.audit.clone(),
            timings: self.timings.clone(),
            artifact_directory: None,
            cache_key: self.cache_key.clone(),
            cache_status: self.cache_status,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionCacheStatus {
    #[default]
    Disabled,
    Hit,
    Miss,
    Rebuilt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecutionContractError {
    ContractVersionMismatch,
    CompilerVersionMismatch,
    MirSchemaMismatch,
    RuntimeAbiMismatch,
}

impl ExecutionContractError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::ContractVersionMismatch => "execution.contract.version_mismatch",
            Self::CompilerVersionMismatch => "execution.compiler.version_mismatch",
            Self::MirSchemaMismatch => "execution.mir.schema_unsupported",
            Self::RuntimeAbiMismatch => "execution.runtime.abi_mismatch",
        }
    }
}

/// Owner of the execution semantics for a MIR wire variant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MirSemanticDescriptor {
    pub node: &'static str,
    pub owner: &'static str,
    pub first_phase: &'static str,
    pub mir_engine: &'static str,
}

pub const MIR_EXECUTION_SEMANTICS: &[MirSemanticDescriptor] = &[
    MirSemanticDescriptor {
        node: "expr.as_cast",
        owner: "shared.numeric",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.format_call",
        owner: "shared.text",
        first_phase: "B4",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.block",
        owner: "shared.control",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.return",
        owner: "shared.control",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.propagate",
        owner: "shared.control",
        first_phase: "B4",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.panic",
        owner: "shared.control",
        first_phase: "B4",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.lambda",
        owner: "shared.closure",
        first_phase: "B3",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.rec",
        owner: "shared.closure",
        first_phase: "B3",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.match",
        owner: "shared.pattern",
        first_phase: "B3",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.call",
        owner: "shared.call",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.binary",
        owner: "shared.numeric",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.if_else",
        owner: "shared.control",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.perform_call",
        owner: "shared.effects",
        first_phase: "B6",
        mir_engine: "experimental",
    },
    MirSemanticDescriptor {
        node: "expr.handle",
        owner: "shared.effects",
        first_phase: "B6",
        mir_engine: "experimental",
    },
    MirSemanticDescriptor {
        node: "expr.resume",
        owner: "shared.effects",
        first_phase: "B6",
        mir_engine: "experimental",
    },
    MirSemanticDescriptor {
        node: "expr.effect_block",
        owner: "shared.effects",
        first_phase: "B6",
        mir_engine: "experimental",
    },
    MirSemanticDescriptor {
        node: "expr.async",
        owner: "shared.async",
        first_phase: "B6",
        mir_engine: "experimental",
    },
    MirSemanticDescriptor {
        node: "expr.await",
        owner: "shared.async",
        first_phase: "B6",
        mir_engine: "experimental",
    },
    MirSemanticDescriptor {
        node: "expr.unsafe",
        owner: "native.policy",
        first_phase: "B7",
        mir_engine: "unsupported",
    },
    MirSemanticDescriptor {
        node: "expr.asm",
        owner: "native.backend",
        first_phase: "A4",
        mir_engine: "unsupported",
    },
    MirSemanticDescriptor {
        node: "expr.llvm_ir",
        owner: "native.backend",
        first_phase: "A4",
        mir_engine: "unsupported",
    },
    MirSemanticDescriptor {
        node: "expr.field_access",
        owner: "shared.aggregate",
        first_phase: "B3",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.tuple_access",
        owner: "shared.aggregate",
        first_phase: "B3",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.tuple",
        owner: "shared.aggregate",
        first_phase: "B3",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.record",
        owner: "shared.aggregate",
        first_phase: "B3",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.index",
        owner: "shared.aggregate",
        first_phase: "B3",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.identifier",
        owner: "shared.values",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.literal",
        owner: "shared.values",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "expr.unknown",
        owner: "frontend",
        first_phase: "Phase 1",
        mir_engine: "reject",
    },
    MirSemanticDescriptor {
        node: "stmt.let",
        owner: "shared.control",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "stmt.expr",
        owner: "shared.control",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "stmt.assign",
        owner: "shared.control",
        first_phase: "B2",
        mir_engine: "required",
    },
    MirSemanticDescriptor {
        node: "stmt.defer",
        owner: "shared.cleanup",
        first_phase: "B4",
        mir_engine: "required",
    },
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuntimeOperationDescriptor {
    pub key: &'static str,
    pub symbol: &'static str,
}

/// Initial Wasm ownership classification for runtime symbols reachable from the compiler.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeSymbolTargetClass {
    PortableCore,
    WasiImport,
    NativeOnly,
    UnsupportedInitial,
}

pub const WASM_OBSERVE_RUNTIME_SYMBOLS: &[&str] =
    &["reml_wasm_log_event_v1", "reml_wasm_log_convenience_v1"];

pub const WASM_OBSERVE_VALUE_RUNTIME_SYMBOLS: &[&str] = &[
    "reml_wasm_log_field_v1",
    "reml_wasm_log_error_v1",
    "reml_wasm_log_json_string_v1",
    "reml_wasm_log_json_bool_v1",
    "reml_wasm_log_json_number_v1",
    "reml_wasm_log_diagnostic_from_string_v1",
    "reml_wasm_log_diagnostic_from_collect_error_v1",
];

/// Reports whether the initial WASI 0.2 guest bridge can resolve a runtime symbol.
///
/// `WasiImport` also covers future ownership. A symbol in that category may
/// still be unavailable for linking, in which case the backend emits a diagnostic and stops before linking.
pub fn initial_wasi_runtime_symbol_supported(symbol: &str) -> bool {
    matches!(
        symbol,
        "reml_print_str"
            | "reml_println_str"
            | "reml_eprintln_str"
            | "reml_wasi_print_str"
            | "reml_wasi_println_str"
            | "reml_wasi_eprintln_str"
            | "reml_std_io_print"
            | "reml_std_io_println"
            | "reml_std_io_eprintln"
            | "reml_std_io_read_stdin"
    )
}

pub const RUNTIME_OPERATIONS: &[RuntimeOperationDescriptor] =
    crate::stdlib::v3::CONCURRENCY_RUNTIME_OPERATIONS;

const CORE_RUNTIME_OPERATIONS: &[RuntimeOperationDescriptor] = &[RuntimeOperationDescriptor {
    key: GENERATOR_FROM_THUNK_KEY,
    symbol: "reml_generator_new",
}];

/// Runtime symbol allowed at JIT startup by the plugin capability.
pub const JIT_PLUGIN_BOOTSTRAP_SYMBOL: &str = "reml_std_system_runtime_bootstrap_plugin";

/// Internal runtime symbols that the JIT may always expose to compiler-generated wrappers.
/// Standard library direct-native and FFI symbols require a separate capability.
pub const JIT_CORE_RUNTIME_SYMBOLS: &[&str] = &[
    "reml_platform_env_mutation_callsite",
    "reml_platform_env_mutation_indirect_callsite",
    "reml_platform_env_remove_callable",
    "reml_platform_env_set_callable",
    "reml_generator_yield_owned",
    "panic",
    "reml_panic_generation",
    "reml_native_task_poll_cancellation_v1",
    "reml_panic_cleanup_enter",
    "reml_panic_keep_returned_error_v1",
    "reml_panic_cleanup_leave",
    "reml_panic_raise",
    "reml_panic_finish",
    "reml_effect_defer_push",
    "reml_effect_defer_pop",
    "reml_capture_launch_capabilities_v1",
    "reml_check_launch_capability_v1",
    "reml_release_launch_capabilities_v1",
    "reml_module_initialization_cycle",
    "mem_alloc",
    "mem_free",
    "inc_ref",
    "dec_ref",
    "reml_adt_new",
    "reml_adt_payload",
    "reml_adt_value_eq",
    "reml_array_from",
    "reml_array_get",
    "reml_array_get_propagating",
    "reml_array_length",
    "reml_array_slice",
    "reml_list_from_values_v1",
    "reml_list_index_propagating_v1",
    "reml_list_index_v1",
    "reml_list_slice_v1",
    "reml_std_collections_list_len",
    "reml_box_bool",
    "reml_box_char",
    "reml_box_float",
    "reml_box_i64",
    "reml_box_i64_shared",
    "reml_box_u64",
    "reml_box_string",
    "reml_call",
    "reml_call_propagating",
    "reml_call_with_layouts_v1",
    "reml_call_with_layouts_propagating_v1",
    "reml_call_with_owned_args_v1",
    "reml_closure_new_with_owned_args_v1",
    "reml_closure_new_with_typed_entry_v1",
    "reml_own_call_arg_v1",
    "reml_io_with_reader_propagating",
    "reml_io_with_writer_propagating",
    reml_mir::native_io::NativeIoMethod::Read.symbol(),
    reml_mir::native_io::NativeIoMethod::ReadExact.symbol(),
    reml_mir::native_io::NativeIoMethod::Write.symbol(),
    reml_mir::native_io::NativeIoMethod::Flush.symbol(),
    "reml_iter_fold_propagating",
    "reml_iter_try_fold_propagating",
    "reml_iter_try_collect_propagating",
    "reml_iter_collect_list_propagating",
    "reml_iter_collect_set_propagating",
    "reml_iter_collect_map_propagating",
    "reml_iter_collect_table_propagating_v2",
    "reml_std_collections_map_empty_map",
    "reml_std_collections_set_empty_set",
    "reml_std_collections_set_retain_v1",
    "reml_std_collections_set_release_v1",
    "reml_cast_float_to_float_checked",
    "reml_cast_float_to_int_checked",
    "reml_cast_int_checked",
    "reml_cast_int_to_char_checked",
    "reml_cast_int_to_float_checked",
    "reml_cast_to_bool_from_float",
    "reml_cast_to_bool_from_int",
    "reml_closure_new",
    "reml_closure_bind_creator_layouts_v1",
    "reml_closure_new_with_creator_layouts_v1",
    "reml_closure_new_with_layouts_v1",
    "reml_ctor_payload_Err",
    "reml_ctor_payload_Ok",
    "Result_u002Eis_ok",
    "Result_u002Eis_err",
    "reml_take_ctor_payload_Ok",
    "reml_take_ctor_payload_Some",
    "reml_option_payload",
    "reml_option_some",
    "reml_effect_handle_run",
    "reml_effect_stack_pop",
    "reml_effect_stack_push",
    "reml_effect_stack_set_stack_base",
    "reml_stdio_exit_status",
    "reml_field_access",
    "reml_record_pattern_field",
    "reml_index_access",
    "reml_int_add_checked",
    "reml_int_sub_checked",
    "reml_int_mul_checked",
    "reml_int_div_checked",
    "reml_int_rem_checked",
    "reml_fixed_int_checked",
    "reml_float_powi_f32_v1",
    "reml_float_powi_f64_v1",
    "reml_fixed_int_propagating",
    "reml_cast_int_propagating",
    "reml_cast_float_to_int_propagating",
    "reml_cast_int_to_char_propagating",
    "reml_is_ctor_Err",
    "reml_is_ctor_Ok",
    "reml_is_ctor_tag",
    "reml_match_check",
    "reml_perform1",
    "reml_println_str",
    "reml_print_str",
    "reml_eprintln_str",
    "reml_raw_layout_bundle_new_v2",
    "reml_raw_layout_bundle_set_v2",
    "reml_raw_layout_bundle_get_v2",
    "reml_raw_layout_bundle_copy_v2",
    "reml_record_from",
    "reml_pattern_table_match",
    "reml_pattern_table_match_boxed",
    "reml_source_metadata_register_adt",
    "reml_source_metadata_register_record",
    "reml_source_metadata_register_variant",
    "reml_resume_invoke",
    "reml_resume_trampoline",
    "reml_std_errors_diagnostic_from_error_closure_v1",
    "reml_std_errors_diagnostic_from_error_v1",
    "reml_std_concurrency_task_resume_return_if_needed",
    "reml_str_concat",
    "reml_str_concat_parts",
    "reml_text_scalar_slice_propagating",
    "reml_text_scalar_slice_from_propagating",
    "reml_string_retain",
    "reml_string_release",
    "string_eq",
    "string_compare",
    "reml_tuple_from",
    "reml_tuple_get",
    "reml_unbox_bool",
    "reml_unbox_char",
    "reml_unbox_float",
    "reml_unbox_i64",
    "reml_unbox_string",
    "reml_std_parse_comment_block_v1",
    "reml_std_parse_comment_line_v1",
    "reml_std_parse_and_then",
    "reml_std_parse_diagnostics_first_message",
    "reml_std_parse_eof",
    "reml_std_parse_identifier_v1",
    "reml_std_parse_int10_v1",
    "reml_std_parse_keyword",
    "reml_std_parse_many",
    "reml_std_parse_map",
    "reml_std_parse_or",
    "reml_std_parse_ok_value",
    "reml_std_parse_parser_retain",
    "reml_std_parse_rule",
    "reml_std_parse_run",
    "reml_std_parse_run_config_default",
    "reml_std_parse_skip_l",
    "reml_std_parse_skip_many_v1",
    "reml_std_parse_skip_r",
    "reml_std_parse_string_lit_v1",
    "reml_std_parse_symbol",
    "reml_std_parse_token_v1",
    "reml_std_parse_then",
    "reml_std_parse_whitespace_v1",
];

/// Rust ABI shared by portable checked `std.math` lowering on Darwin and WASI.
pub const PORTABLE_MATH_RUNTIME_SYMBOLS: &[&str] = &[
    "reml_std_math_abs_i64_v1",
    "reml_std_math_abs_f64_v1",
    "reml_std_math_checked_add_fixed_v1",
    "reml_std_math_checked_clamp_v1",
    "reml_std_math_checked_add_i64_v1",
    "reml_std_math_checked_add_u64_v1",
    "reml_std_math_checked_sub_fixed_v1",
    "reml_std_math_checked_sub_i64_v1",
    "reml_std_math_checked_sub_u64_v1",
    "reml_std_math_checked_mul_fixed_v1",
    "reml_std_math_checked_mul_i64_v1",
    "reml_std_math_checked_mul_u64_v1",
    "reml_std_math_checked_div_fixed_v1",
    "reml_std_math_checked_div_i64_v1",
    "reml_std_math_checked_div_u64_v1",
    "reml_std_math_try_from_i64_v1",
    "reml_std_math_try_from_u64_v1",
    "reml_std_math_try_from_f64_v1",
    "reml_std_math_round_into_f64_v1",
    "reml_std_math_cos_f64_v1",
    "reml_std_math_exp_f64_v1",
    "reml_std_math_log_f64_v1",
    "reml_std_math_max_i64_v1",
    "reml_std_math_max_u64_v1",
    "reml_std_math_max_f64_v1",
    "reml_std_math_min_i64_v1",
    "reml_std_math_min_u64_v1",
    "reml_std_math_min_f64_v1",
    "reml_std_math_pow_i64_v1",
    "reml_std_math_pow_u64_v1",
    "reml_std_math_pow_f64_v1",
    "reml_std_math_saturating_add_i64_v1",
    "reml_std_math_saturating_add_u64_v1",
    "reml_std_math_saturating_sub_i64_v1",
    "reml_std_math_saturating_sub_u64_v1",
    "reml_std_math_sign_i64_v1",
    "reml_std_math_sign_f64_v1",
    "reml_std_math_sin_f64_v1",
    "reml_std_math_sqrt_f64_v1",
    "reml_std_math_tan_f64_v1",
    "reml_std_math_wrapping_add_i64_v1",
    "reml_std_math_wrapping_add_u64_v1",
];

/// Runtime ABI declared by custom `std.parse` lowering in the LLVM backend.
/// The JIT policy and provider retention share these compiler-generated symbols outside the direct-native catalog.
pub const JIT_PARSE_LOWERING_RUNTIME_SYMBOLS: &[&str] = &[
    "reml_private_parse_record_first_message_v1",
    "reml_private_parse_result_recovered_v1",
    "reml_private_parse_run_with_span_v1",
    "reml_std_parse_lexer_output_drop_v1",
    "reml_std_parse_lexer_output_retain_v1",
    "reml_std_parse_parse_limits_release_v1",
    "reml_std_parse_parse_limits_retain_v1",
    "reml_std_parse_parser_release",
    "reml_std_parse_result_release",
    "reml_std_parse_result_retain",
    "reml_std_parse_run_config_release_v1",
    "reml_option_is_none_value",
    "reml_std_text_as_bytes",
    "reml_std_text_bytes_decode_utf8",
    "reml_std_parse_attempt",
    "reml_std_parse_between",
    "reml_std_parse_bol_v1",
    "reml_std_parse_chainl1",
    "reml_std_parse_chainr1",
    "reml_std_parse_char",
    "reml_std_parse_char_lit_v1",
    "reml_std_parse_choice",
    "reml_std_parse_choice_from_array_v1",
    "reml_std_parse_choice_from_list_v2",
    "reml_std_parse_column_v1",
    "reml_std_parse_config_lexeme_v1",
    "reml_std_parse_config_symbol_v1",
    "reml_std_parse_config_trivia_v1",
    "reml_std_parse_cut",
    "reml_std_parse_cut_here",
    "reml_std_parse_do_notation",
    "reml_std_parse_eol_v1",
    "reml_std_parse_expect_keyword",
    "reml_std_parse_expect_symbol",
    "reml_std_parse_fail",
    "reml_std_parse_fail_error",
    "reml_std_parse_fail_with_expectations",
    "reml_std_parse_float_v1",
    "reml_std_parse_forbid_bidi_controls_v1",
    "reml_std_parse_grapheme_v1",
    "reml_std_parse_hspace0_v1",
    "reml_std_parse_hspace1_v1",
    "reml_std_parse_indent_eq_v1",
    "reml_std_parse_indent_gt_v1",
    "reml_std_parse_int_auto_v1",
    "reml_std_parse_int_v1",
    "reml_std_parse_layout_token",
    "reml_std_parse_layout_v1",
    "reml_std_parse_lexeme",
    "reml_std_parse_line_ending_v1",
    "reml_std_parse_many1",
    "reml_std_parse_many_till",
    "reml_std_parse_map_unit",
    "reml_std_parse_none_of_v1",
    "reml_std_parse_one_of_v1",
    "reml_std_parse_opbuilder_build",
    "reml_std_parse_opbuilder_level",
    "reml_std_parse_opbuilder_new",
    "reml_std_parse_panic_block",
    "reml_std_parse_parse_u64",
    "reml_std_parse_peek_v1",
    "reml_std_parse_position",
    "reml_std_parse_precedence",
    "reml_std_parse_precedence_build",
    "reml_std_parse_precedence_level",
    "reml_std_parse_recover",
    "reml_std_parse_recover_with_context",
    "reml_std_parse_recover_with_default",
    "reml_std_parse_recover_with_insert",
    "reml_std_parse_require_nfc",
    "reml_std_parse_result_span",
    "reml_std_parse_run_config_builder",
    "reml_std_parse_run_partial",
    "reml_std_parse_satisfy_v1",
    "reml_std_parse_sep_by1",
    "reml_std_parse_spaces0_v1",
    "reml_std_parse_span_empty",
    "reml_std_parse_span_new",
    "reml_std_parse_spanned",
    "reml_std_parse_string_case_insensitive",
    "reml_std_parse_string_multiline_v1",
    "reml_std_parse_string_raw_hash_v1",
    "reml_std_parse_string_raw_v1",
    "reml_std_parse_string_v1",
    "reml_std_parse_sync_to",
    "reml_std_parse_take_codepoints_v1",
    "reml_std_parse_take_v1",
    "reml_std_parse_take_while1_v1",
    "reml_std_parse_take_while_v1",
    "reml_std_parse_till_v1",
    "reml_std_parse_trace",
    "reml_std_parse_trim_v1",
    "reml_std_parse_unicode_category_v1",
    "reml_std_parse_unicode_property_v1",
    "reml_std_parse_unicode_script_v1",
    "reml_std_parse_vspace0_v1",
    "reml_std_parse_warn_confusable",
];

/// Default JIT runtime symbols, including the canonical `RuntimeCallId` manifest.
pub fn jit_runtime_symbols() -> impl Iterator<Item = &'static str> {
    JIT_CORE_RUNTIME_SYMBOLS
        .iter()
        .copied()
        .chain(JIT_PARSE_LOWERING_RUNTIME_SYMBOLS.iter().copied())
        .chain(
            PORTABLE_MATH_RUNTIME_SYMBOLS
                .iter()
                .copied()
                .filter(|symbol| symbol.starts_with("reml_std_math_checked_")),
        )
        .chain(
            RUNTIME_OPERATIONS
                .iter()
                .chain(CORE_RUNTIME_OPERATIONS)
                .map(|operation| operation.symbol),
        )
        .chain(
            contract_direct_native_symbols()
                .iter()
                .map(|(_, symbol)| *symbol),
        )
}

pub const JIT_PROVIDER_IMAGE_SCHEMA: &str = "reml.execution.jit-provider-image/1";

/// Unique selection of direct `std.parse` providers to register with the JIT image.
///
/// The JIT loader uses this contract to avoid registering both a stub and an implementation
/// for the same symbol, regardless of AOT linker archive extraction order.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct JitProviderImageEntry {
    pub schema: String,
    pub logical_operation: String,
    pub symbol: String,
    pub artifact: crate::stdlib::v3::ArtifactKind,
    pub target: String,
    pub strength: crate::stdlib::v3::ArtifactProviderStrength,
    pub abi_variant: String,
    pub source_owner: String,
    pub dispose_owner: String,
}

pub fn jit_std_parse_provider_image() -> Result<Vec<JitProviderImageEntry>, String> {
    let contract = crate::stdlib::v3::authored_contract();
    let surfaces = contract
        .surfaces
        .iter()
        .map(|surface| (&surface.key, surface.canonical_path.as_str()))
        .collect::<BTreeMap<_, _>>();
    let abis = contract
        .artifact_abis
        .iter()
        .map(|abi| (&abi.abi_key, abi))
        .collect::<BTreeMap<_, _>>();
    let mut entries = Vec::new();
    for execution in &contract.execution {
        let crate::stdlib::v3::ExecutionRouteV3::DirectNative { abi_key } = &execution.route else {
            continue;
        };
        let Some(path) = surfaces.get(&execution.surface_key).copied() else {
            return Err(format!(
                "JIT provider surface missing: {:?}",
                execution.surface_key
            ));
        };
        if !path.starts_with("std.parse.") {
            continue;
        }
        let abi = abis
            .get(abi_key)
            .ok_or_else(|| format!("JIT provider ABI missing: {abi_key:?}"))?;
        let canonical = abi
            .providers
            .iter()
            .filter(|provider| provider.role == crate::stdlib::v3::ProviderRole::Canonical)
            .collect::<Vec<_>>();
        if canonical.len() != 1 {
            return Err(format!(
                "JIT provider must have exactly one canonical owner: {path} count={}",
                canonical.len()
            ));
        }
        let provider = canonical[0];
        entries.push(JitProviderImageEntry {
            schema: JIT_PROVIDER_IMAGE_SCHEMA.into(),
            logical_operation: path.into(),
            symbol: provider.symbol.clone(),
            artifact: provider.artifact,
            target: provider.target.clone(),
            strength: provider.strength,
            abi_variant: provider.abi_variant.clone(),
            source_owner: provider.source_owner.clone(),
            dispose_owner: abi.runtime_owner.clone(),
        });
    }
    entries.sort_by(|left, right| left.symbol.cmp(&right.symbol));
    validate_jit_provider_image(&entries)?;
    Ok(entries)
}

pub fn validate_jit_provider_image(entries: &[JitProviderImageEntry]) -> Result<(), String> {
    let mut symbols = BTreeSet::new();
    for entry in entries {
        if entry.schema != JIT_PROVIDER_IMAGE_SCHEMA {
            return Err(format!("JIT provider schema mismatch: {}", entry.symbol));
        }
        if entry.target != "native"
            || entry.abi_variant.is_empty()
            || entry.source_owner.is_empty()
            || entry.dispose_owner.is_empty()
        {
            return Err(format!(
                "JIT provider metadata incomplete: {}",
                entry.symbol
            ));
        }
        if !symbols.insert(entry.symbol.as_str()) {
            return Err(format!("JIT provider symbol duplicate: {}", entry.symbol));
        }
    }
    Ok(())
}

/// Classifies runtime symbols from the shared compiler registry for Wasm guest policy.
pub fn runtime_symbol_target_class(symbol: &str) -> Option<RuntimeSymbolTargetClass> {
    if WASM_OBSERVE_RUNTIME_SYMBOLS.contains(&symbol)
        || WASM_OBSERVE_VALUE_RUNTIME_SYMBOLS.contains(&symbol)
    {
        return Some(RuntimeSymbolTargetClass::PortableCore);
    }
    // Wasm uses guest carriers for these native runtime operations.
    if matches!(
        symbol,
        "reml_platform_env_mutation_callsite"
            | "reml_platform_env_mutation_indirect_callsite"
            | "reml_platform_env_remove_callable"
            | "reml_platform_env_set_callable"
            | "reml_generator_new"
            | "reml_generator_yield_owned"
            | "reml_std_collections_map_empty_map"
            | "reml_std_collections_set_empty_set"
            | "reml_std_collections_set_retain_v1"
            | "reml_std_collections_set_release_v1"
            | "reml_native_task_poll_cancellation_v1"
            | "reml_call_with_owned_args_v1"
            | "reml_closure_new_with_owned_args_v1"
            | "reml_closure_new_with_typed_entry_v1"
            | "reml_own_call_arg_v1"
            | "Result_u002Eis_ok"
            | "Result_u002Eis_err"
            | "reml_std_log_event_v1"
            | "reml_std_log_field_v1"
            | "reml_std_log_error_v1"
            | "reml_string_retain"
            | "reml_string_release"
            | "reml_private_parse_record_first_message_v1"
            | "reml_private_parse_result_recovered_v1"
            | "reml_private_parse_run_with_span_v1"
            | "reml_std_parse_lexer_output_drop_v1"
            | "reml_std_parse_lexer_output_retain_v1"
            | "reml_std_parse_parse_limits_release_v1"
            | "reml_std_parse_parse_limits_retain_v1"
            | "reml_std_parse_result_release"
            | "reml_std_parse_result_retain"
            | "reml_std_parse_run_config_release_v1"
    ) || symbol == reml_mir::native_io::NativeIoMethod::Read.symbol()
        || symbol == reml_mir::native_io::NativeIoMethod::ReadExact.symbol()
        || symbol == reml_mir::native_io::NativeIoMethod::Write.symbol()
        || symbol == reml_mir::native_io::NativeIoMethod::Flush.symbol()
    {
        return Some(RuntimeSymbolTargetClass::NativeOnly);
    }
    // These operations use native value layouts.
    if matches!(
        symbol,
        "reml_adt_value_eq"
            | "reml_source_metadata_register_variant"
            | "reml_text_scalar_slice_propagating"
            | "reml_text_scalar_slice_from_propagating"
    ) {
        return Some(RuntimeSymbolTargetClass::NativeOnly);
    }
    if matches!(
        symbol,
        "reml_iter_collect_table_propagating_v2"
            | "reml_iter_collect_table_typed_v2"
            | "reml_table_new_typed_v2"
            | "reml_std_text_utf8_decode_lossy_v1"
            | "reml_std_text_utf8_decode_v1"
            | "reml_std_text_utf8_encode_v1"
            | "reml_std_parse_stream_cancel_owned_v3"
            | "reml_std_parse_stream_cancel_v2_owned_v3"
            | "reml_std_parse_stream_feeder_error_v2_owned_v3"
            | "reml_std_parse_stream_finish_owned_v3"
            | "reml_std_parse_stream_finish_v2_owned_v3"
            | "reml_std_parse_choice_from_list_v2"
    ) {
        return Some(RuntimeSymbolTargetClass::UnsupportedInitial);
    }
    if matches!(
        symbol,
        "reml_wasi_print_str"
            | "reml_wasi_println_str"
            | "reml_wasi_eprintln_str"
            | "reml_std_io_print"
            | "reml_std_io_println"
            | "reml_std_io_eprintln"
            | "reml_std_io_read_stdin"
    ) {
        return Some(RuntimeSymbolTargetClass::WasiImport);
    }
    if matches!(
        symbol,
        "reml_set_type_tag"
            | "reml_get_type_tag"
            | "reml_wasm_panic_finish_v1"
            | "reml_wasm_panic_report_v1"
            | "reml_wasm_prepare_launch_grants_v1"
            | "reml_wasm_seal_launch_grants_v1"
            | "reml_wasm_check_launch_capability_v1"
    ) || symbol.starts_with("reml_is_ctor_")
        || symbol.starts_with("reml_ctor_payload_")
        || symbol.starts_with("reml_take_ctor_payload_")
    {
        return Some(RuntimeSymbolTargetClass::PortableCore);
    }
    if JIT_CORE_RUNTIME_SYMBOLS.contains(&symbol)
        || JIT_PARSE_LOWERING_RUNTIME_SYMBOLS.contains(&symbol)
        || PORTABLE_MATH_RUNTIME_SYMBOLS.contains(&symbol)
    {
        return Some(
            if matches!(
                symbol,
                "reml_print_str" | "reml_println_str" | "reml_eprintln_str"
            ) {
                RuntimeSymbolTargetClass::WasiImport
            } else if symbol.starts_with("reml_std_concurrency_") {
                RuntimeSymbolTargetClass::UnsupportedInitial
            } else {
                RuntimeSymbolTargetClass::PortableCore
            },
        );
    }
    if RUNTIME_OPERATIONS
        .iter()
        .any(|operation| operation.symbol == symbol)
    {
        return Some(RuntimeSymbolTargetClass::UnsupportedInitial);
    }
    contract_direct_native_symbols()
        .iter()
        .find(|(_, candidate)| *candidate == symbol)
        .and_then(|(path, _)| StdApiTargetAvailability::for_source_path(path))
        .map(|availability| match availability {
            StdApiTargetAvailability::Pure => RuntimeSymbolTargetClass::PortableCore,
            StdApiTargetAvailability::WasiP2 => RuntimeSymbolTargetClass::WasiImport,
            StdApiTargetAvailability::NativeOnly => RuntimeSymbolTargetClass::NativeOnly,
            StdApiTargetAvailability::UnsupportedInitial => {
                RuntimeSymbolTargetClass::UnsupportedInitial
            }
        })
}

pub fn runtime_operation(id: RuntimeCallId) -> Option<&'static RuntimeOperationDescriptor> {
    RUNTIME_OPERATIONS
        .iter()
        .chain(CORE_RUNTIME_OPERATIONS)
        .find(|entry| RuntimeCallId::from_manifest_key(entry.key) == id)
}

fn contract_direct_native_symbols() -> &'static [(&'static str, &'static str)] {
    static SYMBOLS: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    SYMBOLS.get_or_init(|| {
        let contract = crate::stdlib::v3::authored_contract();
        let surfaces = contract
            .surfaces
            .iter()
            .map(|surface| (&surface.key, surface.canonical_path.as_str()))
            .collect::<BTreeMap<_, _>>();
        let abis = contract
            .artifact_abis
            .iter()
            .map(|abi| (&abi.abi_key, abi))
            .collect::<BTreeMap<_, _>>();
        contract
            .execution
            .iter()
            .filter_map(|execution| {
                let crate::stdlib::v3::ExecutionRouteV3::DirectNative { abi_key } =
                    &execution.route
                else {
                    return None;
                };
                let path = *surfaces.get(&execution.surface_key)?;
                let abi = abis.get(abi_key)?;
                let provider = abi.providers.iter().find(|provider| {
                    matches!(
                        provider.role,
                        crate::stdlib::v3::ProviderRole::Canonical
                            | crate::stdlib::v3::ProviderRole::Internal
                    )
                })?;
                Some((
                    Box::leak(path.to_owned().into_boxed_str()) as &'static str,
                    Box::leak(provider.symbol.clone().into_boxed_str()) as &'static str,
                ))
            })
            .collect()
    })
}

pub fn direct_native_symbol(id: StdApiId) -> Option<&'static str> {
    contract_direct_native_symbols()
        .iter()
        .find_map(|(path, symbol)| (StdApiId::from_canonical_path(path) == id).then_some(*symbol))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn authoring_feature_capabilities_are_unique_and_report_engine_support() {
        let mut ids = BTreeSet::new();
        for contract in EXECUTION_FEATURE_CAPABILITIES {
            assert!(ids.insert(contract.id), "duplicate feature {}", contract.id);
            assert!(contract.version > 0);
        }
        let jit = execution_feature_capabilities(ExecutionEngineId::LlvmJit);
        assert_eq!(jit.len(), EXECUTION_FEATURE_CAPABILITIES.len());
        assert_eq!(
            jit.iter()
                .find(|capability| capability.id == "value.parser.handle.v1")
                .map(|capability| capability.support),
            Some(ExecutionFeatureSupportLevel::Supported)
        );
    }

    #[test]
    fn descriptor_v2_derives_support_from_problems_and_preserves_v1_error_code() {
        let descriptor = ExecutionEngineDescriptorV2 {
            engine: ExecutionEngineId::LlvmJit,
            profiles: vec![ExecutionProfileId::Normal],
            required_capabilities: vec!["jit".into()],
            feature_capabilities: Vec::new(),
            debug_supported: false,
            trace_supported: false,
            artifact_kinds: vec!["llvm_ir".into()],
            debug_adapter: None,
            availability_problems: vec![ExecutionAvailabilityProblem {
                phase: ExecutionAvailabilityPhase::ExecutorDiscovery,
                code: "execution.jit.executor_unavailable".into(),
                component: "reml_orc_executor".into(),
                message: "executor missing".into(),
                required: Some("self-check".into()),
                actual: Some("not-found".into()),
            }],
        };
        assert_eq!(
            descriptor.support(),
            ExecutionEngineSupportLevel::Unavailable
        );
        assert!(!descriptor.run_supported());
        let v1 = descriptor.project_v1();
        assert_eq!(
            v1.unavailable_code.as_deref(),
            Some("execution.jit.executor_unavailable")
        );
    }

    #[test]
    fn outcome_v1_to_v2_leaves_missing_identity_unknown() {
        let v1 = ExecutionOutcome {
            compatibility: ExecutionCompatibility::current("0.0.0"),
            engine: ExecutionEngineId::Aot,
            profile: ExecutionProfileId::Normal,
            target: "wasm32-wasip2".into(),
            termination: ExecutionTerminationKind::Exited,
            exit_status: Some(0),
            signal: None,
            stdout: "ok".into(),
            stderr: String::new(),
            diagnostics: Vec::new(),
            audit: Vec::new(),
            timings: Vec::new(),
            artifact_directory: None,
            cache_key: None,
            cache_status: ExecutionCacheStatus::Disabled,
        };
        let v2 = ExecutionOutcomeV2::from_v1_unknown(&v1);
        assert_eq!(v2.schema, EXECUTION_OUTCOME_V2_SCHEMA);
        assert_eq!(v2.execution_host, ExecutionHostProfile::None);
        assert!(v2.target_contract.is_none());
        assert!(v2.provenance.artifact.sha256.is_none());
        assert_eq!(v2.output_capture.stdout.complete, None);
        assert_eq!(v2.project_v1().target, "unknown");
    }

    #[test]
    fn feature_requirements_reject_unknown_features_and_unsupported_versions_or_engines() {
        let requirement = |id: &str, min_version| ExecutionFeatureRequirement {
            id: id.into(),
            min_version,
        };
        assert!(validate_execution_feature_requirements(
            ExecutionEngineId::Aot,
            &[requirement("value.parser.handle.v1", 1)]
        )
        .is_ok());
        let unsupported = validate_execution_feature_requirements(
            ExecutionEngineId::Aot,
            &[requirement("execution.recursion.budget.v1", 1)],
        )
        .unwrap_err();
        assert_eq!(unsupported.code, "execution.feature.unsupported");
        assert_eq!(
            unsupported.diagnostic_details(ExecutionEngineId::Aot),
            BTreeMap::from([
                ("available_version".into(), serde_json::json!(1)),
                ("engine".into(), serde_json::json!("aot")),
                (
                    "feature".into(),
                    serde_json::json!("execution.recursion.budget.v1")
                ),
                ("required_version".into(), serde_json::json!(1)),
                ("support".into(), serde_json::json!("unsupported")),
            ])
        );
        assert_eq!(
            validate_execution_feature_requirements(
                ExecutionEngineId::Aot,
                &[requirement("value.parser.handle.v1", 2)]
            )
            .unwrap_err()
            .code,
            "execution.feature.version_unsupported"
        );
        assert_eq!(
            validate_execution_feature_requirements(
                ExecutionEngineId::Aot,
                &[requirement("unknown.feature", 1)]
            )
            .unwrap_err()
            .code,
            "execution.feature.unknown"
        );
    }

    #[test]
    fn source_value_metadata_validates_runtime_tags_and_field_slots_by_name() {
        let record = ExecutionValueMetadataContract {
            schema: EXECUTION_VALUE_METADATA_SCHEMA.into(),
            type_name: "Token".into(),
            kind: ExecutionValueMetadataKind::Record,
            source_fields: vec![
                ExecutionSourceFieldMetadata {
                    name: "kind".into(),
                    source_index: 0,
                },
                ExecutionSourceFieldMetadata {
                    name: "span".into(),
                    source_index: 1,
                },
            ],
            source_constructors: Vec::new(),
            runtime_field_slots: BTreeMap::from([("kind".into(), 0), ("span".into(), 1)]),
            runtime_constructor_tags: BTreeMap::new(),
        };
        assert_eq!(record.validate(), Ok(()));

        let mut duplicate_slot = record.clone();
        duplicate_slot.runtime_field_slots.insert("span".into(), 0);
        assert_eq!(
            duplicate_slot.validate(),
            Err("execution.value_metadata.field_slot_duplicate")
        );

        let adt = ExecutionValueMetadataContract {
            schema: EXECUTION_VALUE_METADATA_SCHEMA.into(),
            type_name: "Expr".into(),
            kind: ExecutionValueMetadataKind::Adt,
            source_fields: Vec::new(),
            source_constructors: vec![
                ExecutionSourceConstructorMetadata {
                    name: "Int".into(),
                    source_index: 0,
                    fields: Vec::new(),
                },
                ExecutionSourceConstructorMetadata {
                    name: "Add".into(),
                    source_index: 1,
                    fields: Vec::new(),
                },
            ],
            runtime_field_slots: BTreeMap::new(),
            runtime_constructor_tags: BTreeMap::from([("Int".into(), 0), ("Add".into(), 1)]),
        };
        assert_eq!(adt.validate(), Ok(()));
    }

    #[test]
    fn migrated_text_and_list_apis_resolve_via_direct_native_contract() {
        assert_eq!(
            direct_native_symbol(StdApiId::from_canonical_path("std.text.append")),
            Some("reml_std_text_append_v1")
        );
        assert_eq!(
            direct_native_symbol(StdApiId::from_canonical_path("base.builtin.list.empty")),
            Some("reml_std_collections_list_empty")
        );
    }

    #[test]
    fn direct_native_symbols_cover_parse_apis_used_by_language_samples() {
        assert_eq!(contract_direct_native_symbols().len(), 796);
        for path in ["std.parse.parse_f64", "std.parse.parse_i64"] {
            assert!(
                direct_native_symbol(StdApiId::from_canonical_path(path)).is_some(),
                "{path}"
            );
        }
    }

    #[test]
    fn compatibility_checks_reject_mismatches_at_every_version_boundary() {
        let expected = ExecutionCompatibility::current("0.0.0");
        for (mut actual, code) in [
            (
                ExecutionCompatibility {
                    contract_version: "bad".into(),
                    ..expected.clone()
                },
                "execution.contract.version_mismatch",
            ),
            (
                ExecutionCompatibility {
                    compiler_version: "bad".into(),
                    ..expected.clone()
                },
                "execution.compiler.version_mismatch",
            ),
            (
                ExecutionCompatibility {
                    mir_schema_version: "bad".into(),
                    ..expected.clone()
                },
                "execution.mir.schema_unsupported",
            ),
            (
                ExecutionCompatibility {
                    runtime_abi_version: 1,
                    ..expected.clone()
                },
                "execution.runtime.abi_mismatch",
            ),
        ] {
            assert_eq!(actual.validate_against(&expected).unwrap_err().code(), code);
            actual = expected.clone();
            assert!(actual.validate_against(&expected).is_ok());
        }
    }

    #[test]
    fn mir_semantics_manifest_has_unique_nodes_with_complete_classification() {
        let mut nodes = BTreeSet::new();
        for entry in MIR_EXECUTION_SEMANTICS {
            assert!(nodes.insert(entry.node), "duplicate {}", entry.node);
            assert!(!entry.owner.is_empty());
            assert!(!entry.first_phase.is_empty());
            assert!(!entry.mir_engine.is_empty());
        }
        assert_eq!(nodes.len(), 33);
    }

    #[test]
    fn runtime_operations_and_native_symbols_resolve_from_canonical_keys() {
        for operation in RUNTIME_OPERATIONS {
            assert_eq!(
                runtime_operation(RuntimeCallId::from_manifest_key(operation.key)),
                Some(operation)
            );
        }
        for (path, symbol) in contract_direct_native_symbols() {
            assert_eq!(
                direct_native_symbol(StdApiId::from_canonical_path(path)),
                Some(*symbol)
            );
        }
    }

    #[test]
    fn jit_std_parse_provider_image_selects_unique_owners_for_supported_symbols() {
        let image = jit_std_parse_provider_image().expect("JIT std.parse provider image");
        assert_eq!(image.len(), 79);
        assert_eq!(
            image
                .iter()
                .filter(|entry| {
                    entry.strength == crate::stdlib::v3::ArtifactProviderStrength::StrongRust
                        && entry.artifact == crate::stdlib::v3::ArtifactKind::RustStaticlib
                })
                .count(),
            78
        );
        assert_eq!(
            image
                .iter()
                .filter(|entry| {
                    entry.strength == crate::stdlib::v3::ArtifactProviderStrength::StrongC
                        && entry.artifact == crate::stdlib::v3::ArtifactKind::NativeArchive
                })
                .count(),
            1
        );
        assert!(image.iter().all(|entry| {
            entry.schema == JIT_PROVIDER_IMAGE_SCHEMA
                && entry.target == "native"
                && !entry.source_owner.is_empty()
                && !entry.dispose_owner.is_empty()
        }));
        assert_eq!(
            image
                .iter()
                .map(|entry| entry.symbol.as_str())
                .collect::<BTreeSet<_>>()
                .len(),
            image.len()
        );
    }

    #[test]
    fn jit_provider_image_rejects_duplicate_symbols_and_missing_metadata() {
        let image = jit_std_parse_provider_image().expect("JIT std.parse provider image");
        let mut duplicate = image.clone();
        duplicate.push(image[0].clone());
        assert!(validate_jit_provider_image(&duplicate)
            .unwrap_err()
            .starts_with("JIT provider symbol duplicate:"));

        let mut missing = image;
        missing[0].dispose_owner.clear();
        assert!(validate_jit_provider_image(&missing)
            .unwrap_err()
            .starts_with("JIT provider metadata incomplete:"));
    }

    #[test]
    fn initial_wasm_classifies_every_compiler_reachable_runtime_symbol() {
        let mut unique = BTreeSet::new();
        for symbol in jit_runtime_symbols() {
            if unique.insert(symbol) {
                assert!(
                    runtime_symbol_target_class(symbol).is_some(),
                    "unclassified runtime symbol: {symbol}"
                );
            }
        }
        assert!(unique.len() > 100);
        for symbol in [
            "reml_native_task_poll_cancellation_v1",
            reml_mir::native_io::NativeIoMethod::ReadExact.symbol(),
            reml_mir::native_io::NativeIoMethod::Flush.symbol(),
        ] {
            assert!(unique.contains(symbol));
            assert_eq!(
                runtime_symbol_target_class(symbol),
                Some(RuntimeSymbolTargetClass::NativeOnly),
            );
        }
        assert_eq!(
            runtime_symbol_target_class("reml_std_interop_c_dsl_bind_library_v2"),
            Some(RuntimeSymbolTargetClass::NativeOnly)
        );
        assert_eq!(
            runtime_symbol_target_class("reml_std_io_open"),
            Some(RuntimeSymbolTargetClass::UnsupportedInitial),
            "std.io.open is native-connected but must fail closed on the initial Wasm target"
        );
        assert_eq!(
            runtime_symbol_target_class("reml_wasi_println_str"),
            Some(RuntimeSymbolTargetClass::WasiImport)
        );
        assert_eq!(
            runtime_symbol_target_class("reml_std_parse_run"),
            Some(RuntimeSymbolTargetClass::PortableCore)
        );
        assert_eq!(
            runtime_symbol_target_class("reml_take_ctor_payload_Ok"),
            Some(RuntimeSymbolTargetClass::PortableCore),
            "Result propagation must keep its consuming payload helper available to portable targets"
        );
        for symbol in ["string_eq", "string_compare"] {
            assert_eq!(
                runtime_symbol_target_class(symbol),
                Some(RuntimeSymbolTargetClass::PortableCore)
            );
        }
        for symbol in ["inc_ref", "dec_ref"] {
            assert_eq!(
                runtime_symbol_target_class(symbol),
                Some(RuntimeSymbolTargetClass::PortableCore),
                "managed-value lifecycle must be classified for portable Core: {symbol}"
            );
        }
        for symbol in [
            "reml_closure_bind_creator_layouts_v1",
            "reml_closure_new_with_creator_layouts_v1",
            "reml_closure_new_with_layouts_v1",
            "reml_call_with_layouts_v1",
            "reml_call_with_layouts_propagating_v1",
            "reml_wasm_panic_finish_v1",
            "reml_wasm_panic_report_v1",
            "reml_raw_layout_bundle_new_v2",
            "reml_raw_layout_bundle_set_v2",
            "reml_raw_layout_bundle_get_v2",
            "reml_raw_layout_bundle_copy_v2",
        ] {
            assert_eq!(
                runtime_symbol_target_class(symbol),
                Some(RuntimeSymbolTargetClass::PortableCore)
            );
        }
    }

    #[test]
    fn wasm_target_contract_validates_target_and_host_dimensions_separately() {
        let core = ExecutionTargetContract::wasm32_core(ExecutionHostProfile::Wasmtime);
        assert_eq!(core.validate(), Ok(()));
        assert_eq!(core.artifact_kind, ExecutionArtifactKind::CoreModule);
        assert_eq!(core.entry_model, ExecutionEntryModel::Reactor);

        let command = ExecutionTargetContract::wasm32_wasip2(
            ExecutionEntryModel::Command,
            ExecutionHostProfile::Wasmtime,
        );
        assert_eq!(command.validate(), Ok(()));

        let mut invalid = command;
        invalid.host_profile = ExecutionHostProfile::Browser;
        assert_eq!(
            invalid.validate(),
            Err("execution.target.combination_unsupported")
        );
    }
}
