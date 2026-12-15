//! Manifest structure and validation for `reml.toml`.
//!
//! Provides the runtime configuration APIs for loading manifests, resolving
//! compatibility layers, and validating DSL entries.
//! Start with [`load_manifest`] and [`validate_manifest`].
//! The Wave 1 follow-up renamed the source file from `config/manifest.rs`.
//! The public module path remains `crate::config::manifest`.
//!
//! This module owns the manifest structure and validation, DSL signatures,
//! schema compatibility, and the plugin metadata bridge.
//! It connects the manifest to runtime contracts. The plugin manager, plugin
//! contracts, and public config facade are separate, as are the helpers for
//! plugin policy precedence and for parsing registry metadata.

use super::compat::{
    compatibility_profile_for_stage, invalid_compatibility_option, CompatibilityLayer,
    CompatibilityProfile, ConfigCompatibilityOverrides, ConfigCompatibilitySource, ConfigFormat,
    ConfigTriviaProfile, DuplicateKeyPolicy, KeyPolicy, NumberCompatibility, TrailingCommaMode,
};
use crate::{
    capability::contract::{
        CapabilityContractSpan, CapabilityRequirement, CapabilityRequirementSet,
    },
    data::schema::{Schema, SchemaVersion},
    prelude::ensure::{DiagnosticSeverity, GuardDiagnostic},
    stage::{StageId, StageParseError, StageRequirement},
};
use reml_contracts::dsl_export::DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION;
use serde::{Deserialize, Serialize};
use serde_json::{self, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt, fs, io,
    path::{Path, PathBuf},
    str::FromStr,
};
use thiserror::Error;
use toml::de;

/// Diagnostic domain for configuration errors.
const CONFIG_DOMAIN: &str = "config";
/// Configuration source recorded in diagnostics.
const CONFIG_SOURCE_MANIFEST: &str = "manifest";
/// Diagnostic code for a missing required field.
const CONFIG_MISSING_FIELD_CODE: &str = "config.missing_field";
/// Diagnostic code for an unsupported stage.
const CONFIG_INVALID_STAGE_CODE: &str = "config.invalid_stage";
/// Diagnostic code for an unsupported project kind.
const CONFIG_PROJECT_KIND_UNKNOWN_CODE: &str = "config.project.kind_unknown";
/// Diagnostic code for an unsupported optimization setting.
const CONFIG_BUILD_OPTIMIZE_UNKNOWN_CODE: &str = "config.build.optimize_unknown";
/// Diagnostic code for a manifest read failure.
const CONFIG_MANIFEST_IO_ERROR_CODE: &str = "config.manifest.io_error";
/// Diagnostic code for a manifest parse failure.
const CONFIG_MANIFEST_PARSE_ERROR_CODE: &str = "config.manifest.parse_error";
/// Diagnostic code for a missing DSL entry file.
const CONFIG_MANIFEST_ENTRY_MISSING_CODE: &str = "manifest.entry.missing";
/// Diagnostic code for an unregistered DSL.
const CONFIG_DSL_NOT_FOUND_CODE: &str = "config.dsl.not_found";
/// Diagnostic code for an unregistered DSL export.
const CONFIG_DSL_EXPORT_NOT_FOUND_CODE: &str = "config.dsl.export_not_found";
/// Diagnostic code for an unsupported DSL kind.
const CONFIG_DSL_UNKNOWN_KIND_CODE: &str = "config.dsl.unknown_kind";
/// Diagnostic code for a DSL signature serialization failure.
const CONFIG_SIGNATURE_SERIALIZATION_CODE: &str = "config.manifest.signature_serialization";
/// Diagnostic code when `project.version` cannot be parsed as SemVer.
const CONFIG_PROJECT_VERSION_PARSE_CODE: &str = "config.project.version_invalid";
/// Diagnostic code for a schema compatibility violation.
const CONFIG_SCHEMA_VERSION_INCOMPATIBLE_CODE: &str = "config.schema.version_incompatible";

type ManifestDiagnosticResult<T> = Result<T, Box<GuardDiagnostic>>;

fn plugin_metadata_is_empty(value: &PluginMetadataSection) -> bool {
    value.is_empty()
}

/// Top-level structure of `reml.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The `project` section.
    #[serde(default, alias = "package")]
    pub project: ProjectSection,
    /// Language profile selecting the source reader and canonical writer.
    #[serde(default)]
    pub language: Option<LanguageSection>,
    /// The `dependencies` section.
    #[serde(default)]
    pub dependencies: BTreeMap<String, DependencySpec>,
    /// The `dsl` section.
    #[serde(default)]
    pub dsl: BTreeMap<String, DslEntry>,
    /// The `build` section.
    #[serde(default)]
    pub build: BuildSection,
    /// Native C link inputs and the optional binding generator configuration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ffi: Option<NativeFfiSection>,
    /// The `registry` section.
    #[serde(default)]
    pub registry: RegistrySection,
    /// The `config` section.
    #[serde(default)]
    pub config: ConfigRoot,
    /// The `run` section.
    #[serde(default)]
    pub run: RunSection,
    /// Execution selectors shared with the project CLI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution: Option<ExecutionSection>,
    /// The `plugin` section for registry distribution metadata.
    #[serde(default, skip_serializing_if = "plugin_metadata_is_empty")]
    pub plugin: PluginMetadataSection,
    /// Path of the manifest that was parsed.
    #[serde(skip)]
    manifest_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeFfiSection {
    #[serde(default)]
    pub libraries: Vec<String>,
    #[serde(default)]
    pub objects: Vec<PathBuf>,
    pub bindgen: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub exports: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionSection {
    pub target: Option<String>,
    pub entry: Option<String>,
}

/// An immutable manifest whose structural validation has succeeded.
#[derive(Debug, Clone)]
pub struct ValidatedManifest(Manifest);

impl ValidatedManifest {
    pub fn as_manifest(&self) -> &Manifest {
        &self.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LanguageSection {
    pub profile: String,
    pub version: u32,
    pub edition: String,
    pub mode: String,
}

impl Manifest {
    /// Creates a builder for a `Manifest`.
    pub fn builder() -> ManifestBuilder {
        ManifestBuilder::default()
    }

    /// Returns the path of the manifest that was parsed.
    pub fn manifest_path(&self) -> Option<&PathBuf> {
        self.manifest_path.as_ref()
    }

    /// Returns a new instance with the manifest path set.
    pub fn with_manifest_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.manifest_path = Some(path.into());
        self
    }

    /// Replaces the `config` section.
    pub fn config_section(mut self, config: ConfigRoot) -> Self {
        self.config = config;
        self
    }

    /// Returns the runtime artifact definitions from the plugin metadata.
    ///
    /// If the caller supplies only the compatibility field `module_path`, returns
    /// the result of normalizing it to `runtime_artifacts[]`.
    pub fn plugin_runtime_artifacts(&self) -> Vec<PluginRuntimeArtifactEntry> {
        self.plugin.normalized_runtime_artifacts()
    }

    /// Replaces the plugin metadata section.
    pub fn plugin_section(mut self, plugin: PluginMetadataSection) -> Self {
        self.plugin = plugin;
        self
    }

    /// Parses a `Manifest` from TOML.
    ///
    /// # Errors
    ///
    /// - The TOML is invalid.
    pub fn parse_toml(input: &str) -> Result<Self, ManifestParseError> {
        let manifest: Manifest = de::from_str(input).map_err(ManifestParseError::from)?;
        if manifest.plugin.uses_legacy_module_path() {
            return Err(ManifestParseError {
                message: "`plugin.module_path` は 2026-07-01 に互換受理を終了しました。`plugin.runtime_artifacts[]` を指定してください".to_string(),
            });
        }
        Ok(manifest)
    }

    /// Returns the manifest's compatibility layer for a format.
    pub fn compatibility_layer(
        &self,
        format: ConfigFormat,
        stage: StageId,
    ) -> Option<CompatibilityLayer> {
        let entry = self
            .config
            .compatibility
            .get(format.as_str())
            .or_else(|| self.config.compatibility.get(format.as_str()))?;
        Some(entry.to_layer(format, stage))
    }

    /// Builds a contract from `run.target.capabilities`.
    ///
    /// # Errors
    ///
    /// - The stage is missing or unsupported.
    pub fn capability_requirement_set(
        &self,
    ) -> Result<CapabilityRequirementSet, ManifestCapabilityError> {
        let mut requirements = Vec::new();
        for entry in &self.run.target.capabilities {
            requirements.push(entry.to_requirement()?);
        }
        let mut contract = CapabilityRequirementSet::new(requirements);
        if let Some(path) = self.manifest_path() {
            contract.manifest_path = Some(path.clone());
        }
        Ok(contract)
    }
}

/// Root `config` section.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfigRoot {
    /// Compatibility settings keyed by format.
    #[serde(default)]
    pub compatibility: BTreeMap<String, ConfigCompatibilityEntry>,
}

/// Entry in `config.compatibility.<format>`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ConfigCompatibilityEntry {
    /// Compatibility profile name.
    #[serde(default)]
    pub profile: Option<String>,
    /// Trailing comma policy.
    #[serde(default)]
    pub trailing_comma: Option<TrailingCommaMode>,
    /// Unquoted key policy.
    #[serde(default)]
    pub unquoted_key: Option<KeyPolicy>,
    /// Duplicate key policy.
    #[serde(default)]
    pub duplicate_key: Option<DuplicateKeyPolicy>,
    /// Numeric compatibility settings.
    #[serde(default)]
    pub number: Option<NumberCompatibility>,
    /// Trivia compatibility settings for comments and whitespace.
    #[serde(default)]
    pub trivia: Option<ConfigTriviaProfile>,
    /// Compatibility feature guards.
    #[serde(default)]
    pub feature_guard: Option<BTreeSet<String>>,
}

impl ConfigCompatibilityEntry {
    /// Builds a layer by applying this entry's overrides to the base compatibility settings.
    fn to_layer(&self, format: ConfigFormat, stage: StageId) -> CompatibilityLayer {
        let overrides = ConfigCompatibilityOverrides {
            trivia: self.trivia.clone(),
            trailing_comma: self.trailing_comma,
            unquoted_key: self.unquoted_key,
            duplicate_key: self.duplicate_key,
            number: self.number,
            feature_guard: self.feature_guard.clone(),
        };
        if let Some(profile) = self
            .profile
            .as_deref()
            .and_then(|label| label.parse::<CompatibilityProfile>().ok())
        {
            return CompatibilityLayer::with_profile(profile, overrides);
        }
        CompatibilityLayer::from_overrides(
            compatibility_profile_for_stage(format, stage),
            None,
            overrides,
        )
    }
}

/// Root `run` section.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RunSection {
    /// The `run.target` section.
    #[serde(default)]
    pub target: RunTargetSection,
}

/// The `run.target` subsection.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RunTargetSection {
    /// List of `run.target.capabilities` entries.
    #[serde(default)]
    pub capabilities: Vec<RunCapabilityEntry>,
}

/// Plugin metadata section.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PluginMetadataSection {
    /// Plugin identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_id: Option<String>,
    /// Plugin version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_version: Option<String>,
    /// Exposed capabilities.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// Allowlist of export names callable through the Wasm bridge.
    #[serde(default)]
    pub entrypoints: Vec<String>,
    /// Version of the plugin byte exchange ABI, such as `reml.bytes.v1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abi_version: Option<String>,
    /// Stage requirement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Canonical field for executable artifacts.
    #[serde(default)]
    pub runtime_artifacts: Vec<PluginRuntimeArtifactEntry>,
    /// Legacy proof-of-concept field. Prefer `runtime_artifacts[]` when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module_path: Option<PathBuf>,
    /// Signature information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<Value>,
    /// Extra fields reserved for future extensions.
    #[serde(default, flatten)]
    pub extra: Map<String, Value>,
}

impl PluginMetadataSection {
    /// Note about the legacy `module_path` input.
    pub const MODULE_PATH_COMPAT_NOTE: &'static str =
        "`plugin.module_path` は PoC 互換入力です。正式項目は `plugin.runtime_artifacts[]` です。";

    /// Returns whether the plugin metadata is empty.
    pub fn is_empty(&self) -> bool {
        self.plugin_id.is_none()
            && self.plugin_version.is_none()
            && self.capabilities.is_empty()
            && self.entrypoints.is_empty()
            && self.abi_version.is_none()
            && self.stage.is_none()
            && self.runtime_artifacts.is_empty()
            && self.module_path.is_none()
            && self.signature.is_none()
            && self.extra.is_empty()
    }

    /// Returns normalized runtime artifacts, including legacy input.
    pub fn normalized_runtime_artifacts(&self) -> Vec<PluginRuntimeArtifactEntry> {
        if !self.runtime_artifacts.is_empty() {
            return self.runtime_artifacts.clone();
        }
        self.module_path
            .as_ref()
            .map(|module_path| PluginRuntimeArtifactEntry {
                kind: "wasm".to_string(),
                target: "native".to_string(),
                path_or_uri: module_path.to_string_lossy().to_string(),
                abi_version: None,
                digest: None,
                signature: None,
                capability_profile: None,
                stage_requirement: None,
                extra: Map::new(),
            })
            .into_iter()
            .collect()
    }

    /// Checks whether the legacy `module_path` field is in use.
    pub fn uses_legacy_module_path(&self) -> bool {
        self.runtime_artifacts.is_empty() && self.module_path.is_some()
    }
}

/// One plugin runtime artifact entry.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PluginRuntimeArtifactEntry {
    /// Execution format, such as `wasm` or `native`.
    pub kind: String,
    /// Target identifier.
    pub target: String,
    /// Path or URI.
    pub path_or_uri: String,
    /// 成果物が要求する実行ABIの版。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abi_version: Option<String>,
    /// Digest, such as `sha256:<hex>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    /// Artifact signature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// Capability profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_profile: Option<String>,
    /// Stage requirement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_requirement: Option<StageRequirement>,
    /// Extra fields reserved for future extensions.
    #[serde(default, flatten)]
    pub extra: Map<String, Value>,
}

/// One entry in `run.target.capabilities[]`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RunCapabilityEntry {
    /// Capability ID.
    pub id: CapabilityId,
    /// Target stage.
    #[serde(default)]
    pub stage: Option<String>,
    /// Declared effect tags.
    #[serde(default)]
    pub declared_effects: Vec<String>,
    /// Source position recorded by the signature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_span: Option<CapabilityContractSpan>,
    /// Provider name, when specified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

impl RunCapabilityEntry {
    /// Converts a manifest entry to a capability requirement.
    fn to_requirement(&self) -> Result<CapabilityRequirement, ManifestCapabilityError> {
        let stage_label =
            self.stage
                .as_deref()
                .ok_or_else(|| ManifestCapabilityError::MissingStage {
                    capability: self.id.0.clone(),
                })?;
        let stage = StageRequirement::from_str(stage_label).map_err(|source| {
            ManifestCapabilityError::InvalidStage {
                capability: self.id.0.clone(),
                value: stage_label.to_string(),
                source,
            }
        })?;
        let mut declared_effects = self.declared_effects.clone();
        declared_effects.sort();
        declared_effects.dedup();
        Ok(CapabilityRequirement {
            id: self.id.0.clone(),
            stage,
            declared_effects,
            // Keep the conversion consistent while the runtime and FFI contract types differ in whether they implement `Copy`.
            #[allow(clippy::clone_on_copy)]
            source_span: self.source_span.clone(),
        })
    }

    /// Converts the entry to a record for insertion into the capability map.
    fn manifest_record(&self) -> Result<ManifestCapabilityRecord, ManifestCapabilityError> {
        let requirement = self.to_requirement()?;
        Ok(ManifestCapabilityRecord {
            stage: requirement.stage,
            declared_effects: requirement.declared_effects,
            source_span: requirement.source_span,
            provider: self.provider.clone(),
        })
    }
}

/// Error reading `run.target.capabilities`.
#[derive(Debug, Error)]
pub enum ManifestCapabilityError {
    /// The stage is missing.
    #[error("Capability `{capability}` の stage が指定されていません")]
    MissingStage { capability: String },
    /// The stage is unsupported.
    #[error("Capability `{capability}` の stage `{value}` を解析できません: {source}")]
    InvalidStage {
        capability: String,
        value: String,
        #[source]
        source: StageParseError,
    },
    /// The capability is listed more than once.
    #[error("Capability `{capability}` が重複しています")]
    DuplicateCapability { capability: String },
    /// The file could not be read.
    #[error("`run.target.capabilities` の読み込みに失敗しました: {0}")]
    Io(#[from] std::io::Error),
    /// The input could not be parsed.
    #[error("`run.target.capabilities` の解析に失敗しました: {0}")]
    Parse(String),
}

impl From<ManifestParseError> for ManifestCapabilityError {
    fn from(value: ManifestParseError) -> Self {
        ManifestCapabilityError::Parse(value.to_string())
    }
}

impl Clone for ManifestCapabilityError {
    fn clone(&self) -> Self {
        match self {
            ManifestCapabilityError::MissingStage { capability } => {
                ManifestCapabilityError::MissingStage {
                    capability: capability.clone(),
                }
            }
            ManifestCapabilityError::InvalidStage {
                capability,
                value,
                source,
            } => ManifestCapabilityError::InvalidStage {
                capability: capability.clone(),
                value: value.clone(),
                source: StageParseError::new(source.to_string()),
            },
            ManifestCapabilityError::DuplicateCapability { capability } => {
                ManifestCapabilityError::DuplicateCapability {
                    capability: capability.clone(),
                }
            }
            ManifestCapabilityError::Io(err) => {
                ManifestCapabilityError::Io(io::Error::new(err.kind(), err.to_string()))
            }
            ManifestCapabilityError::Parse(message) => {
                ManifestCapabilityError::Parse(message.clone())
            }
        }
    }
}

/// Information about one capability declared in the manifest.
#[derive(Debug, Clone)]
pub struct ManifestCapabilityRecord {
    /// Target stage.
    pub stage: StageRequirement,
    /// Declared effect tags.
    pub declared_effects: Vec<String>,
    /// Source position recorded by the signature.
    pub source_span: Option<CapabilityContractSpan>,
    /// Provider name, when specified.
    pub provider: Option<String>,
}

/// Map built from `run.target.capabilities`.
#[derive(Debug, Clone)]
pub struct ManifestCapabilities {
    /// Map of capability IDs to records.
    entries: HashMap<String, ManifestCapabilityRecord>,
}

impl ManifestCapabilities {
    /// Builds the capability map from a `Manifest`.
    ///
    /// # Errors
    ///
    /// - A capability ID is duplicated.
    /// - An entry's stage is missing or unsupported.
    pub fn from_manifest(manifest: &Manifest) -> Result<Self, ManifestCapabilityError> {
        let mut entries = HashMap::new();
        for entry in &manifest.run.target.capabilities {
            if entries.contains_key(&entry.id.0) {
                return Err(ManifestCapabilityError::DuplicateCapability {
                    capability: entry.id.0.clone(),
                });
            }
            entries.insert(entry.id.0.clone(), entry.manifest_record()?);
        }
        Ok(Self { entries })
    }

    /// Loads the manifest at a path and builds its capability map.
    ///
    /// # Errors
    ///
    /// - The file could not be read.
    /// - If the manifest cannot be parsed.
    /// - A capability ID is duplicated.
    /// - An entry's stage is missing or unsupported.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ManifestCapabilityError> {
        let manifest_path = path.as_ref();
        let body = fs::read_to_string(manifest_path)?;
        let manifest = Manifest::parse_toml(&body)?.with_manifest_path(manifest_path.to_path_buf());
        Self::from_manifest(&manifest)
    }

    /// Looks up a capability by ID.
    pub fn get(&self, capability: &str) -> Option<&ManifestCapabilityRecord> {
        self.entries.get(capability)
    }

    /// Iterates over all capabilities.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &ManifestCapabilityRecord)> {
        self.entries.iter()
    }

    /// Returns the registered capability IDs.
    pub fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.entries.keys().cloned().collect();
        ids.sort();
        ids
    }
}

/// Builder for a `Manifest`.
#[derive(Debug, Default)]
pub struct ManifestBuilder {
    /// Manifest under construction.
    manifest: Manifest,
}

impl ManifestBuilder {
    /// Sets the `project` section.
    pub fn project(mut self, project: ProjectSection) -> Self {
        self.manifest.project = project;
        self
    }

    /// Adds one entry to `dependencies`.
    pub fn dependency(mut self, name: impl Into<String>, spec: DependencySpec) -> Self {
        self.manifest.dependencies.insert(name.into(), spec);
        self
    }

    /// Adds a DSL entry.
    pub fn dsl_entry(mut self, name: impl Into<String>, entry: DslEntry) -> Self {
        self.manifest.dsl.insert(name.into(), entry);
        self
    }

    /// Sets the `build` section.
    pub fn build(mut self, build: BuildSection) -> Self {
        self.manifest.build = build;
        self
    }

    /// Sets the `registry` section.
    pub fn registry(mut self, registry: RegistrySection) -> Self {
        self.manifest.registry = registry;
        self
    }

    /// Sets the `run` section.
    pub fn run(mut self, run: RunSection) -> Self {
        self.manifest.run = run;
        self
    }

    /// Sets the plugin metadata section.
    pub fn plugin(mut self, plugin: PluginMetadataSection) -> Self {
        self.manifest.plugin = plugin;
        self
    }

    /// Sets the source path.
    pub fn manifest_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.manifest.manifest_path = Some(path.into());
        self
    }

    /// Builds and returns a `Manifest` after semantic validation.
    pub fn finish(self) -> ManifestDiagnosticResult<Manifest> {
        validate_manifest(&self.manifest)?;
        Ok(self.manifest)
    }
}

/// Basic project information.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSection {
    /// Package name.
    #[serde(default)]
    pub name: PackageName,
    /// Semantic version.
    #[serde(default)]
    pub version: SemanticVersion,
    /// Author information.
    #[serde(default)]
    pub authors: Vec<Contact>,
    /// License declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// Description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Project kind.
    #[serde(default)]
    pub kind: ProjectKind,
    /// Stability stage.
    #[serde(default)]
    pub stage: ProjectStage,
    /// Required capabilities.
    #[serde(default)]
    pub capabilities: Vec<CapabilityId>,
}

impl Default for ProjectSection {
    fn default() -> Self {
        Self {
            name: PackageName::default(),
            version: SemanticVersion::default(),
            authors: Vec::new(),
            license: None,
            description: None,
            kind: ProjectKind::Application,
            stage: ProjectStage::Stable,
            capabilities: Vec::new(),
        }
    }
}

/// Dependency specification.
#[derive(Debug, Clone, Serialize)]
pub struct DependencySpec {
    /// Actual dependency package name when an alias is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// Version requirement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Local path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    /// Git repository URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<String>,
    /// Git branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Git tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// Git revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// Whether to enable default features.
    #[serde(default = "DependencySpec::default_true")]
    pub default_features: bool,
    /// Whether the dependency is optional.
    #[serde(default)]
    pub optional: bool,
    /// Features to enable.
    #[serde(default)]
    pub features: BTreeSet<String>,
    /// Name of the registry to use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry: Option<String>,
}

impl Default for DependencySpec {
    fn default() -> Self {
        Self {
            package: None,
            version: None,
            path: None,
            git: None,
            branch: None,
            tag: None,
            rev: None,
            default_features: true,
            optional: false,
            features: BTreeSet::new(),
            registry: None,
        }
    }
}

impl<'de> Deserialize<'de> for DependencySpec {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Debug, Deserialize)]
        struct DetailedSpec {
            #[serde(default)]
            package: Option<String>,
            #[serde(default)]
            version: Option<String>,
            #[serde(default)]
            path: Option<PathBuf>,
            #[serde(default)]
            git: Option<String>,
            #[serde(default)]
            branch: Option<String>,
            #[serde(default)]
            tag: Option<String>,
            #[serde(default)]
            rev: Option<String>,
            #[serde(default = "DependencySpec::default_true")]
            default_features: bool,
            #[serde(default)]
            optional: bool,
            #[serde(default)]
            features: BTreeSet<String>,
            #[serde(default)]
            registry: Option<String>,
        }

        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Helper {
            Version(String),
            Detailed(DetailedSpec),
        }
        match Helper::deserialize(deserializer)? {
            Helper::Version(version) => Ok(DependencySpec {
                version: Some(version),
                ..DependencySpec::default()
            }),
            Helper::Detailed(spec) => Ok(DependencySpec {
                package: spec.package,
                version: spec.version,
                path: spec.path,
                git: spec.git,
                branch: spec.branch,
                tag: spec.tag,
                rev: spec.rev,
                default_features: spec.default_features,
                optional: spec.optional,
                features: spec.features,
                registry: spec.registry,
            }),
        }
    }
}

impl DependencySpec {
    /// Supplies the default value `true` for `default_features`.
    fn default_true() -> bool {
        true
    }
}

/// One DSL entry.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DslEntry {
    /// DSL entry path.
    #[serde(default)]
    pub entry: PathBuf,
    /// Symbols exported by the DSL.
    #[serde(
        default,
        deserialize_with = "DslEntry::deserialize_exports",
        serialize_with = "DslEntry::serialize_exports"
    )]
    pub exports: Vec<DslExportRef>,
    /// DSL category.
    #[serde(default, skip_serializing_if = "DslCategory::is_omitted")]
    pub kind: DslCategory,
    /// Expected effect tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_effects: Option<BTreeSet<String>>,
    /// Expected stage for the effects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_effects_stage: Option<ProjectStage>,
    /// Whether prereleases are allowed.
    #[serde(default)]
    pub allow_prerelease: bool,
    /// Required capabilities.
    #[serde(default)]
    pub capabilities: Vec<CapabilityId>,
    /// Short description of the DSL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

impl DslEntry {
    /// Reads the exports from either the string or detailed form.
    fn deserialize_exports<'de, D>(deserializer: D) -> Result<Vec<DslExportRef>, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Helper {
            Simple(String),
            Detailed(DslExportRef),
        }
        let raw: Vec<Helper> = Vec::deserialize(deserializer)?;
        Ok(raw
            .into_iter()
            .map(|item| match item {
                Helper::Simple(name) => DslExportRef {
                    name,
                    signature: None,
                },
                Helper::Detailed(entry) => entry,
            })
            .collect())
    }

    /// Writes the exports in string or detailed form as appropriate.
    fn serialize_exports<S>(exports: &[DslExportRef], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let out: Vec<Value> = exports
            .iter()
            .map(|entry| {
                if entry.signature.is_none() {
                    Value::String(entry.name.clone())
                } else {
                    serde_json::to_value(entry).unwrap_or(Value::String(entry.name.clone()))
                }
            })
            .collect();
        out.serialize(serializer)
    }
}

/// Reference to an export of a DSL entry.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DslExportRef {
    /// Export name.
    pub name: String,
    /// Signature information as JSON, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<Value>,
}

/// Stage bounds of a DSL export signature.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DslSignatureStageBounds {
    /// Minimum stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<ProjectStage>,
    /// Maximum stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<ProjectStage>,
    /// Current stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<ProjectStage>,
}

/// Signature information from `@dsl_export`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DslExportSignature {
    /// Export name.
    pub name: String,
    /// DSL category name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Effect tags permitted by the DSL.
    #[serde(default)]
    pub allows_effects: Vec<String>,
    /// Capabilities required by the DSL.
    #[serde(default)]
    pub requires_capabilities: Vec<CapabilityId>,
    /// Stage bounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_bounds: Option<DslSignatureStageBounds>,
    /// Additional metadata.
    #[serde(default, flatten)]
    pub extra: Map<String, Value>,
}

impl DslExportSignature {
    /// Converts the signature to a JSON value.
    fn to_value(&self) -> Result<Value, serde_json::Error> {
        let mut value = serde_json::to_value(self)?;
        if let Some(object) = value.as_object_mut() {
            object.insert(
                "schema_version".to_string(),
                Value::String(DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION.to_string()),
            );
        }
        Ok(value)
    }
}

/// The `build` section.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildSection {
    /// Single build target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<TargetTriple>,
    /// Multiple build targets.
    #[serde(default)]
    pub targets: Vec<TargetTriple>,
    /// Build features.
    #[serde(default)]
    pub features: BTreeSet<String>,
    /// Default optimization level.
    #[serde(default)]
    pub optimize: OptimizeLevel,
    /// Whether to treat warnings as errors.
    #[serde(default)]
    pub warnings_as_errors: bool,
    /// Named profiles.
    #[serde(default)]
    pub profiles: BTreeMap<String, BuildProfile>,
}

impl Default for BuildSection {
    fn default() -> Self {
        Self {
            target: None,
            targets: Vec::new(),
            features: BTreeSet::new(),
            optimize: OptimizeLevel::Debug,
            warnings_as_errors: false,
            profiles: BTreeMap::new(),
        }
    }
}

/// One profile in `build.profiles`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BuildProfile {
    /// Parent profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherits: Option<String>,
    /// Profile-specific optimization level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optimize: Option<OptimizeLevel>,
    /// Profile-specific warning policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warnings_as_errors: Option<bool>,
    /// Profile-specific features.
    #[serde(default)]
    pub features: BTreeSet<String>,
}

/// The `registry` section.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RegistrySection {
    /// Upstream registry to use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    /// Registry mirrors.
    #[serde(default)]
    pub mirrors: Vec<String>,
    /// 信頼する配布情報のレジストリ識別子。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_identity: Option<String>,
    /// 鍵IDからEd25519公開鍵の16進表現への対応。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata_keys: BTreeMap<String, String>,
    /// Authentication details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<AuthConfig>,
}

/// Credentials from `registry.auth`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AuthConfig {
    /// Authentication token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// 接続先URLごとのトークン。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tokens_by_url: BTreeMap<String, String>,
    /// Username.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Password.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// Generic error returned by `Manifest::parse_toml`.
#[derive(Debug)]
pub struct ManifestParseError {
    /// Error message.
    message: String,
}

impl fmt::Display for ManifestParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ManifestParseError {}

impl From<de::Error> for ManifestParseError {
    fn from(value: de::Error) -> Self {
        Self {
            message: value.to_string(),
        }
    }
}

/// Wrapper for `package.name`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct PackageName(pub String);

/// Wrapper for a semantic version string.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct SemanticVersion(pub String);

/// Wrapper for a target triple.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct TargetTriple(pub String);

/// Wrapper for a capability ID.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(transparent)]
pub struct CapabilityId(pub String);

/// DSL category.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DslCategory {
    /// マニフェストでカテゴリが省略された状態。
    #[default]
    Omitted,
    /// Language DSL.
    Language,
    /// Analysis DSL.
    Analyzer,
    /// Configuration DSL, used by project templates.
    Config,
    /// Runtime integration DSL.
    RuntimeBridge,
    /// Plugin DSL.
    Plugin,
    /// Unsupported category.
    Unknown(String),
}

impl fmt::Display for DslCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl DslCategory {
    fn is_omitted(&self) -> bool {
        matches!(self, Self::Omitted)
    }

    /// 明記されたカテゴリを返す。
    pub fn explicit_name(&self) -> Option<&str> {
        (!self.is_omitted()).then(|| self.as_str())
    }

    fn as_str(&self) -> &str {
        match self {
            DslCategory::Omitted | DslCategory::Language => "language",
            DslCategory::Analyzer => "analyzer",
            DslCategory::Config => "config",
            DslCategory::RuntimeBridge => "runtime_bridge",
            DslCategory::Plugin => "plugin",
            DslCategory::Unknown(value) => value.as_str(),
        }
    }
}

impl Serialize for DslCategory {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for DslCategory {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(match value.as_str() {
            "language" => DslCategory::Language,
            "analyzer" => DslCategory::Analyzer,
            "config" => DslCategory::Config,
            "runtime_bridge" => DslCategory::RuntimeBridge,
            "plugin" => DslCategory::Plugin,
            other => DslCategory::Unknown(other.to_string()),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
/// Project kind.
pub enum ProjectKind {
    /// Application.
    #[default]
    Application,
    /// Library.
    Library,
    /// Plugin.
    Plugin,
    /// Toolset.
    Tooling,
    /// Unsupported project kind.
    Unknown(String),
}

impl ProjectKind {
    /// Returns the project kind as a string.
    pub fn as_str(&self) -> &str {
        match self {
            ProjectKind::Application => "application",
            ProjectKind::Library => "library",
            ProjectKind::Plugin => "plugin",
            ProjectKind::Tooling => "tooling",
            ProjectKind::Unknown(value) => value.as_str(),
        }
    }
}

impl fmt::Display for ProjectKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl Serialize for ProjectKind {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ProjectKind {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "application" => ProjectKind::Application,
            "library" => ProjectKind::Library,
            "plugin" => ProjectKind::Plugin,
            "tooling" => ProjectKind::Tooling,
            other => ProjectKind::Unknown(other.to_string()),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
/// Project stability stage.
pub enum ProjectStage {
    /// Experimental stage.
    Experimental,
    /// Beta stage.
    Beta,
    /// Stable stage.
    #[default]
    Stable,
    /// Unsupported stage.
    Unknown(String),
}

impl ProjectStage {
    /// Returns the project stage as a string.
    pub fn as_str(&self) -> &str {
        match self {
            ProjectStage::Experimental => "experimental",
            ProjectStage::Beta => "beta",
            ProjectStage::Stable => "stable",
            ProjectStage::Unknown(value) => value.as_str(),
        }
    }
}

impl fmt::Display for ProjectStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl Serialize for ProjectStage {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ProjectStage {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "experimental" => ProjectStage::Experimental,
            "beta" => ProjectStage::Beta,
            "stable" => ProjectStage::Stable,
            other => ProjectStage::Unknown(other.to_string()),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
/// Build optimization level.
pub enum OptimizeLevel {
    /// Debug build.
    #[default]
    Debug,
    /// Release build.
    Release,
    /// Optimize for size.
    Size,
    /// Optimize for speed.
    Speed,
    /// Unsupported optimization setting.
    Unknown(String),
}

impl OptimizeLevel {
    /// Returns the optimization level as a string.
    pub fn as_str(&self) -> &str {
        match self {
            OptimizeLevel::Debug => "debug",
            OptimizeLevel::Release => "release",
            OptimizeLevel::Size => "size",
            OptimizeLevel::Speed => "speed",
            OptimizeLevel::Unknown(value) => value.as_str(),
        }
    }
}

impl fmt::Display for OptimizeLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl Serialize for OptimizeLevel {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for OptimizeLevel {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "debug" => OptimizeLevel::Debug,
            "release" => OptimizeLevel::Release,
            "size" => OptimizeLevel::Size,
            "speed" => OptimizeLevel::Speed,
            other => OptimizeLevel::Unknown(other.to_string()),
        })
    }
}

/// The manifest's `authors` field accepts both strings and tables.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Contact {
    /// Shorthand form `name <email>`.
    Simple(String),
    /// Detailed author information.
    Detailed {
        /// Display name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// Email address.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        email: Option<String>,
        /// Handle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        handle: Option<String>,
    },
}

impl Default for Contact {
    fn default() -> Self {
        Contact::Simple(String::new())
    }
}

/// Loader for `reml.toml`.
#[derive(Debug, Default)]
pub struct ManifestLoader;

impl ManifestLoader {
    /// Creates a loader.
    pub fn new() -> Self {
        Self
    }

    /// Loads a manifest from the specified path.
    ///
    /// # Errors
    ///
    /// - The manifest could not be loaded.
    /// - If the manifest cannot be parsed.
    pub fn load(&self, path: impl AsRef<Path>) -> ManifestDiagnosticResult<Manifest> {
        load_manifest(path)
    }
}

/// Loads and decodes `reml.toml`.
///
/// # Errors
///
/// - The manifest could not be loaded.
/// - If the manifest cannot be parsed.
pub fn load_manifest(path: impl AsRef<Path>) -> ManifestDiagnosticResult<Manifest> {
    let path = path.as_ref();
    let body = fs::read_to_string(path).map_err(|err| manifest_io_error(path, err))?;
    decode_manifest(&body, path)
}

/// Decodes a snapshot already read by the caller, preserving its diagnostic path.
pub fn decode_manifest(body: &str, path: &Path) -> ManifestDiagnosticResult<Manifest> {
    Manifest::parse_toml(body)
        .map(|manifest| manifest.with_manifest_path(path))
        .map_err(|error| {
            compatibility_decode_diagnostic(body, path)
                .unwrap_or_else(|| manifest_parse_error(path, error))
                .into()
        })
}

fn compatibility_decode_diagnostic(body: &str, path: &Path) -> Option<GuardDiagnostic> {
    let document: toml::Value = toml::from_str(body).ok()?;
    let formats = document.get("config")?.get("compatibility")?.as_table()?;
    for (format, entry) in formats {
        let Some(fields) = entry.as_table() else {
            return Some(manifest_compatibility_diagnostic(
                Some(path),
                &[format],
                "形式ごとにテーブルを指定してください",
            ));
        };
        for (key, value) in fields {
            let mut table = toml::value::Table::new();
            table.insert(key.clone(), value.clone());
            if let Err(error) = toml::Value::Table(table).try_into::<ConfigCompatibilityEntry>() {
                return Some(manifest_compatibility_diagnostic(
                    Some(path),
                    &[format, key],
                    &error.to_string(),
                ));
            }
        }
    }
    None
}

/// Validates the declarations using only the manifest snapshot.
///
/// # Errors
///
/// - A required field is missing.
/// - A stage, kind, or optimization value is unsupported.
pub fn validate_manifest(manifest: &Manifest) -> ManifestDiagnosticResult<()> {
    let manifest_path = manifest.manifest_path().map(|path| path.as_path());
    validate_project_section(&manifest.project, manifest_path)?;
    validate_config_compatibility(&manifest.config, manifest_path)?;
    validate_dependency_versions(&manifest.dependencies, manifest_path)?;
    validate_build_section(&manifest.build, manifest_path)?;
    validate_build_profiles(&manifest.build.profiles, manifest_path)?;
    validate_dsl_sections(manifest, manifest_path)?;
    for capability in &manifest.project.capabilities {
        validate_capability_id(capability, manifest_path, &["project", "capabilities"])?;
    }
    for capability in &manifest.run.target.capabilities {
        validate_capability_id(
            &capability.id,
            manifest_path,
            &["run", "target", "capabilities"],
        )?;
    }
    Ok(())
}

fn validate_config_compatibility(
    config: &ConfigRoot,
    manifest_path: Option<&Path>,
) -> ManifestDiagnosticResult<()> {
    for (name, entry) in &config.compatibility {
        let format = name
            .parse::<ConfigFormat>()
            .map_err(|detail| manifest_compatibility_diagnostic(manifest_path, &[name], detail))?;
        if let Some(label) = &entry.profile {
            let profile = label.parse::<CompatibilityProfile>().map_err(|error| {
                manifest_compatibility_diagnostic(
                    manifest_path,
                    &[name, "profile"],
                    &error.to_string(),
                )
            })?;
            if profile.format() != format {
                return Err(manifest_compatibility_diagnostic(
                    manifest_path,
                    &[name, "profile"],
                    "プロファイルに対応する形式が違います",
                )
                .into());
            }
        }
        if entry.feature_guard.as_ref().is_some_and(|features| {
            features
                .iter()
                .any(|feature| feature.is_empty() || feature.trim() != feature)
        }) {
            return Err(manifest_compatibility_diagnostic(
                manifest_path,
                &[name, "feature_guard"],
                "空の名前や前後に空白が付いた名前は指定できません",
            )
            .into());
        }
    }
    Ok(())
}

fn manifest_compatibility_diagnostic(
    path: Option<&Path>,
    fields: &[&str],
    detail: &str,
) -> GuardDiagnostic {
    let location = path
        .map(|value| value.display().to_string())
        .unwrap_or_else(|| "マニフェスト".into());
    let mut key_path = vec!["config", "compatibility"];
    key_path.extend_from_slice(fields);
    let mut diagnostic = invalid_compatibility_option(
        ConfigCompatibilitySource::Manifest,
        &key_path,
        &location,
        detail,
    );
    if let Some(path) = path {
        if let Some(Value::Object(config)) = diagnostic.extensions.get_mut("config") {
            config.insert("path".into(), serde_json::json!(path));
        }
    }
    diagnostic
}

/// Validates and seals the snapshot for use by later stages.
pub fn prepare_manifest(manifest: Manifest) -> ManifestDiagnosticResult<ValidatedManifest> {
    validate_manifest(&manifest)?;
    Ok(ValidatedManifest(manifest))
}

/// Checks that the files referred to by DSL entries are available.
pub fn validate_manifest_sources(manifest: &ValidatedManifest) -> ManifestDiagnosticResult<()> {
    ensure_dsl_entries_have_paths(manifest.as_manifest())
}

/// Validates launch requirements against the grants resolved for this invocation.
pub fn validate_manifest_capabilities<'a>(
    manifest: &ValidatedManifest,
    grants: impl IntoIterator<Item = &'a str>,
) -> ManifestDiagnosticResult<()> {
    let manifest = manifest.as_manifest();
    let grants: BTreeSet<_> = grants.into_iter().collect();
    let project_key: &[&str] = &["project", "capabilities"];
    let target_key: &[&str] = &["run", "target", "capabilities"];
    let requirements = manifest
        .project
        .capabilities
        .iter()
        .map(|id| (id, project_key))
        .chain(
            manifest
                .run
                .target
                .capabilities
                .iter()
                .map(|entry| (&entry.id, target_key)),
        );
    for (id, key_path) in requirements {
        if !grants.contains(id.0.as_str()) {
            let mut diagnostic = manifest_diagnostic(
                "execution.capability.denied",
                format!(
                    "マニフェストが要求する権限 `{}` がありません。--capability {} で明示できます",
                    id.0, id.0
                ),
                manifest.manifest_path().map(PathBuf::as_path),
                key_path,
            );
            diagnostic.extensions.insert(
                "capability.requirement".into(),
                serde_json::json!({
                    "id": id.0,
                    "source": "manifest",
                }),
            );
            return Err(diagnostic.into());
        }
    }
    Ok(())
}

fn validate_capability_id(
    id: &CapabilityId,
    manifest_path: Option<&Path>,
    key_path: &[&str],
) -> ManifestDiagnosticResult<()> {
    if reml_mir::is_canonical_capability_id(&id.0) {
        return Ok(());
    }
    Err(manifest_diagnostic(
        "config.capability.id_invalid",
        format!("権限ID `{}` の書式が不正です", id.0),
        manifest_path,
        key_path,
    )
    .into())
}

fn validate_dependency_versions(
    dependencies: &BTreeMap<String, DependencySpec>,
    manifest_path: Option<&Path>,
) -> ManifestDiagnosticResult<()> {
    for (name, dependency) in dependencies {
        if let Some(version) = &dependency.version {
            if let Err(error) = semver::VersionReq::parse(version) {
                return Err(manifest_diagnostic(
                    "config.dependency.version_invalid",
                    format!(
                        "依存パッケージ `{name}` のバージョン範囲 `{version}` が不正です: {error}"
                    ),
                    manifest_path,
                    &["dependencies", name],
                )
                .into());
            }
        }
    }
    Ok(())
}

/// Returns the effect set associated with a DSL name.
///
/// # Errors
///
/// - The manifest does not contain the specified DSL.
pub fn declared_effects(
    manifest: &Manifest,
    dsl: impl AsRef<str>,
) -> ManifestDiagnosticResult<BTreeSet<String>> {
    let key = dsl.as_ref();
    let manifest_path = manifest.manifest_path().map(|path| path.as_path());
    let entry = manifest
        .dsl
        .get(key)
        .ok_or_else(|| dsl_not_found_diagnostic(manifest_path, key))?;
    Ok(entry.expect_effects.clone().unwrap_or_default())
}

/// Returns an iterator over DSL entries as `(name, DslEntry)` pairs.
pub fn iter_dsl(manifest: &Manifest) -> impl Iterator<Item = (&str, &DslEntry)> {
    manifest
        .dsl
        .iter()
        .map(|(dsl, entry)| (dsl.as_str(), entry))
}

/// Writes the DSL signature back to the manifest.
///
/// # Errors
///
/// - The DSL or export could not be found.
/// - The signature contains an unsupported stage bound.
/// - The signature could not be serialized.
pub fn update_dsl_signature(
    mut manifest: Manifest,
    dsl: impl AsRef<str>,
    signature: DslExportSignature,
) -> ManifestDiagnosticResult<Manifest> {
    let manifest_path_buf = manifest.manifest_path().cloned();
    let manifest_path = manifest_path_buf.as_deref();
    let dsl_key = dsl.as_ref();
    let entry = manifest
        .dsl
        .get_mut(dsl_key)
        .ok_or_else(|| dsl_not_found_diagnostic(manifest_path, dsl_key))?;

    let export_name = signature.name.trim();
    if export_name.is_empty() {
        return Err(dsl_export_not_found_diagnostic(manifest_path, dsl_key, "<empty>").into());
    }

    if let Some(bounds) = signature.stage_bounds.as_ref() {
        validate_stage_bounds(bounds, manifest_path, dsl_key)?;
    }

    let requires_capabilities = signature.requires_capabilities.clone();
    let signature_value = signature
        .to_value()
        .map_err(|err| manifest_signature_error(manifest_path, err))?;

    if entry.expect_effects_stage.is_none() {
        if let Some(stage) = signature_stage(&signature) {
            entry.expect_effects_stage = Some(stage);
        }
    }

    let export = entry
        .exports
        .iter_mut()
        .find(|export| export.name == export_name)
        .ok_or_else(|| dsl_export_not_found_diagnostic(manifest_path, dsl_key, export_name))?;
    export.signature = Some(signature_value);

    if !requires_capabilities.is_empty() {
        entry.capabilities = dedup_capabilities(&requires_capabilities);
    }

    Ok(manifest)
}

/// Validates the required fields and values of the `project` section.
fn validate_project_section(
    project: &ProjectSection,
    manifest_path: Option<&Path>,
) -> ManifestDiagnosticResult<()> {
    if project.name.0.trim().is_empty() {
        return Err(missing_field_diagnostic(manifest_path, &["project", "name"]).into());
    }
    if project.version.0.trim().is_empty() {
        return Err(missing_field_diagnostic(manifest_path, &["project", "version"]).into());
    }
    if let Err(error) = semver::Version::parse(&project.version.0) {
        return Err(manifest_diagnostic(
            CONFIG_PROJECT_VERSION_PARSE_CODE,
            format!(
                "プロジェクトのバージョン `{}` が不正です: {error}",
                project.version.0
            ),
            manifest_path,
            &["project", "version"],
        )
        .into());
    }
    if let ProjectKind::Unknown(value) = &project.kind {
        return Err(project_kind_diagnostic(manifest_path, value).into());
    }
    // `reml new` のテンプレート識別子は、プロジェクトのメタデータに限って受理する。
    if matches!(&project.stage, ProjectStage::Unknown(value) if matches!(value.as_str(), "lite" | "minimal"))
    {
        return Ok(());
    }
    ensure_stage_known(&project.stage, manifest_path, &["project", "stage"])
}

/// Compares the manifest's `project.version` with `Schema.version`.
/// The major versions must match and the manifest must be at least as recent as the schema.
///
/// # Errors
///
/// - `project.version` could not be parsed as SemVer.
/// - The major versions differ or the manifest is older than the schema.
pub fn ensure_schema_version_compatibility(
    manifest: &Manifest,
    schema: &Schema,
) -> ManifestDiagnosticResult<()> {
    let schema_version = match schema.version.as_ref() {
        Some(value) => value,
        None => return Ok(()),
    };
    let manifest_path = manifest.manifest_path().map(|path| path.as_path());
    let raw = &manifest.project.version.0;
    let manifest_version = semver::Version::parse(raw)
        .map_err(|_| manifest_version_parse_error(manifest_path, raw, &schema.name))?;
    let schema_release = semver::Version::new(
        u64::from(schema_version.major),
        u64::from(schema_version.minor),
        u64::from(schema_version.patch),
    );
    if manifest_version.major != schema_release.major {
        return Err(schema_version_incompatible(
            manifest_path,
            &manifest.project.version.0,
            schema.name.as_str(),
            schema_version,
            SemanticVersionMismatch::Major,
        )
        .into());
    }
    if manifest_version.cmp_precedence(&schema_release).is_lt() {
        return Err(schema_version_incompatible(
            manifest_path,
            &manifest.project.version.0,
            schema.name.as_str(),
            schema_version,
            SemanticVersionMismatch::SchemaAhead,
        )
        .into());
    }
    Ok(())
}

/// Validates optimization settings in the `build` section.
fn validate_build_section(
    build: &BuildSection,
    manifest_path: Option<&Path>,
) -> ManifestDiagnosticResult<()> {
    ensure_optimize_known(&build.optimize, manifest_path, &["build", "optimize"])
}

/// Validates optimization settings under `build.profiles`.
fn validate_build_profiles(
    profiles: &BTreeMap<String, BuildProfile>,
    manifest_path: Option<&Path>,
) -> ManifestDiagnosticResult<()> {
    for (name, profile) in profiles {
        if let Some(optimize) = profile.optimize.as_ref() {
            ensure_optimize_known(
                optimize,
                manifest_path,
                &["build", "profiles", name, "optimize"],
            )?;
        }
    }
    Ok(())
}

/// Validates required fields and kinds in the `dsl` section.
fn validate_dsl_sections(
    manifest: &Manifest,
    manifest_path: Option<&Path>,
) -> ManifestDiagnosticResult<()> {
    for (name, entry) in &manifest.dsl {
        if entry.entry.as_os_str().is_empty() {
            return Err(missing_field_diagnostic(manifest_path, &["dsl", name, "entry"]).into());
        }
        if let DslCategory::Unknown(value) = &entry.kind {
            return Err(dsl_kind_diagnostic(manifest_path, name, value).into());
        }
        if let Some(stage) = entry.expect_effects_stage.as_ref() {
            ensure_stage_known(stage, manifest_path, &["dsl", name, "expect_effects_stage"])?;
        }
        for capability in &entry.capabilities {
            validate_capability_id(capability, manifest_path, &["dsl", name, "capabilities"])?;
        }
    }
    Ok(())
}

/// Validates the specified stage bounds.
fn validate_stage_bounds(
    bounds: &DslSignatureStageBounds,
    manifest_path: Option<&Path>,
    dsl_key: &str,
) -> ManifestDiagnosticResult<()> {
    if let Some(stage) = bounds.minimum.as_ref() {
        ensure_stage_known(
            stage,
            manifest_path,
            &["dsl", dsl_key, "stage_bounds", "minimum"],
        )?;
    }
    if let Some(stage) = bounds.maximum.as_ref() {
        ensure_stage_known(
            stage,
            manifest_path,
            &["dsl", dsl_key, "stage_bounds", "maximum"],
        )?;
    }
    if let Some(stage) = bounds.current.as_ref() {
        ensure_stage_known(
            stage,
            manifest_path,
            &["dsl", dsl_key, "stage_bounds", "current"],
        )?;
    }
    Ok(())
}

/// Checks whether the stage is known.
fn ensure_stage_known(
    stage: &ProjectStage,
    manifest_path: Option<&Path>,
    key_path: &[&str],
) -> ManifestDiagnosticResult<()> {
    if let ProjectStage::Unknown(value) = stage {
        Err(invalid_stage_diagnostic(manifest_path, key_path, value).into())
    } else {
        Ok(())
    }
}

/// Checks whether the optimization setting is known.
fn ensure_optimize_known(
    optimize: &OptimizeLevel,
    manifest_path: Option<&Path>,
    key_path: &[&str],
) -> ManifestDiagnosticResult<()> {
    if let OptimizeLevel::Unknown(value) = optimize {
        Err(build_optimize_diagnostic(manifest_path, key_path, value).into())
    } else {
        Ok(())
    }
}

/// Checks that the path of a DSL entry exists.
fn ensure_dsl_entries_have_paths(manifest: &Manifest) -> ManifestDiagnosticResult<()> {
    let manifest_path = manifest.manifest_path().map(|path| path.as_path());
    for (dsl_name, entry) in &manifest.dsl {
        if entry.entry.as_os_str().is_empty() {
            return Err(
                missing_field_diagnostic(manifest_path, &["dsl", dsl_name, "entry"]).into(),
            );
        }
        if let Some(resolved) = resolve_entry_path(&entry.entry, manifest_path) {
            if !resolved.is_file() {
                return Err(
                    manifest_entry_missing(manifest_path, dsl_name, resolved.as_path()).into(),
                );
            }
        }
    }
    Ok(())
}

/// Resolves the DSL entry path relative to the manifest.
fn resolve_entry_path(entry: &PathBuf, manifest_path: Option<&Path>) -> Option<PathBuf> {
    if entry.as_os_str().is_empty() {
        return None;
    }
    if entry.is_absolute() {
        return Some(entry.clone());
    }
    manifest_path
        .and_then(|path| path.parent())
        .map(|parent| parent.join(entry))
}

/// Deduplicates and sorts capabilities.
fn dedup_capabilities(values: &[CapabilityId]) -> Vec<CapabilityId> {
    let mut caps = values.to_vec();
    caps.sort();
    caps.dedup();
    caps
}

/// Determines the expected stage from the signature.
fn signature_stage(signature: &DslExportSignature) -> Option<ProjectStage> {
    signature.stage_bounds.as_ref().and_then(|bounds| {
        bounds
            .current
            .clone()
            .or_else(|| bounds.minimum.clone())
            .or_else(|| bounds.maximum.clone())
    })
}

/// Converts an I/O error into a manifest diagnostic.
fn manifest_io_error(path: &Path, err: std::io::Error) -> GuardDiagnostic {
    manifest_diagnostic(
        CONFIG_MANIFEST_IO_ERROR_CODE,
        format!(
            "マニフェスト `{}` の読み込みに失敗しました: {err}",
            path.display()
        ),
        Some(path),
        &["manifest"],
    )
}

/// Converts a parse error into a manifest diagnostic.
fn manifest_parse_error(path: &Path, err: ManifestParseError) -> GuardDiagnostic {
    manifest_diagnostic(
        CONFIG_MANIFEST_PARSE_ERROR_CODE,
        format!(
            "マニフェスト `{}` の解析に失敗しました: {err}",
            path.display()
        ),
        Some(path),
        &["manifest"],
    )
}

/// Builds the diagnostic for a missing DSL entry file.
fn manifest_entry_missing(
    manifest_path: Option<&Path>,
    dsl_name: &str,
    resolved: &Path,
) -> GuardDiagnostic {
    manifest_diagnostic(
        CONFIG_MANIFEST_ENTRY_MISSING_CODE,
        format!(
            "DSL `{dsl_name}` のエントリ `{}` が存在しません",
            resolved.display()
        ),
        manifest_path,
        &["dsl", dsl_name, "entry"],
    )
}

/// Builds the diagnostic for a missing required field.
fn missing_field_diagnostic(manifest_path: Option<&Path>, key_path: &[&str]) -> GuardDiagnostic {
    let label = join_key_path(key_path);
    manifest_diagnostic(
        CONFIG_MISSING_FIELD_CODE,
        format!("必須フィールド `{label}` が未設定です"),
        manifest_path,
        key_path,
    )
}

/// Builds the diagnostic for an unsupported stage.
fn invalid_stage_diagnostic(
    manifest_path: Option<&Path>,
    key_path: &[&str],
    value: &str,
) -> GuardDiagnostic {
    let label = join_key_path(key_path);
    manifest_diagnostic(
        CONFIG_INVALID_STAGE_CODE,
        format!("`{label}` に未対応の Stage `{value}` が指定されました"),
        manifest_path,
        key_path,
    )
}

/// Builds the diagnostic for an unsupported `project.kind` value.
fn project_kind_diagnostic(manifest_path: Option<&Path>, value: &str) -> GuardDiagnostic {
    manifest_diagnostic(
        CONFIG_PROJECT_KIND_UNKNOWN_CODE,
        format!("`project.kind` に未対応の値 `{value}` が指定されました"),
        manifest_path,
        &["project", "kind"],
    )
}

/// Builds the diagnostic for an unsupported optimization setting.
fn build_optimize_diagnostic(
    manifest_path: Option<&Path>,
    key_path: &[&str],
    value: &str,
) -> GuardDiagnostic {
    let label = join_key_path(key_path);
    manifest_diagnostic(
        CONFIG_BUILD_OPTIMIZE_UNKNOWN_CODE,
        format!("`{label}` に未対応の optimize 値 `{value}` が指定されました"),
        manifest_path,
        key_path,
    )
}

/// Builds the diagnostic for an unsupported DSL kind.
fn dsl_kind_diagnostic(manifest_path: Option<&Path>, dsl: &str, value: &str) -> GuardDiagnostic {
    manifest_diagnostic(
        CONFIG_DSL_UNKNOWN_KIND_CODE,
        format!("DSL `{dsl}` の kind `{value}` は未対応です"),
        manifest_path,
        &["dsl", dsl, "kind"],
    )
}

/// Builds the diagnostic for an unregistered DSL.
fn dsl_not_found_diagnostic(manifest_path: Option<&Path>, key: &str) -> GuardDiagnostic {
    manifest_diagnostic(
        CONFIG_DSL_NOT_FOUND_CODE,
        format!("DSL `{key}` がマニフェストに存在しません"),
        manifest_path,
        &["dsl", key],
    )
}

/// Builds the diagnostic for an unregistered DSL export.
fn dsl_export_not_found_diagnostic(
    manifest_path: Option<&Path>,
    dsl: &str,
    export: &str,
) -> GuardDiagnostic {
    manifest_diagnostic(
        CONFIG_DSL_EXPORT_NOT_FOUND_CODE,
        format!("DSL `{dsl}` にエクスポート `{export}` が存在しません"),
        manifest_path,
        &["dsl", dsl, "exports"],
    )
}

/// Builds the diagnostic for a DSL signature serialization failure.
fn manifest_signature_error(
    manifest_path: Option<&Path>,
    err: serde_json::Error,
) -> GuardDiagnostic {
    manifest_diagnostic(
        CONFIG_SIGNATURE_SERIALIZATION_CODE,
        format!("DSL 署名のシリアライズに失敗しました: {err}"),
        manifest_path,
        &["dsl"],
    )
}

/// Builds a manifest diagnostic.
fn manifest_diagnostic(
    code: &'static str,
    message: String,
    manifest_path: Option<&Path>,
    key_path: &[&str],
) -> GuardDiagnostic {
    let mut config_info = Map::new();
    config_info.insert(
        "source".into(),
        Value::String(CONFIG_SOURCE_MANIFEST.into()),
    );
    if let Some(path) = manifest_path {
        config_info.insert("path".into(), Value::String(path.display().to_string()));
    }
    if !key_path.is_empty() {
        let segments: Vec<Value> = key_path
            .iter()
            .map(|segment| Value::String(segment.to_string()))
            .collect();
        config_info.insert("key_path".into(), Value::Array(segments));
    }

    let mut extensions = Map::new();
    extensions.insert("config".into(), Value::Object(config_info.clone()));

    let mut audit = Map::new();
    audit.insert(
        "config.source".into(),
        Value::String(CONFIG_SOURCE_MANIFEST.into()),
    );
    if let Some(path) = manifest_path {
        audit.insert(
            "config.path".into(),
            Value::String(path.display().to_string()),
        );
    }
    if let Some(key_path_value) = config_info.get("key_path") {
        audit.insert("config.key_path".into(), key_path_value.clone());
    }

    GuardDiagnostic {
        code,
        domain: CONFIG_DOMAIN,
        severity: DiagnosticSeverity::Error,
        message,
        notes: Vec::new(),
        extensions,
        audit_metadata: audit,
    }
}

/// Joins the key segments with dots.
fn join_key_path(parts: &[&str]) -> String {
    parts.join(".")
}

/// Builds the diagnostic for a `project.version` parse failure.
fn manifest_version_parse_error(
    manifest_path: Option<&Path>,
    raw: &str,
    schema_name: &str,
) -> GuardDiagnostic {
    let mut diagnostic = manifest_diagnostic(
        CONFIG_PROJECT_VERSION_PARSE_CODE,
        format!(
            "マニフェスト `project.version` の値 `{raw}` を SemVer として解析できません（schema: `{schema_name}`）。"
        ),
        manifest_path,
        &["project", "version"],
    );
    if let Some(Value::Object(config)) = diagnostic.extensions.get_mut("config") {
        config.insert(
            "version_mismatch".into(),
            Value::String("parse_error".into()),
        );
        config.insert("manifest_version".into(), Value::String(raw.to_string()));
        config.insert("schema_name".into(), Value::String(schema_name.to_string()));
    }
    diagnostic.audit_metadata.insert(
        "config.version_reason".into(),
        Value::String("parse_error".into()),
    );
    diagnostic.audit_metadata.insert(
        "config.schema_name".into(),
        Value::String(schema_name.to_string()),
    );
    diagnostic
}

/// Reason the project version and schema are incompatible.
#[derive(Debug, Clone, Copy)]
enum SemanticVersionMismatch {
    Major,
    SchemaAhead,
}

/// Builds the diagnostic for a schema compatibility violation.
fn schema_version_incompatible(
    manifest_path: Option<&Path>,
    manifest_version: &str,
    schema_name: &str,
    schema_version: &SchemaVersion,
    reason: SemanticVersionMismatch,
) -> GuardDiagnostic {
    let schema_version_str = schema_version.as_string();
    let message = match reason {
        SemanticVersionMismatch::Major => format!(
            "Schema `{schema_name}` のバージョン {schema_version_str} は `project.version` ({manifest_version}) と major が一致しません。"
        ),
        SemanticVersionMismatch::SchemaAhead => format!(
            "Schema `{schema_name}` のバージョン {schema_version_str} は `project.version` ({manifest_version}) より新しく、互換条件を満たしません。"
        ),
    };
    let mut diagnostic = manifest_diagnostic(
        CONFIG_SCHEMA_VERSION_INCOMPATIBLE_CODE,
        message,
        manifest_path,
        &["project", "version"],
    );
    if let Some(Value::Object(config)) = diagnostic.extensions.get_mut("config") {
        config.insert(
            "manifest_version".into(),
            Value::String(manifest_version.to_string()),
        );
        config.insert(
            "schema_version".into(),
            Value::String(schema_version_str.clone()),
        );
        config.insert("schema_name".into(), Value::String(schema_name.to_string()));
        config.insert(
            "version_mismatch".into(),
            Value::String(
                match reason {
                    SemanticVersionMismatch::Major => "major",
                    SemanticVersionMismatch::SchemaAhead => "schema_ahead",
                }
                .into(),
            ),
        );
    }
    diagnostic.audit_metadata.insert(
        "config.schema_version".into(),
        Value::String(schema_version_str),
    );
    diagnostic.audit_metadata.insert(
        "config.schema_name".into(),
        Value::String(schema_name.to_string()),
    );
    diagnostic.audit_metadata.insert(
        "config.version_reason".into(),
        Value::String(
            match reason {
                SemanticVersionMismatch::Major => "major",
                SemanticVersionMismatch::SchemaAhead => "schema_ahead",
            }
            .into(),
        ),
    );
    diagnostic
}

#[cfg(test)]
mod cycle4_manifest_builder_tests {
    use super::*;

    #[test]
    fn finish_publishes_only_validated_manifests() {
        let error = ManifestBuilder::default()
            .finish()
            .expect_err("empty project must fail validation");
        assert_eq!(error.code, "config.missing_field");

        let manifest = ManifestBuilder::default()
            .project(ProjectSection {
                name: PackageName("cycle4".into()),
                version: SemanticVersion("0.1.0".into()),
                stage: ProjectStage::Stable,
                ..ProjectSection::default()
            })
            .finish()
            .expect("valid project must finish");
        assert_eq!(manifest.project.name.0, "cycle4");
    }

    #[test]
    fn validation_checks_versions_after_decoding() {
        let path = Path::new("reml.toml");
        let raw = decode_manifest("[project]\nname = \"demo\"\nversion = \"broken\"", path)
            .expect("TOML with malformed version still decodes");
        assert_eq!(
            prepare_manifest(raw).expect_err("invalid version").code,
            "config.project.version_invalid"
        );

        let project = "[package]\nname = \"demo\"\nversion = \"1.2.3-beta.1\"";
        let manifest = format!("{project}\n[dependencies]\nexample = \"^1.2\"");
        let validated =
            prepare_manifest(decode_manifest(&manifest, path).unwrap()).expect("valid SemVer");
        assert_eq!(validated.as_manifest().project.name.0, "demo");
        let mut changed = validated.as_manifest().clone();
        changed.dependencies.get_mut("example").unwrap().version = Some("invalid".into());
        assert_eq!(
            validate_manifest(&changed)
                .expect_err("invalid dependency range")
                .code,
            "config.dependency.version_invalid"
        );
        assert_eq!(
            validated.as_manifest().dependencies["example"]
                .version
                .as_deref(),
            Some("^1.2")
        );
    }
}
