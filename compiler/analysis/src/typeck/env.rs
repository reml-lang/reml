//! Configuration and environment utilities shared across type inference.
//!
//! Manages type-checking configuration, stage resolution, and environment bindings.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;

use serde_json::{Map, Value};

use super::capability::RuntimeCapability;
use super::scheme::Scheme;
use super::traits::model::{TraitIdentity, TraitObligation};
use super::types::{Type, TypeVariable};
use crate::cfg::{CfgBindingKind, CfgExclusion};
use crate::parser::ast::{TraitDecl, TypeAnnot, TypeDeclBody, TypeDeclVariantPayload};
use crate::semantics::typed::TypedExpr;
use crate::span::Span;
use indexmap::IndexMap;
use once_cell::sync::OnceCell;
use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;
use reml_contracts::stdlib_api::is_library_path;
use serde::{Deserialize, Serialize};
use smol_str::SmolStr;
use thiserror::Error;

#[derive(Debug, Clone)]
pub(super) struct ComptimeImplDependency {
    pub(super) label: String,
    pub(super) span: Span,
}

#[derive(Debug, Hash, PartialEq, Eq)]
pub struct EditorTypeReference {
    pub span: Span,
    pub spelling: String,
    pub definition: String,
    pub definition_span: Span,
    pub(super) constructor: Option<EditorConstructorMember>,
}

impl EditorTypeReference {
    pub fn path_span(&self) -> Span {
        self.constructor
            .as_ref()
            .map_or(self.span, |member| member.span)
    }
}

#[derive(Debug, Hash, PartialEq, Eq)]
pub(super) struct EditorConstructorMember {
    pub span: Span,
    pub spelling: String,
    pub variant: Option<String>,
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub struct EditorPrimitiveReference {
    pub span: Span,
    pub canonical: &'static str,
}

#[derive(Debug, Default)]
pub(super) struct EditorTypeReferenceSet {
    pub named: RefCell<HashSet<EditorTypeReference>>,
    pub primitives: RefCell<HashSet<EditorPrimitiveReference>>,
}

pub(super) type EditorTypeReferences = Rc<EditorTypeReferenceSet>;

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub struct EditorLocalReference {
    pub span: Span,
    pub binding: Span,
    pub shorthand_field: bool,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct EditorArgumentLabelReference {
    pub span: Span,
    pub binding: Span,
    pub definition_module: Option<String>,
}

#[derive(Debug)]
pub(super) struct EditorLocalReferences {
    pub name: String,
    pub occurrences: RefCell<HashSet<EditorLocalReference>>,
    pub argument_labels: RefCell<HashSet<EditorArgumentLabelReference>>,
    pub call_label_candidates: RefCell<HashMap<Span, Vec<String>>>,
    pub c_struct_field_candidates: RefCell<HashMap<Span, Vec<String>>>,
    pub function_pointers: RefCell<HashMap<Span, String>>,
}

/// Default output directory for dual-write.
const DEFAULT_DUALWRITE_ROOT: &str = "reports/dual-write/front-end";

/// Global type inference configuration.
static GLOBAL_TYPECHECK_CONFIG: OnceCell<TypecheckConfig> = OnceCell::new();

/// Compilation target used to validate `@cfg(target_...)` on native escape hatches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeTargetContext {
    /// The target triple.
    pub triple: Option<String>,
    /// The operating system name.
    pub os: String,
    /// The operating system family.
    pub family: String,
    /// The CPU architecture.
    pub arch: String,
}

/// コンパイル時評価の確定結果を再利用するための設定。
#[derive(Debug, Clone)]
pub struct ComptimeCacheOptions {
    pub directory: PathBuf,
    pub target: String,
}

/// Configuration for the type inference phase.
///
/// Collects the options used by each part of type inference. This configuration
/// was introduced as a starting point for W3 and W4.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypecheckConfig {
    /// Context used to resolve effect profiles and capability stages.
    pub effect_context: StageContext,
    /// `@requires_capability` の明示的なコンパイル側の Stage。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute_capability_grant: Option<StageId>,
    /// 明示的なコンパイル Stage を設定したオプションまたは設定元。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute_capability_grant_source: Option<String>,
    /// Mode for processing effect rows.
    pub type_row_mode: TypeRowMode,
    /// Configuration for the Recover extension.
    pub recover: RecoverConfig,
    /// Whether to allow experimental effects.
    pub experimental_effects: bool,
    /// Runtime capabilities supplied by the CLI.
    pub runtime_capabilities: Vec<RuntimeCapability>,
    /// Compilation target used to validate native escape hatch target predicates.
    pub native_target: Option<NativeTargetContext>,
    /// コンパイル時評価の保存先と対象環境。
    #[serde(skip)]
    pub comptime_cache: Option<ComptimeCacheOptions>,
    /// モジュールの検査結果の保存先。`None` なら保存も読み込みもしない。
    #[serde(skip)]
    pub incremental_cache_dir: Option<PathBuf>,
    /// 設定しない場合、評価が必要な式だけが診断を返す。
    #[serde(skip)]
    pub comptime_evaluator: Option<super::ComptimeEvaluator>,
    /// Whether type inference emits a detailed trace.
    pub trace_enabled: bool,
    /// Whether to enable release and production lints.
    pub production_lints: bool,
    /// パッケージ発行時に、公開関数のI/O借用の流れを検査する。
    pub publishes_package: bool,
}

impl TypecheckConfig {
    /// 権限属性に明示指定がなければ、コンパイル時の実行プロファイルの Stage を使う。
    pub fn attribute_capability_grant_stage(&self) -> &StageId {
        self.attribute_capability_grant
            .as_ref()
            .unwrap_or_else(|| self.effect_context.runtime.base_stage())
    }

    /// 権限属性のコンパイル Stage を決定した設定元。
    pub fn attribute_capability_grant_source(&self) -> &str {
        if self.attribute_capability_grant.is_some() {
            return self
                .attribute_capability_grant_source
                .as_deref()
                .unwrap_or("typecheck.attribute_capability_grant");
        }
        self.effect_context
            .stage_trace
            .iter()
            .find(|step| step.source == "selected_runtime_stage")
            .and_then(|step| step.note.as_deref())
            .unwrap_or("typecheck.effect_context.runtime")
    }

    /// Returns a builder initialized with the default configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::TypecheckConfig;
    ///
    /// let config = TypecheckConfig::builder().build();
    /// assert!(!config.trace_enabled);
    /// ```
    pub fn builder() -> TypecheckConfigBuilder {
        TypecheckConfigBuilder::default()
    }
}

impl Default for TypecheckConfig {
    /// Builds the default type inference configuration.
    fn default() -> Self {
        Self {
            effect_context: StageContext::default(),
            attribute_capability_grant: None,
            attribute_capability_grant_source: None,
            type_row_mode: TypeRowMode::Integrated,
            recover: RecoverConfig::default(),
            experimental_effects: false,
            runtime_capabilities: Vec::new(),
            native_target: None,
            comptime_cache: None,
            incremental_cache_dir: None,
            comptime_evaluator: super::driver::default_evaluator(),
            trace_enabled: false,
            production_lints: false,
            publishes_package: false,
        }
    }
}

/// Builder for a type inference configuration.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{TypecheckConfig, TypeRowMode};
///
/// let config = TypecheckConfig::builder()
///     .type_row_mode(TypeRowMode::DualWrite)
///     .build();
/// assert_eq!(config.type_row_mode, TypeRowMode::DualWrite);
/// ```
#[derive(Debug, Default)]
pub struct TypecheckConfigBuilder {
    effect_context: Option<StageContext>,
    attribute_capability_grant: Option<StageId>,
    attribute_capability_grant_source: Option<String>,
    type_row_mode: Option<TypeRowMode>,
    recover: Option<RecoverConfig>,
    experimental_effects: Option<bool>,
    runtime_capabilities: Option<Vec<RuntimeCapability>>,
    native_target: Option<NativeTargetContext>,
    trace_enabled: Option<bool>,
    production_lints: Option<bool>,
}

impl TypecheckConfigBuilder {
    /// Creates a builder initialized with defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the effect context.
    pub fn effect_context(mut self, ctx: StageContext) -> Self {
        self.effect_context = Some(ctx);
        self
    }

    /// `@requires_capability` が比較するコンパイル側の Stage を設定する。
    pub fn attribute_capability_grant(self, stage: StageId) -> Self {
        self.attribute_capability_grant_from(stage, "typecheck.attribute_capability_grant")
    }

    /// コンパイル Stage とその設定元を保持する。
    pub fn attribute_capability_grant_from(mut self, stage: StageId, source: &str) -> Self {
        self.attribute_capability_grant = Some(stage);
        self.attribute_capability_grant_source = Some(source.to_owned());
        self
    }

    /// Sets the type row mode.
    pub fn type_row_mode(mut self, mode: TypeRowMode) -> Self {
        self.type_row_mode = Some(mode);
        self
    }

    /// Replaces the recovery configuration.
    pub fn recover(mut self, recover: RecoverConfig) -> Self {
        self.recover = Some(recover);
        self
    }

    /// Sets whether experimental effects are allowed.
    pub fn experimental_effects(mut self, enabled: bool) -> Self {
        self.experimental_effects = Some(enabled);
        self
    }

    /// Sets the runtime capabilities.
    pub fn runtime_capabilities(mut self, capabilities: Vec<RuntimeCapability>) -> Self {
        self.runtime_capabilities = Some(capabilities);
        self
    }

    /// Sets the compilation target for matching native escape hatch predicates.
    pub fn native_target(mut self, target: NativeTargetContext) -> Self {
        self.native_target = Some(target);
        self
    }

    /// Sets whether to emit a trace.
    pub fn trace_enabled(mut self, enabled: bool) -> Self {
        self.trace_enabled = Some(enabled);
        self
    }

    /// Sets whether to enable release and production lints.
    pub fn production_lints(mut self, enabled: bool) -> Self {
        self.production_lints = Some(enabled);
        self
    }

    /// Finalizes the options and builds a type inference configuration.
    pub fn build(self) -> TypecheckConfig {
        TypecheckConfig {
            effect_context: self.effect_context.unwrap_or_default(),
            attribute_capability_grant: self.attribute_capability_grant,
            attribute_capability_grant_source: self.attribute_capability_grant_source,
            type_row_mode: self.type_row_mode.unwrap_or(TypeRowMode::Integrated),
            recover: self.recover.unwrap_or_default(),
            experimental_effects: self.experimental_effects.unwrap_or(false),
            runtime_capabilities: self.runtime_capabilities.unwrap_or_default(),
            native_target: self.native_target,
            comptime_cache: None,
            incremental_cache_dir: None,
            comptime_evaluator: super::driver::default_evaluator(),
            trace_enabled: self.trace_enabled.unwrap_or(false),
            production_lints: self.production_lints.unwrap_or(false),
            publishes_package: false,
        }
    }
}

/// Installs the global configuration.
///
/// # Errors
///
/// Returns `InstallConfigError::AlreadyInstalled` if the configuration has already been set.
pub fn install_config(config: TypecheckConfig) -> Result<(), InstallConfigError> {
    GLOBAL_TYPECHECK_CONFIG
        .set(config)
        .map_err(|_| InstallConfigError::AlreadyInstalled)
}

/// Returns the global configuration.
///
/// Initializes it with defaults on first access if necessary.
pub fn config() -> &'static TypecheckConfig {
    GLOBAL_TYPECHECK_CONFIG.get_or_init(TypecheckConfig::default)
}

/// Error returned by install_config.
#[derive(Debug, Error)]
pub enum InstallConfigError {
    /// The configuration has already been installed.
    #[error("TypecheckConfig はすでに設定済みです")]
    AlreadyInstalled,
}

pub use reml_syntax::streaming::StageTraceStep;

/// Sequence of stage resolution trace steps.
pub type StageTrace = Vec<StageTraceStep>;

/// Context for effect stages.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::StageContext;
///
/// let context = StageContext::default();
/// assert!(context.stage_trace.is_empty());
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StageContext {
    /// The runtime stage requirement.
    pub runtime: StageRequirement,
    /// The capability stage requirement.
    pub capability: StageRequirement,
    /// Trace of how the requirements were resolved.
    pub stage_trace: StageTrace,
}

impl Default for StageContext {
    fn default() -> Self {
        Self {
            runtime: StageRequirement::AtLeast(StageId::stable()),
            capability: StageRequirement::AtLeast(StageId::beta()),
            stage_trace: Vec::new(),
        }
    }
}

impl StageContext {
    /// CLIのオプション名を、採用した runtime Stage の設定元として記録する。
    pub fn set_runtime_stage_source(&mut self, source: &str) {
        if let Some(step) = self
            .stage_trace
            .iter_mut()
            .find(|step| step.source == "selected_runtime_stage")
        {
            step.note = Some(source.to_owned());
        }
    }

    /// Resolves the stage context from CLI, environment, and registry settings.
    ///
    /// # Notes
    ///
    /// - The default stage is resolved in CLI, registry, and environment order.
    pub fn resolve(
        cli_stage_override: Option<StageId>,
        runtime_stage_override: Option<StageRequirement>,
        capability_stage_override: Option<StageRequirement>,
        runtime_capabilities: &[RuntimeCapability],
        target_triple: Option<&str>,
    ) -> Self {
        let (registry, registry_path) = load_runtime_registry();
        let env_stage = stage_from_env_var(ENV_STAGE_VAR);
        let legacy_stage = stage_from_env_var(LEGACY_STAGE_VAR);
        let default_stage = cli_stage_override
            .clone()
            .or_else(|| registry.stage.clone())
            .or_else(|| env_stage.clone())
            .or_else(|| legacy_stage.clone())
            .unwrap_or_else(StageId::stable);
        let capability_stages = build_capability_stage_map(
            &registry,
            target_triple,
            &default_stage,
            runtime_capabilities,
        );
        let required_caps = unique_required_capabilities(runtime_capabilities);
        let mut stage_trace = build_stage_trace(
            cli_stage_override.as_ref(),
            env_stage.as_ref(),
            registry_path.as_ref(),
            &registry,
            &capability_stages,
            &required_caps,
        );
        let source = if runtime_stage_override.is_some() {
            "runtime_stage_override".to_owned()
        } else if cli_stage_override.is_some() {
            "--effect-stage".to_owned()
        } else if registry.stage.is_some() {
            registry_path.as_ref().map_or_else(
                || "capabilities.json".to_owned(),
                |path| path.display().to_string(),
            )
        } else if env_stage.is_some() {
            ENV_STAGE_VAR.to_owned()
        } else if legacy_stage.is_some() {
            LEGACY_STAGE_VAR.to_owned()
        } else {
            "既定値".to_owned()
        };
        let runtime = runtime_stage_override
            .unwrap_or_else(|| StageRequirement::AtLeast(default_stage.clone()));
        stage_trace.push(StageTraceStep {
            source: "selected_runtime_stage".to_owned(),
            stage: Some(runtime.base_stage().as_str().to_owned()),
            capability: None,
            note: Some(source),
            file: None,
            target: None,
        });
        let capability =
            capability_stage_override.unwrap_or_else(|| StageRequirement::AtLeast(StageId::beta()));
        Self {
            runtime,
            capability,
            stage_trace,
        }
    }
}

/// Identifier for a stage used by StageRequirement.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::StageId;
///
/// let stage = StageId::beta();
/// assert_eq!(stage.as_str(), "beta");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StageId(SmolStr);

impl StageId {
    /// Creates a stage identifier from a string.
    pub fn new(value: impl Into<SmolStr>) -> Self {
        Self(value.into())
    }

    /// Returns the default stable stage.
    pub fn stable() -> Self {
        Self::new("stable")
    }

    /// Returns the beta stage.
    pub fn beta() -> Self {
        Self::new("beta")
    }

    /// Returns the experimental stage.
    pub fn experimental() -> Self {
        Self::new("experimental")
    }

    /// Returns the stage name.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the numeric rank of the stage.
    fn rank_value(&self) -> u8 {
        match self.as_str().to_ascii_lowercase().as_str() {
            "stable" => 0,
            "beta" => 1,
            "experimental" => 2,
            _ => 3,
        }
    }

    /// Returns the higher-ranked of two stages.
    pub fn max(a: &StageId, b: &StageId) -> StageId {
        if a.rank_value() >= b.rank_value() {
            a.clone()
        } else {
            b.clone()
        }
    }
}

impl Default for StageId {
    /// Returns `stable` as the default.
    fn default() -> Self {
        Self::stable()
    }
}

/// Parses a stage identifier from a string.
impl FromStr for StageId {
    type Err = StageIdParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "stable" => Ok(StageId::stable()),
            "beta" => Ok(StageId::beta()),
            "experimental" | "exper" | "exp" => Ok(StageId::experimental()),
            other if !other.is_empty() => Ok(StageId::new(other)),
            _ => Err(StageIdParseError::Empty),
        }
    }
}

/// Error parsing a stage identifier.
#[derive(Debug, Error)]
pub enum StageIdParseError {
    /// The stage name was empty.
    #[error("stage_id が空です")]
    Empty,
}

/// A capability stage requirement.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{StageId, StageRequirement};
///
/// let requirement = StageRequirement::AtLeast(StageId::stable());
/// assert!(!requirement.is_exact());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StageRequirement {
    /// Requires an exact match with the specified stage.
    Exact(StageId),
    /// Accepts the specified or a higher-ranked stage.
    AtLeast(StageId),
}

impl StageRequirement {
    /// Returns the underlying stage.
    pub fn base_stage(&self) -> &StageId {
        match self {
            StageRequirement::Exact(stage) | StageRequirement::AtLeast(stage) => stage,
        }
    }

    /// Checks whether the requirement is exact.
    pub fn is_exact(&self) -> bool {
        matches!(self, StageRequirement::Exact(_))
    }

    /// Formats the requirement as a string label.
    pub fn label(&self) -> String {
        match self {
            StageRequirement::Exact(stage) => stage.as_str().to_string(),
            StageRequirement::AtLeast(stage) => format!("at_least:{}", stage.as_str()),
        }
    }

    /// Returns the underlying stage rank.
    pub fn rank(&self) -> u8 {
        self.base_stage().rank_value()
    }

    /// Checks whether this stage satisfies the given requirement.
    pub fn satisfies(&self, required: &StageRequirement) -> bool {
        let actual_rank = self.rank();
        let required_rank = required.rank();
        if actual_rank < required_rank {
            return false;
        }
        if required.is_exact() {
            actual_rank == required_rank
        } else {
            true
        }
    }

    /// Merges two requirements into an AtLeast requirement at the higher rank.
    pub fn merged_with(lhs: &StageRequirement, rhs: &StageRequirement) -> StageRequirement {
        let max_stage = StageId::max(lhs.base_stage(), rhs.base_stage());
        StageRequirement::AtLeast(max_stage)
    }
}

/// Environment variable for the effect stage.
const ENV_STAGE_VAR: &str = "REMLC_EFFECT_STAGE";
/// Legacy environment variable for the runtime stage.
const LEGACY_STAGE_VAR: &str = "REML_RUNTIME_STAGE";
/// Environment variable for the runtime capability registry.
const REGISTRY_ENV_VAR: &str = "REML_RUNTIME_CAPABILITIES";
/// Trace label for settings from run_config.
const RUN_CONFIG_NOTE: &str = "run_config.effects.required_capabilities";

#[derive(Debug, Clone)]
/// A capability entry in the registry.
struct CapabilityEntry {
    name: String,
    stage: Option<StageId>,
}

impl CapabilityEntry {
    /// Creates a capability entry from its name and stage.
    fn new(name: &str, stage: Option<StageId>) -> Option<Self> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        Some(Self {
            name: trimmed.to_ascii_lowercase(),
            stage,
        })
    }
}

#[derive(Debug, Clone)]
/// Contents of the runtime capability registry.
struct RuntimeCapabilityRegistry {
    stage: Option<StageId>,
    capabilities: Vec<CapabilityEntry>,
    overrides: Vec<(String, Vec<CapabilityEntry>)>,
}

impl RuntimeCapabilityRegistry {
    /// Returns an empty registry.
    fn empty() -> Self {
        Self {
            stage: None,
            capabilities: Vec::new(),
            overrides: Vec::new(),
        }
    }
}

/// Loads a registry file.
fn load_runtime_registry() -> (RuntimeCapabilityRegistry, Option<PathBuf>) {
    match env::var(REGISTRY_ENV_VAR) {
        Ok(raw) => {
            let path_string = raw.trim();
            if path_string.is_empty() {
                return (RuntimeCapabilityRegistry::empty(), None);
            }
            let path = PathBuf::from(path_string);
            let registry = load_registry_from_file(&path);
            (registry, Some(path))
        }
        Err(_) => (RuntimeCapabilityRegistry::empty(), None),
    }
}

/// Parses JSON into structured registry data.
fn load_registry_from_file(path: &Path) -> RuntimeCapabilityRegistry {
    let contents = match fs::read_to_string(path) {
        Ok(value) => value,
        Err(err) => {
            eprintln!(
                "[RUNTIME CAPABILITY] {} の読み込みに失敗しました: {err}",
                path.display()
            );
            return RuntimeCapabilityRegistry::empty();
        }
    };
    match serde_json::from_str::<Value>(&contents) {
        Ok(Value::Object(map)) => parse_registry_object(&map),
        Ok(_) => RuntimeCapabilityRegistry::empty(),
        Err(err) => {
            eprintln!(
                "[RUNTIME CAPABILITY] {} を JSON として解析できません: {err}",
                path.display()
            );
            RuntimeCapabilityRegistry::empty()
        }
    }
}

/// Interprets the registry's root object.
fn parse_registry_object(map: &Map<String, Value>) -> RuntimeCapabilityRegistry {
    let stage = map.get("stage").and_then(parse_stage_opt);
    let capabilities = map
        .get("capabilities")
        .map(parse_capability_entries)
        .unwrap_or_default();
    let overrides = map
        .get("overrides")
        .and_then(|value| value.as_object())
        .map(|entries| {
            entries
                .iter()
                .filter_map(|(target, data)| {
                    let normalized_target = normalize_key(target);
                    let parsed = parse_override_section(data);
                    if parsed.is_empty() {
                        None
                    } else {
                        Some((normalized_target, parsed))
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    RuntimeCapabilityRegistry {
        stage,
        capabilities,
        overrides,
    }
}

/// Normalizes capability definitions to an array.
fn parse_capability_entries(value: &Value) -> Vec<CapabilityEntry> {
    match value {
        Value::String(name) => CapabilityEntry::new(name, None).into_iter().collect(),
        Value::Array(items) => items.iter().flat_map(parse_capability_entries).collect(),
        Value::Object(map) => {
            if let Some(name) = map.get("name").and_then(|value| value.as_str()) {
                CapabilityEntry::new(name, map.get("stage").and_then(parse_stage_opt))
                    .into_iter()
                    .collect()
            } else {
                map.iter()
                    .filter_map(|(cap_name, data)| {
                        CapabilityEntry::new(cap_name, parse_stage_opt(data))
                    })
                    .collect()
            }
        }
        _ => Vec::new(),
    }
}

/// Interprets the overrides section.
fn parse_override_section(value: &Value) -> Vec<CapabilityEntry> {
    match value {
        Value::Object(map) => {
            let stage_override = map.get("stage").and_then(parse_stage_opt);
            let capabilities_value = map.get("capabilities").unwrap_or(value);
            let mut entries = parse_capability_entries(capabilities_value);
            if let Some(stage) = stage_override {
                for entry in &mut entries {
                    if entry.stage.is_none() {
                        entry.stage = Some(stage.clone());
                    }
                }
            }
            entries
        }
        other => parse_capability_entries(other),
    }
}

/// Interprets a stage field.
fn parse_stage_opt(value: &Value) -> Option<StageId> {
    match value {
        Value::String(stage) => StageId::from_str(stage).ok(),
        Value::Object(map) => map.get("stage").and_then(parse_stage_opt),
        _ => None,
    }
}

/// Reads the stage from an environment variable.
fn stage_from_env_var(key: &str) -> Option<StageId> {
    env::var(key)
        .ok()
        .and_then(|value| StageId::from_str(&value).ok())
}

/// Normalizes a string key.
fn normalize_key(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

/// Lists required capabilities without duplicates.
fn unique_required_capabilities(capabilities: &[RuntimeCapability]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for capability in capabilities {
        let normalized = normalize_key(capability.id());
        if normalized.is_empty() || !seen.insert(normalized.clone()) {
            continue;
        }
        result.push(normalized);
    }
    result
}

/// Builds the capability stage map from the registry and CLI.
fn build_capability_stage_map(
    registry: &RuntimeCapabilityRegistry,
    target_triple: Option<&str>,
    default_stage: &StageId,
    runtime_capabilities: &[RuntimeCapability],
) -> Vec<(String, StageId)> {
    let mut entries = registry.capabilities.clone();
    if let Some(triple) = target_triple {
        let normalized_target = normalize_key(triple);
        for (target_key, overrides) in &registry.overrides {
            if target_key == &normalized_target {
                entries.extend(overrides.clone());
            }
        }
    }
    for capability in runtime_capabilities {
        if let Some(entry) = CapabilityEntry::new(capability.id().as_str(), None) {
            entries.push(entry);
        }
    }
    dedup_capability_entries(entries, default_stage)
}

/// Deduplicates capabilities, retaining the last entry for each name.
fn dedup_capability_entries(
    entries: Vec<CapabilityEntry>,
    default_stage: &StageId,
) -> Vec<(String, StageId)> {
    let mut accumulator = Vec::new();
    for mut entry in entries {
        let normalized = normalize_key(&entry.name);
        if normalized.is_empty() {
            continue;
        }
        accumulator.retain(|(existing, _)| existing != &normalized);
        let stage = entry.stage.take().unwrap_or_else(|| default_stage.clone());
        accumulator.push((normalized, stage));
    }
    accumulator
}

/// Builds the stage resolution trace.
fn build_stage_trace(
    cli_stage: Option<&StageId>,
    env_stage: Option<&StageId>,
    registry_path: Option<&PathBuf>,
    registry: &RuntimeCapabilityRegistry,
    capability_stages: &[(String, StageId)],
    required_caps: &[String],
) -> StageTrace {
    let mut trace = Vec::new();
    trace.push(stage_trace_cli_step(cli_stage));
    trace.push(stage_trace_env_step(env_stage, ENV_STAGE_VAR));
    let required_set: HashSet<String> = required_caps.iter().cloned().collect();
    for (capability, stage) in capability_stages {
        if required_set.contains(capability) {
            trace.push(stage_trace_run_config(capability, stage));
        }
    }
    if let Some(path) = registry_path {
        trace.push(stage_trace_registry(path, registry.stage.as_ref()));
    }
    trace.extend(stage_trace_override_steps(registry, registry_path));
    trace
}

/// Builds a trace step for the CLI options.
fn stage_trace_cli_step(stage: Option<&StageId>) -> StageTraceStep {
    let note = if let Some(stage) = stage {
        Some(format!("--effect-stage {}", stage.as_str()))
    } else {
        Some("not provided".to_string())
    };
    StageTraceStep {
        source: "cli_option".to_string(),
        stage: stage.map(|value| value.as_str().to_string()),
        capability: None,
        note,
        file: None,
        target: None,
    }
}

/// Builds a trace step for an environment variable.
fn stage_trace_env_step(stage: Option<&StageId>, var_name: &str) -> StageTraceStep {
    let note = if stage.is_some() {
        Some(var_name.to_string())
    } else {
        Some(format!("{var_name} not set"))
    };
    StageTraceStep {
        source: "env_var".to_string(),
        stage: stage.map(|value| value.as_str().to_string()),
        capability: None,
        note,
        file: None,
        target: None,
    }
}

/// Builds trace steps for run_config settings.
fn stage_trace_run_config(capability: &str, stage: &StageId) -> StageTraceStep {
    StageTraceStep {
        source: "run_config".to_string(),
        stage: Some(stage.as_str().to_string()),
        capability: Some(capability.to_string()),
        note: Some(RUN_CONFIG_NOTE.to_string()),
        file: None,
        target: None,
    }
}

/// Builds a trace step for registry settings.
fn stage_trace_registry(path: &Path, stage: Option<&StageId>) -> StageTraceStep {
    StageTraceStep {
        source: "capability_json".to_string(),
        stage: stage.map(|value| value.as_str().to_string()),
        capability: None,
        note: None,
        file: Some(path.display().to_string()),
        target: None,
    }
}

/// Builds trace steps for target-specific overrides.
fn stage_trace_override_steps(
    registry: &RuntimeCapabilityRegistry,
    registry_path: Option<&PathBuf>,
) -> StageTrace {
    registry
        .overrides
        .iter()
        .map(|(target_key, entries)| {
            let stage_candidate = entries
                .first()
                .and_then(|entry| entry.stage.clone())
                .or_else(|| registry.stage.clone());
            StageTraceStep {
                source: "runtime_candidate".to_string(),
                stage: stage_candidate.map(|value| value.as_str().to_string()),
                capability: None,
                note: None,
                file: registry_path.map(|path| path.display().to_string()),
                target: Some(target_key.clone()),
            }
        })
        .collect()
}

/// Mode for processing type rows.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::TypeRowMode;
///
/// let mode = TypeRowMode::DualWrite;
/// assert_eq!(mode, TypeRowMode::DualWrite);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeRowMode {
    /// Records metadata only.
    MetadataOnly,
    /// Enables dual-write.
    DualWrite,
    /// Uses integrated processing.
    Integrated,
}

impl Default for TypeRowMode {
    /// Returns `Integrated` as the default.
    fn default() -> Self {
        TypeRowMode::Integrated
    }
}

impl FromStr for TypeRowMode {
    type Err = TypeRowModeParseError;

    /// Parses a type row mode from a string.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "metadata-only" | "metadata_only" | "metadata" => Ok(TypeRowMode::MetadataOnly),
            "dual-write" | "dual_write" | "dual" | "dualwrite" => Ok(TypeRowMode::DualWrite),
            "integrated" | "full" | "default" | "ty-integrated" => Ok(TypeRowMode::Integrated),
            other => Err(TypeRowModeParseError(other.to_string())),
        }
    }
}

/// Error parsing a type row mode.
#[derive(Debug, Error)]
#[error("未知の type_row_mode: {0}")]
pub struct TypeRowModeParseError(String);

/// Controls the behavior of the Recover extension.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::RecoverConfig;
///
/// let config = RecoverConfig::default();
/// assert!(config.emit_expected_tokens);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoverConfig {
    /// Whether to emit expected tokens.
    pub emit_expected_tokens: bool,
    /// Whether to emit context information.
    pub emit_context: bool,
    /// Maximum number of suggestions.
    pub max_suggestions: usize,
}

impl Default for RecoverConfig {
    /// Returns the default recovery configuration.
    fn default() -> Self {
        Self {
            emit_expected_tokens: true,
            emit_context: true,
            max_suggestions: 3,
        }
    }
}

/// Manages dual-write output.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::DualWriteGuards;
///
/// let tempdir = tempfile::tempdir().expect("tempdir");
/// let guards = DualWriteGuards::with_root(tempdir.path(), "run", "case").expect("guards");
/// assert!(guards.root().exists());
/// ```
#[derive(Debug, Clone)]
pub struct DualWriteGuards {
    root: PathBuf,
    run_label: SmolStr,
    case_label: SmolStr,
}

impl DualWriteGuards {
    /// Uses the default root or the value of `REML_FRONTEND_DUALWRITE_ROOT`.
    pub fn new(run_label: impl Into<SmolStr>, case_label: impl Into<SmolStr>) -> io::Result<Self> {
        let base = std::env::var("REML_FRONTEND_DUALWRITE_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(DEFAULT_DUALWRITE_ROOT));
        Self::with_root(base, run_label, case_label)
    }

    /// Creates an output manager with an explicit root directory.
    pub fn with_root(
        base: impl Into<PathBuf>,
        run_label: impl Into<SmolStr>,
        case_label: impl Into<SmolStr>,
    ) -> io::Result<Self> {
        let run_label = sanitize_label(run_label.into());
        let case_label = sanitize_label(case_label.into());
        let base = base.into();
        let root = base.join(run_label.as_str()).join(case_label.as_str());
        fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            run_label,
            case_label,
        })
    }

    /// Returns the root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns label information.
    pub fn labels(&self) -> (&SmolStr, &SmolStr) {
        (&self.run_label, &self.case_label)
    }

    /// Joins the relative path to the root directory.
    pub fn path(&self, relative: impl AsRef<Path>) -> PathBuf {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        path
    }

    /// Writes formatted JSON.
    pub fn write_json<T: Serialize>(
        &self,
        relative: impl AsRef<Path>,
        value: &T,
    ) -> io::Result<PathBuf> {
        let path = self.path(relative);
        let json = serde_json::to_vec_pretty(value)?;
        fs::write(&path, json)?;
        Ok(path)
    }

    /// Writes a byte sequence.
    pub fn write_bytes(
        &self,
        relative: impl AsRef<Path>,
        bytes: impl AsRef<[u8]>,
    ) -> io::Result<PathBuf> {
        let path = self.path(relative);
        fs::write(&path, bytes)?;
        Ok(path)
    }
}

/// Normalizes a label for use in a file path.
fn sanitize_label(label: SmolStr) -> SmolStr {
    let mut sanitized = String::with_capacity(label.len());
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            sanitized.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() || ch == '.' || ch == '/' {
            sanitized.push('_');
        }
    }
    if sanitized.is_empty() {
        sanitized.push_str("case");
    }
    SmolStr::new(sanitized)
}

/// A binding stored in the type environment.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{Binding, BuiltinType, Scheme, Type};
///
/// let binding = Binding::new(Scheme::simple(Type::builtin(BuiltinType::Int)));
/// assert_eq!(binding.scheme.ty.to_string(), "Int");
/// ```
#[derive(Debug, Clone)]
pub struct Binding {
    /// The bound type scheme.
    pub scheme: Scheme,
    /// Whether the binding is mutable.
    pub mutable: bool,
    /// Whether a `use` declaration introduced the binding.
    pub imported: bool,
    /// Whether the value was defined at module scope.
    pub(crate) module_value: bool,
    /// 値として確定した `comptime let` の初期化式。
    pub(crate) comptime_value: Option<Arc<TypedExpr>>,
    /// 範囲パターンの境界に使える、評価済みのスカラ定数。
    pub(crate) pattern_constant: Option<Arc<TypedExpr>>,
    /// Source of a checked immutable local value.
    pub(crate) local_value_span: Option<Span>,
    /// 不変の構造値の中で、標準の等値アサーションを参照する位置。
    pub(crate) assertion_value: Option<Rc<AssertionValue>>,
    /// Lexical origin of a mutable binding introduced by a local `var`.
    pub(crate) local_var_span: Option<Span>,
    /// 旧依存成果物には、効果行を確定する情報が記録されていない。
    pub(crate) effect_rebuild_required: bool,
    editor_binding: Option<Span>,
    /// Semantic definition identity used to resolve a direct function call independently of its source spelling.
    pub semantic_definition: Option<reml_analysis_model::semantic_query::SemanticDefinitionIdentity>,
}

#[derive(Debug)]
pub(crate) enum AssertionValue {
    Equal,
    Record(BTreeMap<String, Rc<Self>>),
    Tuple(BTreeMap<usize, Rc<Self>>),
}

/// Role of a name in the standard library surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceRole {
    /// The public canonical name defined by the specification.
    CanonicalPublic,
    /// A public compatibility alias that shares the canonical name's identity.
    CompatibilityAlias,
    /// An internal frontend helper hidden from source name resolution.
    InternalHelper,
    /// A language prelude or built-in name.
    PreludeBuiltin,
    /// A user-defined surface outside the standard library.
    UserDefined,
    /// A user-defined native callable from an `extern` declaration.
    UserExtern,
}

/// Visibility of a standard library surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceVisibility {
    /// Public under its fully qualified path.
    Public,
    /// Public under a short name after import or re-export.
    Imported,
    /// Always visible as a prelude name.
    Prelude,
    /// Internal and hidden from source name resolution.
    Internal,
    /// User-defined surface.
    User,
}

/// Standard library surface metadata, including owner, role, and canonical target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceMetadata {
    /// The owner namespace in the specification or implementation.
    pub owner_namespace: String,
    /// The name's role.
    pub role: SurfaceRole,
    /// Visibility in source.
    pub visibility: SurfaceVisibility,
    /// The public canonical path this name resolves to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_name: Option<String>,
    /// Stable standard API path for a binding whose public name changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) api_identity_path: Option<String>,
    /// Whether the declaration uses the standard C calling convention with fixed arguments.
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) extern_c_address: bool,
    /// Whether a direct C call can supply arguments after the fixed parameters.
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) extern_c_variadic: bool,
}

impl SurfaceMetadata {
    /// Default metadata for a user-defined surface.
    fn user_defined() -> Self {
        Self {
            owner_namespace: "user".to_string(),
            role: SurfaceRole::UserDefined,
            visibility: SurfaceVisibility::User,
            canonical_name: None,
            api_identity_path: None,
            extern_c_address: false,
            extern_c_variadic: false,
        }
    }

    /// Metadata for a user-defined `extern` surface.
    pub(crate) fn user_extern(extern_c_address: bool, extern_c_variadic: bool) -> Self {
        Self {
            owner_namespace: "user".to_string(),
            role: SurfaceRole::UserExtern,
            visibility: SurfaceVisibility::User,
            canonical_name: None,
            api_identity_path: None,
            extern_c_address,
            extern_c_variadic,
        }
    }

    /// Builds standard library surface metadata.
    pub fn stdlib(
        owner_namespace: impl Into<String>,
        role: SurfaceRole,
        visibility: SurfaceVisibility,
        canonical_name: Option<impl Into<String>>,
    ) -> Self {
        Self {
            owner_namespace: owner_namespace.into(),
            role,
            visibility,
            canonical_name: canonical_name.map(Into::into),
            api_identity_path: None,
            extern_c_address: false,
            extern_c_variadic: false,
        }
    }
}

/// Named surface metadata for an audit dump.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceAuditEntry {
    /// The name registered in the registry.
    pub name: String,
    /// Surface metadata.
    #[serde(flatten)]
    pub metadata: SurfaceMetadata,
}

impl Binding {
    /// Creates a binding with default flags.
    pub fn new(scheme: Scheme) -> Self {
        Self {
            scheme,
            mutable: false,
            imported: false,
            module_value: false,
            comptime_value: None,
            pattern_constant: None,
            local_value_span: None,
            assertion_value: None,
            local_var_span: None,
            effect_rebuild_required: false,
            editor_binding: None,
            semantic_definition: None,
        }
    }

    /// Creates a binding with the given flags.
    pub fn with_flags(mut scheme: Scheme, mutable: bool, imported: bool) -> Self {
        if mutable {
            scheme.ty.forget_call_effects();
            scheme.effects.clear();
        }
        Self {
            scheme,
            mutable,
            imported,
            module_value: false,
            comptime_value: None,
            pattern_constant: None,
            local_value_span: None,
            assertion_value: None,
            local_var_span: None,
            effect_rebuild_required: false,
            editor_binding: None,
            semantic_definition: None,
        }
    }

    pub fn with_semantic_definition(
        scheme: Scheme,
        semantic_definition: reml_analysis_model::semantic_query::SemanticDefinitionIdentity,
    ) -> Self {
        Self {
            scheme,
            mutable: false,
            imported: false,
            module_value: false,
            comptime_value: None,
            pattern_constant: None,
            local_value_span: None,
            assertion_value: None,
            local_var_span: None,
            effect_rebuild_required: false,
            editor_binding: None,
            semantic_definition: Some(semantic_definition),
        }
    }
}

/// Kind of type declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeDeclKind {
    /// A type alias.
    Alias,
    /// A newtype declaration.
    Newtype,
    /// A sum type.
    Sum,
    /// C ABI の固定レイアウトを持つ構造体。
    CStruct,
    /// An opaque type.
    Opaque,
}

/// Type declaration information stored in the type environment.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{TypeDeclBinding, TypeDeclKind};
/// use reml_frontend::span::Span;
///
/// let binding = TypeDeclBinding::new(
///     "Result",
///     vec!["T".to_string()],
///     TypeDeclKind::Sum,
///     None,
///     Span { start: 0, end: 0 },
///     None,
/// );
/// assert_eq!(binding.name, "Result");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeDeclBinding {
    /// The declaration name.
    pub name: String,
    /// The generic parameter names.
    pub generics: Vec<String>,
    /// Public trait constraints for each type argument in generic parameter order.
    pub generic_constraints: Vec<Vec<String>>,
    /// The declaration kind.
    pub kind: TypeDeclKind,
    /// 非公開の列挙型。公開エイリアスを経由しても構築子やペイロードを公開しない。
    pub(super) private_sum: bool,
    /// The declaration body.
    pub body: Option<TypeDeclBody>,
    /// 構造体のフィールドを宣言順に保持する。
    pub record_fields: Vec<crate::parser::ast::TypeRecordField>,
    /// Span of the entire declaration.
    pub span: Span,
    /// Span of the declaration body.
    pub body_span: Option<Span>,
}

impl TypeDeclBinding {
    /// Builds type declaration information.
    pub fn new(
        name: impl Into<String>,
        generics: Vec<String>,
        kind: TypeDeclKind,
        body: Option<TypeDeclBody>,
        span: Span,
        body_span: Option<Span>,
    ) -> Self {
        Self {
            name: name.into(),
            generic_constraints: vec![Vec::new(); generics.len()],
            generics,
            kind,
            private_sum: false,
            body,
            record_fields: Vec::new(),
            span,
            body_span,
        }
    }
}

/// Constructor information for a sum type.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::TypeConstructorBinding;
/// use reml_frontend::span::Span;
///
/// let binding = TypeConstructorBinding::new(
///     "Some",
///     "Option",
///     vec!["T".to_string()],
///     None,
///     Span { start: 0, end: 0 },
/// );
/// assert_eq!(binding.parent, "Option");
/// ```
#[derive(Debug, Clone)]
pub struct TypeConstructorBinding {
    /// The constructor name.
    pub name: String,
    /// The parent type name.
    pub parent: String,
    /// The generic parameter names.
    pub generics: Vec<String>,
    /// The payload information.
    pub payload: Option<TypeDeclVariantPayload>,
    /// The constructor span.
    pub span: Span,
}

#[derive(Debug, Clone)]
pub(crate) struct AssociatedTypeProjectionRule {
    pub trait_name: String,
    pub self_pattern: TypeAnnot,
    pub argument_patterns: Vec<TypeAnnot>,
    pub item_name: String,
    pub generic_names: Vec<String>,
    pub value: TypeAnnot,
}

impl TypeConstructorBinding {
    /// Builds type constructor information.
    pub fn new(
        name: impl Into<String>,
        parent: impl Into<String>,
        generics: Vec<String>,
        payload: Option<TypeDeclVariantPayload>,
        span: Span,
    ) -> Self {
        Self {
            name: name.into(),
            parent: parent.into(),
            generics,
            payload,
            span,
        }
    }
}

/// Copy-on-write wrapper for the large `TypeEnv` tables.
///
/// Cloning only bumps a reference count; the table is copied on the first write through
/// `DerefMut`, so a cloned scope never observes writes made through another clone.
#[derive(Debug)]
pub(super) struct Shared<T>(Rc<T>);

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Self(Rc::new(value))
    }
}

impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Self(Rc::new(T::default()))
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<'a, T> IntoIterator for &'a Shared<T>
where
    &'a T: IntoIterator,
{
    type Item = <&'a T as IntoIterator>::Item;
    type IntoIter = <&'a T as IntoIterator>::IntoIter;
    fn into_iter(self) -> Self::IntoIter {
        (&*self.0).into_iter()
    }
}

impl<T: Clone> std::ops::DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Rc::make_mut(&mut self.0)
    }
}

#[derive(Debug, Clone)]
pub(super) struct ValueBindingsSnapshot {
    bindings: Shared<IndexMap<String, Binding>>,
    binding_surfaces: Shared<IndexMap<String, SurfaceMetadata>>,
}

/// Environment used during type inference.
///
/// Call `enter_scope` to create a child scope and `exit_scope` to return to its parent.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{BuiltinType, Scheme, Type, TypeEnv};
///
/// let mut env = TypeEnv::new();
/// env.insert("x", Scheme::simple(Type::builtin(BuiltinType::Int)));
/// assert!(env.lookup("x").is_some());
/// ```
#[derive(Debug, Clone)]
pub struct TypeEnv {
    bindings: Shared<IndexMap<String, Binding>>,
    /// 検査中の関数の型引数。本体の束縛では総称化しない。
    rigid_type_variables: Shared<HashSet<TypeVariable>>,
    requested_comptime_lengths:
        Option<Rc<RefCell<BTreeMap<String, Option<ComptimeImplDependency>>>>>,
    comptime_trait_scope: Option<Rc<super::driver::ComptimeTraitScope>>,
    comptime_projections: Rc<RefCell<HashMap<String, i64>>>,
    comptime_cache: Option<Rc<super::driver::ComptimeCache>>,
    pub(super) comptime_evaluator: Option<super::ComptimeEvaluator>,
    inherent_items: Shared<HashSet<String>>,
    /// 算出プロパティの（固有implの型名かトレイト名, 名前）。
    props: Shared<HashSet<(String, String)>>,
    active_patterns: Shared<IndexMap<String, (Type, Type, bool)>>,
    binding_surfaces: Shared<IndexMap<String, SurfaceMetadata>>,
    imported_names: Shared<HashSet<String>>,
    imported_namespace_aliases: Shared<HashSet<String>>,
    imported_namespace_targets: Shared<IndexMap<String, String>>,
    type_decls: Shared<IndexMap<String, TypeDeclBinding>>,
    type_decl_surfaces: Shared<IndexMap<String, SurfaceMetadata>>,
    type_constructors: Shared<IndexMap<String, TypeConstructorBinding>>,
    type_constructor_surfaces: Shared<IndexMap<String, SurfaceMetadata>>,
    trait_identities: Shared<IndexMap<String, TraitIdentity>>,
    trait_arities: Shared<IndexMap<String, usize>>,
    trait_associated_items: Shared<IndexMap<TraitIdentity, Vec<String>>>,
    trait_declarations: Shared<HashMap<TraitIdentity, Rc<TraitDecl>>>,
    associated_type_assumptions: Shared<Vec<TraitObligation>>,
    associated_type_projection_rules: Shared<Vec<AssociatedTypeProjectionRule>>,
    associated_type_projection_fuel: Rc<Cell<usize>>,
    editor_type_references: Option<EditorTypeReferences>,
    editor_local_references: Option<Rc<EditorLocalReferences>>,
    generalizable_results: Rc<[SemanticDefinitionIdentity]>,
    cfg_exclusions: Rc<[CfgExclusion]>,
    effect_operations: Rc<HashMap<String, HashSet<String>>>,
    parent: Option<Box<TypeEnv>>,
}

impl Default for TypeEnv {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeEnv {
    /// Creates an empty type environment.
    pub fn new() -> Self {
        Self {
            bindings: Shared::default(),
            rigid_type_variables: Shared::default(),
            requested_comptime_lengths: None,
            comptime_trait_scope: None,
            comptime_projections: Rc::default(),
            comptime_cache: None,
            comptime_evaluator: super::driver::default_evaluator(),
            inherent_items: Shared::default(),
            props: Shared::default(),
            active_patterns: Shared::default(),
            binding_surfaces: Shared::default(),
            imported_names: Shared::default(),
            imported_namespace_aliases: Shared::default(),
            imported_namespace_targets: Shared::default(),
            type_decls: Shared::default(),
            type_decl_surfaces: Shared::default(),
            type_constructors: Shared::default(),
            type_constructor_surfaces: Shared::default(),
            trait_identities: Shared::default(),
            trait_arities: Shared::default(),
            trait_associated_items: Shared::default(),
            trait_declarations: Shared::default(),
            associated_type_assumptions: Shared::default(),
            associated_type_projection_rules: Shared::default(),
            associated_type_projection_fuel: Rc::new(Cell::new(0)),
            editor_type_references: None,
            editor_local_references: None,
            generalizable_results: Rc::default(),
            cfg_exclusions: Rc::default(),
            effect_operations: Rc::default(),
            parent: None,
        }
    }

    pub(super) fn is_value_bindings_empty(&self) -> bool {
        self.bindings.is_empty() && self.binding_surfaces.is_empty() && self.parent.is_none()
    }

    pub(super) fn value_bindings_snapshot(&self) -> ValueBindingsSnapshot {
        ValueBindingsSnapshot {
            bindings: self.bindings.clone(),
            binding_surfaces: self.binding_surfaces.clone(),
        }
    }

    pub(super) fn apply_value_bindings_snapshot(&mut self, snapshot: &ValueBindingsSnapshot) {
        self.bindings = snapshot.bindings.clone();
        self.binding_surfaces = snapshot.binding_surfaces.clone();
    }

    pub(super) fn trait_identities_table(&self) -> &IndexMap<String, TraitIdentity> {
        &self.trait_identities
    }

    pub(crate) fn set_cfg_exclusions(&mut self, exclusions: Vec<CfgExclusion>) {
        self.cfg_exclusions = exclusions.into();
    }

    pub(crate) fn cfg_exclusions(
        &self,
        span: Span,
        name: &str,
    ) -> impl Iterator<Item = &CfgExclusion> {
        let name = name.replace("::", ".");
        let bare = !name.contains('.');
        let expanded = name.split_once('.').and_then(|(alias, member)| {
            self.imported_namespace_target(alias)
                .map(|owner| format!("{owner}.{member}"))
        });
        let name = expanded.unwrap_or(name);
        let local_effect = !name.starts_with("package.") && !name.starts_with("root.");
        let canonical = name
            .strip_prefix("package.")
            .or_else(|| name.strip_prefix("root."))
            .unwrap_or(&name)
            .to_owned();
        self.cfg_exclusions.iter().filter(move |excluded| {
            excluded.qualified_name.as_deref() == Some(canonical.as_str())
                || (bare || local_effect && excluded.kind == CfgBindingKind::Effect)
                    && excluded.source_module.is_none()
                    && excluded.name == canonical
                    && excluded
                        .visible_in
                        .is_none_or(|scope| scope.start <= span.start && span.end <= scope.end)
        })
    }

    pub(crate) fn set_effect_operations(&mut self, operations: HashMap<String, HashSet<String>>) {
        self.effect_operations = Rc::new(operations);
    }

    pub(crate) fn cfg_excluded_effects(
        &self,
        span: Span,
        name: &str,
    ) -> impl Iterator<Item = &CfgExclusion> {
        let live = match name.rsplit_once("::") {
            Some((owner, operation)) => self
                .effect_operations
                .get(owner)
                .is_some_and(|operations| operations.contains(operation)),
            None => self.effect_operations.contains_key(name),
        };
        self.cfg_exclusions(span, name)
            .filter(move |excluded| !live && excluded.kind == CfgBindingKind::Effect)
    }

    pub(crate) fn insert_active_pattern(
        &mut self,
        name: String,
        input: Type,
        payload: Type,
        partial: bool,
    ) {
        self.active_patterns.insert(name, (input, payload, partial));
    }

    pub(crate) fn lookup_active_pattern(&self, name: &str) -> Option<&(Type, Type, bool)> {
        self.active_patterns
            .get(name)
            .or_else(|| self.parent.as_ref()?.lookup_active_pattern(name))
    }

    pub(crate) fn insert_impl_item(&mut self, symbol: String, scheme: Scheme, inherent: bool) {
        if inherent {
            self.inherent_items.insert(symbol.clone());
        }
        self.insert(symbol, scheme);
    }

    pub(crate) fn insert_inherent_symbol(&mut self, symbol: String) {
        self.inherent_items.insert(symbol);
    }

    pub(crate) fn insert_prop(&mut self, owner: &str, name: &str) {
        self.props
            .insert((prop_owner_key(owner).to_owned(), name.to_owned()));
    }

    pub(crate) fn is_prop(&self, owner: &str, name: &str) -> bool {
        self.props
            .contains(&(prop_owner_key(owner).to_owned(), name.to_owned()))
            || self
                .parent
                .as_deref()
                .is_some_and(|parent| parent.is_prop(owner, name))
    }

    /// 存在しないフィールドの診断に添える、算出プロパティの案内。
    pub(crate) fn prop_field_hint(&self, name: &str) -> &'static str {
        if self.has_prop_named(name) {
            "（同じ名前の算出プロパティはフィールドではないため、ここには書けません）"
        } else {
            ""
        }
    }

    pub(crate) fn has_prop_named(&self, name: &str) -> bool {
        self.props.iter().any(|(_, prop)| prop == name)
            || self
                .parent
                .as_deref()
                .is_some_and(|parent| parent.has_prop_named(name))
    }

    pub(crate) fn is_inherent_item(&self, symbol: &str) -> bool {
        self.inherent_items.contains(symbol)
            || self
                .parent
                .as_deref()
                .is_some_and(|parent| parent.is_inherent_item(symbol))
    }

    pub(crate) fn inherent_item_symbols(&self) -> impl Iterator<Item = &str> {
        std::iter::successors(Some(self), |env| env.parent.as_deref())
            .flat_map(|env| env.inherent_items.iter().map(String::as_str))
    }

    /// Adds a value binding.
    pub fn insert(&mut self, name: impl Into<String>, scheme: Scheme) {
        let name = name.into();
        self.bindings.insert(name.clone(), Binding::new(scheme));
        self.binding_surfaces
            .insert(name, SurfaceMetadata::user_defined());
    }

    /// Adds a value binding with surface metadata.
    pub(crate) fn insert_with_surface(
        &mut self,
        name: impl Into<String>,
        scheme: Scheme,
        metadata: SurfaceMetadata,
    ) {
        let name = name.into();
        self.bindings.insert(name.clone(), Binding::new(scheme));
        self.binding_surfaces.insert(name, metadata);
    }

    /// Adds a value binding with additional flags.
    pub fn insert_with_flags(
        &mut self,
        name: impl Into<String>,
        scheme: Scheme,
        mutable: bool,
        imported: bool,
    ) {
        let name = name.into();
        self.bindings
            .insert(name.clone(), Binding::with_flags(scheme, mutable, imported));
        self.binding_surfaces
            .insert(name, SurfaceMetadata::user_defined());
    }

    /// Registers a direct function binding with its canonical definition identity.
    pub fn insert_semantic_definition(
        &mut self,
        name: impl Into<String>,
        scheme: Scheme,
        definition: reml_analysis_model::semantic_query::SemanticDefinitionIdentity,
    ) {
        let name = name.into();
        self.bindings.insert(
            name.clone(),
            Binding::with_semantic_definition(scheme, definition),
        );
        self.binding_surfaces
            .insert(name, SurfaceMetadata::user_defined());
    }

    /// Looks up a binding by name.
    pub fn lookup(&self, name: &str) -> Option<&Binding> {
        if let Some(binding) = self.bindings.get(name) {
            Some(binding)
        } else {
            self.parent
                .as_deref()
                .and_then(|parent| parent.lookup(name))
        }
    }

    /// Returns whether the name currently refers to a binding outside every function.
    pub(crate) fn is_module_scope(&self) -> bool {
        self.parent.is_none()
    }

    pub(crate) fn resolves_to_module_scope(&self, name: &str) -> bool {
        std::iter::successors(Some(self), |scope| scope.parent.as_deref())
            .find(|scope| scope.bindings.contains_key(name))
            .is_some_and(|scope| scope.parent.is_none())
    }

    /// Looks up a parameter or a variable of the enclosing function.
    pub(crate) fn lookup_local(&self, name: &str) -> Option<&Binding> {
        let binding = self.lookup(name)?;
        let declared_here = !binding.module_value
            && !binding.imported
            && binding.semantic_definition.is_none()
            && self
                .lookup_surface_metadata(name)
                .is_some_and(|surface| surface.visibility == SurfaceVisibility::User);
        declared_here.then_some(binding)
    }

    pub(crate) fn mark_module_value(&mut self, name: &str) {
        if let Some(binding) = self.bindings.get_mut(name) {
            binding.module_value = true;
        }
    }

    pub(super) fn set_comptime_value(&mut self, name: &str, value: Arc<TypedExpr>) {
        if let Some(binding) = self.bindings.get_mut(name) {
            binding.module_value = true;
            binding.comptime_value = Some(value);
        }
    }

    pub(super) fn set_pattern_constant(&mut self, name: &str, value: Arc<TypedExpr>) {
        if let Some(binding) = self.bindings.get_mut(name) {
            binding.pattern_constant = Some(value);
        }
    }

    pub(super) fn pattern_constants(&self) -> HashMap<String, Arc<TypedExpr>> {
        self.bindings
            .iter()
            .filter_map(|(name, binding)| Some((name.clone(), binding.pattern_constant.clone()?)))
            .collect()
    }

    /// 型位置からはモジュールの段階付き宣言を解決する。
    pub(super) fn comptime_type_value(&self, name: &str) -> Option<&TypedExpr> {
        if name.contains("::") {
            let path = name.trim_start_matches("::").replace("::", ".");
            let binding = path
                .split_once('.')
                .and_then(|(alias, member)| {
                    let namespace = self.imported_namespace_target(alias)?;
                    self.lookup_source(&format!("{namespace}.{member}"))
                })
                .or_else(|| self.lookup_source(&path))?;
            return binding.comptime_value.as_deref();
        }
        self.bindings
            .get(name)
            .and_then(|binding| binding.comptime_value.as_deref())
            .or_else(|| self.parent.as_deref()?.comptime_type_value(name))
    }

    pub(super) fn comptime_values(&self) -> HashMap<String, Arc<TypedExpr>> {
        let mut values = HashMap::new();
        let mut aliases = HashMap::new();
        for (name, binding) in &self.bindings {
            let Some(value) = &binding.comptime_value else {
                continue;
            };
            values.insert(name.clone(), value.clone());
            if name.contains('.') {
                values.insert(name.replace('.', "::"), value.clone());
            }
            for (alias, namespace) in &self.imported_namespace_targets {
                if let Some(member) = name
                    .strip_prefix(namespace)
                    .and_then(|rest| rest.strip_prefix('.'))
                {
                    aliases.insert(
                        format!("{alias}::{}", member.replace('.', "::")),
                        value.clone(),
                    );
                }
            }
        }
        values.extend(aliases);
        values
    }

    pub(super) fn track_comptime_length_requests(
        &mut self,
    ) -> Rc<RefCell<BTreeMap<String, Option<ComptimeImplDependency>>>> {
        let requests = Rc::new(RefCell::new(BTreeMap::new()));
        self.requested_comptime_lengths = Some(Rc::clone(&requests));
        requests
    }

    pub(super) fn record_comptime_length_request(&self, name: &str) {
        if let Some(requests) = &self.requested_comptime_lengths {
            requests.borrow_mut().entry(name.to_owned()).or_default();
        }
    }

    pub(super) fn record_comptime_impl_dependency(&self, name: &str, head: &str, span: Span) {
        if let Some(requests) = &self.requested_comptime_lengths {
            let mut requests = requests.borrow_mut();
            let request = requests.entry(name.to_owned()).or_default();
            if request
                .as_ref()
                .is_none_or(|previous| span.start < previous.span.start)
            {
                *request = Some(ComptimeImplDependency {
                    label: head.to_owned(),
                    span,
                });
            }
        }
    }

    pub(super) fn tracks_comptime_dependencies(&self) -> bool {
        self.requested_comptime_lengths.is_some()
    }

    pub(super) fn set_comptime_trait_scope(
        &mut self,
        scope: Rc<super::driver::ComptimeTraitScope>,
    ) {
        self.comptime_trait_scope = Some(scope);
    }

    pub(super) fn comptime_trait_scope(&self) -> Option<&super::driver::ComptimeTraitScope> {
        self.comptime_trait_scope.as_deref()
    }

    pub(super) fn fork_comptime_evaluation(&self) -> Self {
        Self {
            comptime_projections: Rc::default(),
            ..self.clone()
        }
    }

    pub(super) fn set_comptime_cache(&mut self, cache: super::driver::ComptimeCache) {
        self.comptime_cache = Some(Rc::new(cache));
    }

    pub(super) fn comptime_cache(&self) -> Option<&super::driver::ComptimeCache> {
        self.comptime_cache.as_deref()
    }

    pub(super) fn record_comptime_projection(&self, projection: &str, value: i64) {
        self.comptime_projections
            .borrow_mut()
            .insert(projection.to_owned(), value);
    }

    pub(super) fn comptime_projections(&self) -> HashMap<String, i64> {
        self.comptime_projections.borrow().clone()
    }

    pub(crate) fn mark_effect_rebuild_required(&mut self, name: &str) {
        if let Some(binding) = self.bindings.get_mut(name) {
            binding.effect_rebuild_required = true;
        }
    }

    pub(crate) fn record_local_value_span(&mut self, name: &str, span: Span) {
        if let Some(binding) = self.bindings.get_mut(name) {
            binding.local_value_span = Some(span);
        }
    }

    pub(crate) fn record_assertion_value(&mut self, name: &str, source: &Rc<AssertionValue>) {
        if let Some(binding) = self
            .bindings
            .get_mut(name)
            .filter(|binding| !binding.mutable)
        {
            binding.assertion_value = Some(Rc::clone(source));
        }
    }

    pub(crate) fn record_local_var_span(&mut self, name: &str, span: Span) {
        if let Some(binding) = self.bindings.get_mut(name) {
            binding.local_var_span = Some(span);
        }
    }

    pub(crate) fn public_builtin_values(&self) -> impl Iterator<Item = (&str, bool)> {
        self.bindings.iter().filter_map(|(name, binding)| {
            let metadata = self.binding_surfaces.get(name)?;
            (is_library_path(name)
                && matches!(
                    metadata.visibility,
                    SurfaceVisibility::Public | SurfaceVisibility::Prelude
                ))
            .then(|| {
                (
                    name.as_str(),
                    matches!(binding.scheme.ty, Type::Arrow { .. }),
                )
            })
        })
    }

    pub(crate) fn public_builtin_types(&self) -> impl Iterator<Item = &str> {
        self.type_decl_surfaces
            .iter()
            .filter_map(|(name, metadata)| {
                (is_library_path(name)
                    && matches!(
                        metadata.visibility,
                        SurfaceVisibility::Public | SurfaceVisibility::Prelude
                    ))
                .then_some(name.as_str())
            })
    }

    pub(crate) fn has_public_surface_namespace(&self, namespace: &str) -> bool {
        self.binding_surfaces
            .iter()
            .chain(&self.type_decl_surfaces)
            .any(|(name, metadata)| {
                matches!(
                    metadata.visibility,
                    SurfaceVisibility::Public | SurfaceVisibility::Prelude
                ) && name
                    .strip_prefix(namespace)
                    .is_some_and(|rest| rest.starts_with('.'))
            })
    }

    /// Binds a public surface to a local item import name while preserving its identity.
    ///
    /// Copies the scheme, semantic definition, and canonical standard library metadata to the
    /// new spelling. The target must be visible and registered for the import to take effect.
    pub(crate) fn import_value_alias(
        &mut self,
        target: &str,
        local_name: impl Into<String>,
    ) -> bool {
        let Some(binding) = self.lookup_source(target).cloned() else {
            return false;
        };
        let Some(metadata) = self.lookup_surface_metadata(target).cloned() else {
            return false;
        };
        let local_name = local_name.into();
        self.bindings.insert(
            local_name.clone(),
            Binding {
                imported: true,
                ..binding
            },
        );
        self.binding_surfaces.insert(local_name.clone(), metadata);
        self.imported_names.insert(local_name);
        true
    }

    /// Binds a callable from a grouped static import while preserving its identity.
    pub(crate) fn import_callable_alias(
        &mut self,
        target: &str,
        local_name: impl Into<String>,
    ) -> bool {
        if !self.lookup_source(target).is_some_and(|binding| {
            !binding.module_value && matches!(binding.scheme.ty, Type::Arrow { .. })
        }) {
            return false;
        }
        self.import_value_alias(target, local_name)
    }

    /// Looks up metadata for a value surface.
    pub(crate) fn lookup_surface_metadata(&self, name: &str) -> Option<&SurfaceMetadata> {
        self.binding_surfaces.get(name).or_else(|| {
            self.parent
                .as_deref()
                .and_then(|parent| parent.lookup_surface_metadata(name))
        })
    }

    /// Looks up a value binding using source visibility rules.
    pub(crate) fn lookup_source(&self, name: &str) -> Option<&Binding> {
        let binding = self.lookup(name)?;
        let metadata = self.lookup_surface_metadata(name)?;
        let root = name.split(['.', ':']).next().unwrap_or(name);
        let imported = self.is_imported_name(name)
            || self.is_imported_name(root)
            || self.is_imported_namespace_alias(root)
            || self.is_imported_name(&metadata.owner_namespace)
            || self
                .imported_namespace_target(root)
                .is_some_and(|target| target == metadata.owner_namespace)
            || self.is_imported_namespace_target(&metadata.owner_namespace);
        let visible = match metadata.visibility {
            SurfaceVisibility::Public | SurfaceVisibility::Prelude | SurfaceVisibility::User => {
                true
            }
            SurfaceVisibility::Imported => imported,
            SurfaceVisibility::Internal => false,
        };
        visible.then_some(binding)
    }

    pub(super) fn local_binding_types(&self) -> impl Iterator<Item = (&str, &Type)> {
        self.bindings
            .iter()
            .map(|(name, binding)| (name.as_str(), &binding.scheme.ty))
    }

    /// Returns the value names in this scope for the implementation API naming audit.
    #[cfg(test)]
    pub(crate) fn audit_local_binding_names(&self) -> Vec<String> {
        self.bindings.keys().cloned().collect()
    }

    /// Returns value surface metadata for the implementation API naming audit.
    #[cfg(test)]
    pub(crate) fn audit_local_binding_surfaces(&self) -> Vec<SurfaceAuditEntry> {
        self.binding_surfaces
            .iter()
            .map(|(name, metadata)| SurfaceAuditEntry {
                name: name.clone(),
                metadata: metadata.clone(),
            })
            .collect()
    }

    /// Adds a type declaration.
    pub fn insert_type_decl(&mut self, binding: TypeDeclBinding) {
        let name = binding.name.clone();
        self.type_decls.insert(name.clone(), binding);
        self.type_decl_surfaces
            .insert(name, SurfaceMetadata::user_defined());
    }

    /// Looks up a type declaration.
    pub fn lookup_type_decl(&self, name: &str) -> Option<&TypeDeclBinding> {
        if let Some(binding) = self.type_decls.get(name) {
            Some(binding)
        } else {
            self.parent
                .as_deref()
                .and_then(|parent| parent.lookup_type_decl(name))
        }
    }

    /// Returns the type declaration tables of every visible scope, innermost first.
    ///
    /// The tables are shared, so this costs one reference increment per scope.
    pub(super) fn type_decl_tables(&self) -> Vec<Shared<IndexMap<String, TypeDeclBinding>>> {
        std::iter::successors(Some(self), |scope| scope.parent.as_deref())
            .map(|scope| scope.type_decls.clone())
            .collect()
    }

    #[cfg(test)]
    pub(super) fn visible_type_declarations(
        &self,
    ) -> impl Iterator<Item = (&str, &TypeDeclBinding)> {
        let mut seen = HashSet::new();
        std::iter::successors(Some(self), |scope| scope.parent.as_deref())
            .flat_map(|scope| &scope.type_decls)
            .filter_map(move |(name, declaration)| {
                seen.insert(name.as_str())
                    .then_some((name.as_str(), declaration))
            })
    }

    /// 実装ヘッドの構造型に展開する型別名を、可視の名前で集める。
    pub(super) fn impl_head_type_aliases(&self) -> BTreeMap<String, (Vec<String>, TypeAnnot)> {
        let mut seen = HashSet::new();
        std::iter::successors(Some(self), |scope| scope.parent.as_deref())
            .flat_map(|scope| &scope.type_decls)
            .filter(|(name, _)| seen.insert(name.as_str()))
            .filter_map(|(name, binding)| {
                let Some(TypeDeclBody::Alias { ty }) = &binding.body else {
                    return None;
                };
                Some((name.clone(), (binding.generics.clone(), ty.clone())))
            })
            .collect()
    }

    pub(super) fn collect_editor_type_references(&mut self, references: &EditorTypeReferences) {
        self.editor_type_references = Some(Rc::clone(references));
    }

    pub(super) fn has_editor_type_references(&self) -> bool {
        self.editor_type_references.is_some()
    }

    pub(super) fn collect_editor_local_references(
        &mut self,
        references: &Rc<EditorLocalReferences>,
    ) {
        self.editor_local_references = Some(Rc::clone(references));
    }

    /// C の関数ポインタに変えた関数の名前の位置と、変えた後の型を記録する。
    pub(super) fn record_function_pointer(&self, span: Span, parameters: &[Type], result: &Type) {
        if let Some(references) = &self.editor_local_references {
            let mut types = String::new();
            for parameter in parameters {
                types.push_str(&format!("{}, ", parameter.source_display()));
            }
            // 引数が1つのタプル型だけは、最後のカンマが要る。
            let types = types.strip_suffix(if parameters.len() == 1 { " " } else { ", " });
            let ty = format!(
                "FnPtr<({}), {}>",
                types.unwrap_or_default(),
                result.source_display()
            );
            references.function_pointers.borrow_mut().insert(span, ty);
        }
    }

    pub(super) fn has_editor_local_references(&self) -> bool {
        self.editor_local_references.is_some()
    }

    pub(super) fn record_editor_binding(
        &mut self,
        ident: &crate::parser::ast::Ident,
        pattern: Span,
        shorthand_field: bool,
    ) {
        let Some(references) = &self.editor_local_references else {
            return;
        };
        if references.name != ident.name {
            return;
        }
        if let Some(binding) = self.bindings.get_mut(&ident.name) {
            binding.editor_binding = Some(pattern);
            references
                .occurrences
                .borrow_mut()
                .insert(EditorLocalReference {
                    span: ident.span,
                    binding: pattern,
                    shorthand_field,
                });
        }
    }

    pub(super) fn record_editor_local_reference(&self, span: Span, binding: Option<&Binding>) {
        if let Some((references, binding)) = self
            .editor_local_references
            .as_ref()
            .zip(binding.and_then(|binding| binding.editor_binding))
        {
            references
                .occurrences
                .borrow_mut()
                .insert(EditorLocalReference {
                    span,
                    binding,
                    shorthand_field: false,
                });
        }
    }

    // 同じ範囲がキーと値を兼ねるとき、変数の改名ではキーを残す。
    pub(super) fn mark_editor_field_shorthand(&self, key: &crate::parser::ast::Ident, value: Span) {
        let Some(references) = self.editor_local_references.as_ref() else {
            return;
        };
        if key.span != value || key.name != references.name {
            return;
        }
        let Some(binding) = self.lookup_source(&key.name).and_then(|b| b.editor_binding) else {
            return;
        };
        let mut occurrences = references.occurrences.borrow_mut();
        let mut reference = EditorLocalReference { span: value, binding, shorthand_field: false };
        if occurrences.remove(&reference) {
            reference.shorthand_field = true;
            occurrences.insert(reference);
        }
    }

    pub(super) fn record_editor_argument_label(
        &self,
        name: &str,
        span: Span,
        binding: Span,
        definition_module: Option<&str>,
    ) {
        if let Some(references) = self
            .editor_local_references
            .as_ref()
            .filter(|references| references.name == name)
        {
            references
                .argument_labels
                .borrow_mut()
                .insert(EditorArgumentLabelReference {
                    span,
                    binding,
                    definition_module: definition_module.map(str::to_owned),
                });
        }
    }

    pub(super) fn record_editor_call_labels(
        &self,
        callee: &crate::parser::ast::Expr,
        labels: &[Option<&str>],
    ) {
        use crate::parser::ast::ExprKind;
        let name = match &callee.kind {
            ExprKind::Identifier(name) | ExprKind::FieldAccess { field: name, .. } => name,
            ExprKind::TypeSelection { item, .. } | ExprKind::WitnessSelection { item, .. } => item,
            _ => return,
        };
        if let Some(references) = self
            .editor_local_references
            .as_ref()
            .filter(|references| references.name == name.name)
        {
            references.call_label_candidates.borrow_mut().insert(
                name.span,
                labels
                    .iter()
                    .flatten()
                    .map(|label| (*label).to_owned())
                    .collect(),
            );
        }
    }

    pub(super) fn record_editor_c_struct_fields(
        &self,
        field: &crate::parser::ast::Ident,
        receiver: &Type,
    ) {
        let Some(references) = self.editor_local_references.as_ref()
            .filter(|references| references.name == field.name) else { return; };
        let Some(binding) = crate::typeck::driver::c_struct_binding(receiver, self) else { return; };
        references.c_struct_field_candidates.borrow_mut().insert(
            field.span,
            binding.record_fields.iter().map(|field| field.label.name.clone()).collect(),
        );
    }

    pub(super) fn record_editor_type_reference(
        &self,
        name: &crate::parser::ast::Ident,
        binding: &TypeDeclBinding,
    ) {
        if let Some(references) = &self.editor_type_references {
            references.named.borrow_mut().insert(EditorTypeReference {
                span: name.span,
                spelling: name.name.clone(),
                definition: binding.name.clone(),
                definition_span: binding.span,
                constructor: None,
            });
        }
    }

    pub(super) fn record_editor_primitive_reference(&self, reference: EditorPrimitiveReference) {
        if let Some(references) = &self.editor_type_references {
            references.primitives.borrow_mut().insert(reference);
        }
    }

    pub(super) fn record_editor_constructor_reference(
        &self,
        span: Span,
        spelling: &str,
        binding: &TypeConstructorBinding,
    ) {
        let Some(references) = &self.editor_type_references else {
            return;
        };
        let split = spelling.rsplit_once(['.', ':']);
        let owner = if binding.name == binding.parent {
            spelling
        } else {
            let Some((owner, _)) = split else {
                return;
            };
            owner.trim_end_matches(':')
        };
        let Some(head) = owner
            .split(['.', ':'])
            .next()
            .filter(|head| !head.is_empty())
        else {
            return;
        };
        let Some(end) = u32::try_from(head.len())
            .ok()
            .and_then(|width| span.start.checked_add(width))
            .filter(|end| *end <= span.end)
        else {
            return;
        };
        references.named.borrow_mut().insert(EditorTypeReference {
            span: Span::new(span.start, end),
            spelling: owner.to_owned(),
            definition: binding.parent.clone(),
            definition_span: self
                .lookup_type_decl(&binding.parent)
                .map_or(binding.span, |declaration| declaration.span),
            constructor: split.map(|(_, leaf)| EditorConstructorMember {
                span,
                spelling: leaf.to_owned(),
                variant: (binding.name != binding.parent).then(|| {
                    binding
                        .name
                        .rsplit(['.', ':'])
                        .next()
                        .unwrap_or(leaf)
                        .to_owned()
                }),
            }),
        });
    }

    pub(crate) fn mark_package_type_symbol(&mut self, name: &str) {
        if let Some(metadata) = self.type_decl_surfaces.get_mut(name) {
            metadata.visibility = SurfaceVisibility::Internal;
            metadata.owner_namespace = name.to_owned();
        }
    }

    pub(crate) fn is_package_type_symbol(&self, name: &str) -> bool {
        if !name.starts_with("pkg__") {
            return false;
        }
        let name = if name.contains("::") {
            std::borrow::Cow::Owned(name.replace("::", "."))
        } else {
            std::borrow::Cow::Borrowed(name)
        };
        self.lookup_type_decl_surface(&name)
            .is_some_and(|metadata| {
                metadata.visibility == SurfaceVisibility::Internal
                    && metadata.owner_namespace == name
            })
    }

    pub(crate) fn import_type_reexports(
        &mut self,
        aliases: &std::collections::HashMap<String, String>,
    ) {
        for (alias, origin) in aliases {
            let Some(binding) = self.lookup_type_decl(origin).cloned() else {
                continue;
            };
            // 取り込んだ自作の型は、同じ名前の標準の型より優先する。標準の型の宣言は位置を持たない。
            if self.type_decls.get(alias).is_some_and(|existing| {
                existing.span != Span::default() || binding.span == Span::default()
            }) {
                continue;
            }
            let metadata = self
                .lookup_type_decl_surface(origin)
                .cloned()
                .unwrap_or_else(SurfaceMetadata::user_defined);
            self.type_decls.insert(alias.clone(), binding);
            self.type_decl_surfaces.insert(alias.clone(), metadata);
        }
    }

    pub(crate) fn set_hidden_source_type_identities(&mut self, names: &HashMap<String, String>) {
        for (key, name) in names {
            if let Some(binding) = self.type_decls.get_mut(key) {
                binding.name.clone_from(name);
            }
        }
    }

    /// 署名を発行するときに使う、導入名から定義上の名前への対応。
    pub(crate) fn resolved_type_names(&self) -> HashMap<String, String> {
        self.type_decls
            .iter()
            .filter(|(name, binding)| {
                *name != &binding.name
                    && self
                        .type_decl_surfaces
                        .get(*name)
                        .is_some_and(|metadata| metadata.role == SurfaceRole::UserDefined)
            })
            .map(|(name, binding)| (name.clone(), binding.name.clone()))
            .collect()
    }

    pub(crate) fn lookup_type_decl_surface(&self, name: &str) -> Option<&SurfaceMetadata> {
        self.type_decl_surfaces.get(name).or_else(|| {
            self.parent
                .as_deref()
                .and_then(|parent| parent.lookup_type_decl_surface(name))
        })
    }

    /// Whether a program declared the type, as opposed to the standard library.
    pub(crate) fn is_user_type(&self, name: &str) -> bool {
        self.lookup_type_decl_surface(name)
            .is_some_and(|metadata| metadata.role == SurfaceRole::UserDefined)
    }

    /// Returns the type names in this scope for the implementation API naming audit.
    #[cfg(test)]
    pub(crate) fn audit_local_type_decl_names(&self) -> Vec<String> {
        self.type_decls.keys().cloned().collect()
    }

    /// Returns type surface metadata for the implementation API naming audit.
    #[cfg(test)]
    pub(crate) fn audit_local_type_decl_surfaces(&self) -> Vec<SurfaceAuditEntry> {
        self.type_decl_surfaces
            .iter()
            .map(|(name, metadata)| SurfaceAuditEntry {
                name: name.clone(),
                metadata: metadata.clone(),
            })
            .collect()
    }

    /// Adds a type constructor.
    pub fn insert_type_constructor(&mut self, binding: TypeConstructorBinding) {
        let name = binding.name.clone();
        self.type_constructors.insert(name.clone(), binding);
        self.type_constructor_surfaces
            .insert(name, SurfaceMetadata::user_defined());
    }

    pub(crate) fn insert_stdlib_type_constructor(
        &mut self,
        source_path: &str,
        binding: TypeConstructorBinding,
    ) {
        if source_path != binding.name {
            self.type_constructors
                .insert(binding.name.clone(), binding.clone());
            self.type_constructor_surfaces.insert(
                binding.name.clone(),
                SurfaceMetadata::stdlib(
                    "frontend.stdlib.type_registry",
                    SurfaceRole::InternalHelper,
                    SurfaceVisibility::Internal,
                    Some(source_path.to_owned()),
                ),
            );
        }
        self.type_constructors
            .insert(source_path.to_owned(), binding);
        self.type_constructor_surfaces.insert(
            source_path.to_owned(),
            SurfaceMetadata::stdlib(
                "frontend.stdlib.type_registry",
                SurfaceRole::PreludeBuiltin,
                SurfaceVisibility::Prelude,
                Some(source_path.to_owned()),
            ),
        );
    }

    pub(crate) fn import_type_constructor_reexports(&mut self, aliases: &HashMap<String, String>) {
        for (alias, origin) in aliases {
            let Some(binding) = self.lookup_type_decl(origin).cloned() else {
                continue;
            };
            let mut attach = |alias: String, original: &str, fallback: Option<&str>| {
                if let Some(constructor) = self
                    .lookup_type_constructor(original)
                    .or_else(|| fallback.and_then(|name| self.lookup_type_constructor(name)))
                    .cloned()
                {
                    self.type_constructors.entry(alias).or_insert(constructor);
                }
            };
            match binding.body {
                Some(TypeDeclBody::Newtype { .. }) => {
                    attach(alias.clone(), origin, None);
                    if alias.contains('.') {
                        attach(alias.replace('.', "::"), origin, None);
                    }
                }
                Some(TypeDeclBody::Sum { variants }) => {
                    for variant in variants {
                        let leaf = variant.name.name;
                        let original = format!("{origin}::{leaf}");
                        let fallback = format!("{}::{leaf}", binding.name);
                        attach(format!("{alias}.{leaf}"), &original, Some(&fallback));
                        attach(format!("{alias}::{leaf}"), &original, Some(&fallback));
                        if alias.contains('.') {
                            attach(
                                format!("{}::{leaf}", alias.replace('.', "::")),
                                &original,
                                Some(&fallback),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Registers a public compatibility type alias without counting it as a separate physical surface.
    pub fn insert_type_decl_alias(
        &mut self,
        binding: TypeDeclBinding,
        canonical: impl Into<String>,
    ) {
        let name = binding.name.clone();
        self.type_decls.insert(name.clone(), binding);
        self.type_decl_surfaces.insert(
            name,
            SurfaceMetadata::stdlib(
                "frontend.stdlib.type_registry",
                SurfaceRole::CompatibilityAlias,
                SurfaceVisibility::Prelude,
                Some(canonical),
            ),
        );
    }

    /// Registers an alias for a canonical type constructor.
    ///
    /// Use the alias as the map key and keep the canonical binding name. Expressions and
    /// patterns then lower to the same MIR constructor identity. Protect canonical entries
    /// from replacement by aliases. In an alias collision, the naming migration ledger's
    /// P20b owner takes precedence over P13 helper aliases.
    pub fn insert_type_constructor_alias(
        &mut self,
        alias: impl Into<String>,
        binding: TypeConstructorBinding,
        owner_namespace: impl Into<String>,
    ) {
        let alias = alias.into();
        let owner_namespace = owner_namespace.into();
        let canonical = self
            .lookup_type_constructor_surface(&binding.name)
            .and_then(|metadata| metadata.canonical_name.clone())
            .unwrap_or_else(|| binding.name.clone());
        if let Some(existing) = self.type_constructor_surfaces.get(&alias) {
            if existing.role != SurfaceRole::CompatibilityAlias
                || (existing.owner_namespace.starts_with("P20b-")
                    && !owner_namespace.starts_with("P20b-"))
            {
                return;
            }
        }
        self.type_constructors.insert(alias.clone(), binding);
        self.type_constructor_surfaces.insert(
            alias,
            SurfaceMetadata::stdlib(
                owner_namespace,
                SurfaceRole::CompatibilityAlias,
                SurfaceVisibility::Prelude,
                Some(canonical),
            ),
        );
    }

    /// Looks up a type constructor.
    pub fn lookup_type_constructor(&self, name: &str) -> Option<&TypeConstructorBinding> {
        if let Some(binding) = self.type_constructors.get(name) {
            Some(binding)
        } else {
            self.parent
                .as_deref()
                .and_then(|parent| parent.lookup_type_constructor(name))
        }
    }

    pub(crate) fn lookup_source_type_constructor(
        &self,
        name: &str,
    ) -> Option<&TypeConstructorBinding> {
        self.lookup_type_constructor(name).filter(|binding| {
            name != binding.name
                || !name.starts_with("pkg__")
                || !self.is_package_type_symbol(&binding.parent)
        })
    }

    /// Returns the surface metadata of the nearest constructor with this spelling.
    pub(crate) fn lookup_type_constructor_surface(&self, name: &str) -> Option<&SurfaceMetadata> {
        self.type_constructor_surfaces.get(name).or_else(|| {
            self.parent
                .as_deref()
                .and_then(|parent| parent.lookup_type_constructor_surface(name))
        })
    }

    /// Returns the constructor names in this scope for the implementation API naming audit.
    #[cfg(test)]
    pub(crate) fn audit_local_type_constructor_names(&self) -> Vec<String> {
        self.type_constructors.keys().cloned().collect()
    }

    /// Returns constructor surface metadata for the implementation API naming audit.
    #[cfg(test)]
    pub(crate) fn audit_local_type_constructor_surfaces(&self) -> Vec<SurfaceAuditEntry> {
        self.type_constructor_surfaces
            .iter()
            .map(|(name, metadata)| SurfaceAuditEntry {
                name: name.clone(),
                metadata: metadata.clone(),
            })
            .collect()
    }

    /// Marks the current scope's types and constructors as owned by the standard library prelude.
    pub(crate) fn mark_local_types_as_stdlib_prelude(&mut self) {
        for name in self.type_decls.keys() {
            if self
                .type_decl_surfaces
                .get(name)
                .is_some_and(|metadata| metadata.role == SurfaceRole::CompatibilityAlias)
            {
                continue;
            }
            self.type_decl_surfaces.insert(
                name.clone(),
                SurfaceMetadata::stdlib(
                    "frontend.stdlib.type_registry",
                    SurfaceRole::PreludeBuiltin,
                    SurfaceVisibility::Prelude,
                    Some(name.clone()),
                ),
            );
        }
        for name in self.type_constructors.keys() {
            if self
                .type_constructor_surfaces
                .get(name)
                .is_some_and(|metadata| metadata.role != SurfaceRole::UserDefined)
            {
                continue;
            }
            self.type_constructor_surfaces.insert(
                name.clone(),
                SurfaceMetadata::stdlib(
                    "frontend.stdlib.type_registry",
                    SurfaceRole::PreludeBuiltin,
                    SurfaceVisibility::Prelude,
                    Some(name.clone()),
                ),
            );
        }
    }

    /// Creates a child scope.
    pub fn enter_scope(&self) -> TypeEnv {
        TypeEnv {
            bindings: Shared::default(),
            rigid_type_variables: Shared::default(),
            requested_comptime_lengths: self.requested_comptime_lengths.clone(),
            comptime_trait_scope: self.comptime_trait_scope.clone(),
            comptime_projections: Rc::clone(&self.comptime_projections),
            comptime_cache: self.comptime_cache.clone(),
            comptime_evaluator: self.comptime_evaluator,
            inherent_items: Shared::default(),
            props: Shared::default(),
            active_patterns: Shared::default(),
            binding_surfaces: Shared::default(),
            imported_names: Shared::default(),
            imported_namespace_aliases: Shared::default(),
            imported_namespace_targets: Shared::default(),
            type_decls: Shared::default(),
            type_decl_surfaces: Shared::default(),
            type_constructors: Shared::default(),
            type_constructor_surfaces: Shared::default(),
            trait_identities: Shared::default(),
            trait_arities: Shared::default(),
            trait_associated_items: Shared::default(),
            trait_declarations: Shared::default(),
            associated_type_assumptions: Shared::default(),
            associated_type_projection_rules: Shared::default(),
            associated_type_projection_fuel: Rc::clone(&self.associated_type_projection_fuel),
            editor_type_references: self.editor_type_references.clone(),
            editor_local_references: self.editor_local_references.clone(),
            generalizable_results: Rc::clone(&self.generalizable_results),
            cfg_exclusions: Rc::clone(&self.cfg_exclusions),
            effect_operations: Rc::clone(&self.effect_operations),
            parent: Some(Box::new(self.clone())),
        }
    }

    pub(crate) fn insert_trait_arity(&mut self, name: impl Into<String>, arity: usize) {
        self.trait_arities.insert(name.into(), arity);
    }

    pub(super) fn add_rigid_type_variables(
        &mut self,
        variables: impl IntoIterator<Item = TypeVariable>,
    ) {
        self.rigid_type_variables.extend(variables);
    }

    pub(super) fn set_generalizable_results(
        &mut self,
        definitions: Rc<[SemanticDefinitionIdentity]>,
    ) {
        self.generalizable_results = definitions;
    }

    pub(super) fn can_generalize_result(&self, definition: &SemanticDefinitionIdentity) -> bool {
        self.generalizable_results.contains(definition)
    }

    pub(crate) fn insert_trait_associated_items(
        &mut self,
        identity: TraitIdentity,
        items: Vec<String>,
    ) {
        self.trait_associated_items.insert(identity, items);
    }

    pub(crate) fn trait_associated_items(&self, identity: &TraitIdentity) -> &[String] {
        self.trait_associated_items
            .get(identity)
            .map(Vec::as_slice)
            .unwrap_or_else(|| {
                self.parent
                    .as_deref()
                    .map_or(&[], |parent| parent.trait_associated_items(identity))
            })
    }

    pub(crate) fn set_associated_type_assumptions(&mut self, obligations: Vec<TraitObligation>) {
        self.associated_type_assumptions = Shared(Rc::new(obligations));
    }

    pub(crate) fn associated_type_assumptions(&self) -> &[TraitObligation] {
        if self.associated_type_assumptions.is_empty() {
            return self
                .parent
                .as_deref()
                .map_or(&[], Self::associated_type_assumptions);
        }
        &self.associated_type_assumptions
    }

    pub(crate) fn trait_arity(&self, name: &str) -> Option<usize> {
        self.trait_arities.get(name).copied().or_else(|| {
            self.parent
                .as_deref()
                .and_then(|parent| parent.trait_arity(name))
        })
    }

    pub(crate) fn insert_trait_identity(
        &mut self,
        name: impl Into<String>,
        identity: TraitIdentity,
    ) {
        self.trait_identities.insert(name.into(), identity);
    }

    pub(crate) fn trait_identity(&self, name: &str) -> Option<&TraitIdentity> {
        self.trait_identities.get(name).or_else(|| {
            self.parent
                .as_deref()
                .and_then(|parent| parent.trait_identity(name))
        })
    }

    pub(crate) fn trait_export_names(&self) -> HashMap<String, TraitIdentity> {
        self.trait_identities
            .iter()
            .map(|(name, identity)| (name.clone(), identity.clone()))
            .collect()
    }

    pub(crate) fn insert_trait_declaration(&mut self, identity: TraitIdentity, declaration: &TraitDecl) {
        self.trait_declarations.insert(identity, Rc::new(declaration.clone()));
    }

    pub(crate) fn trait_declaration(&self, identity: &TraitIdentity) -> Option<&TraitDecl> {
        self.trait_declarations
            .get(identity)
            .map(Rc::as_ref)
            .or_else(|| self.parent.as_deref()?.trait_declaration(identity))
    }

    /// 見えているトレイトの宣言。同じトレイトが2回以上現れることもある。
    pub(crate) fn trait_declarations(&self) -> Vec<(&TraitIdentity, &TraitDecl)> {
        let mut declarations = self
            .parent
            .as_deref()
            .map(TypeEnv::trait_declarations)
            .unwrap_or_default();
        declarations.extend(
            self.trait_declarations
                .iter()
                .map(|(identity, declaration)| (identity, declaration.as_ref())),
        );
        declarations
    }

    pub(crate) fn insert_associated_type_projection_rule(
        &mut self,
        rule: AssociatedTypeProjectionRule,
    ) {
        self.associated_type_projection_rules.push(rule);
    }

    pub(crate) fn associated_type_projection_rules(&self) -> Vec<&AssociatedTypeProjectionRule> {
        let mut rules = self
            .parent
            .as_deref()
            .map(TypeEnv::associated_type_projection_rules)
            .unwrap_or_default();
        rules.extend(self.associated_type_projection_rules.iter());
        rules
    }

    pub(crate) fn consume_associated_type_projection_fuel(
        &self,
        amount: usize,
        limit: usize,
    ) -> bool {
        let next = self
            .associated_type_projection_fuel
            .get()
            .saturating_add(amount);
        self.associated_type_projection_fuel.set(next);
        next <= limit
    }

    pub(crate) fn trait_solver_module_fuel_counter(&self) -> Rc<Cell<usize>> {
        Rc::clone(&self.associated_type_projection_fuel)
    }

    /// Records a name introduced by `use`.
    pub fn mark_imported(&mut self, name: impl Into<String>) {
        self.imported_names.insert(name.into());
    }

    /// Checks whether `use` introduced the name.
    pub fn is_imported_name(&self, name: &str) -> bool {
        if self.imported_names.contains(name) {
            true
        } else {
            self.parent
                .as_deref()
                .is_some_and(|parent| parent.is_imported_name(name))
        }
    }

    /// Records a namespace alias introduced by `use path as alias`.
    pub fn mark_imported_namespace_alias(
        &mut self,
        name: impl Into<String>,
        target: impl Into<String>,
    ) {
        let name = name.into();
        self.imported_namespace_aliases.insert(name.clone());
        self.imported_namespace_targets.insert(name, target.into());
    }

    /// Checks whether the name is an imported namespace alias.
    pub fn is_imported_namespace_alias(&self, name: &str) -> bool {
        if self.imported_namespace_aliases.contains(name) {
            true
        } else {
            self.parent
                .as_deref()
                .is_some_and(|parent| parent.is_imported_namespace_alias(name))
        }
    }

    /// Returns the canonical target of an imported namespace alias.
    pub fn imported_namespace_target(&self, name: &str) -> Option<&str> {
        self.imported_namespace_targets
            .get(name)
            .map(String::as_str)
            .or_else(|| {
                self.parent
                    .as_deref()
                    .and_then(|parent| parent.imported_namespace_target(name))
            })
    }

    /// Checks whether any imported alias refers to the given canonical namespace.
    fn is_imported_namespace_target(&self, target: &str) -> bool {
        self.imported_namespace_targets.values().any(|imported| {
            target == imported
                || target
                    .strip_prefix(imported)
                    .is_some_and(|suffix| suffix.starts_with('.'))
        }) || self
            .parent
            .as_deref()
            .is_some_and(|parent| parent.is_imported_namespace_target(target))
    }

    /// Returns to the parent scope.
    pub fn exit_scope(self) -> Option<TypeEnv> {
        self.parent.map(|parent| *parent)
    }

    /// Returns the free type variables.
    pub fn free_type_variables(&self) -> HashSet<TypeVariable> {
        let mut vars = HashSet::new();
        self.collect_free_type_variables(&mut vars);
        vars
    }

    /// Collects free type variables throughout the scope.
    fn collect_free_type_variables(&self, vars: &mut HashSet<TypeVariable>) {
        vars.extend(self.rigid_type_variables.iter().copied());
        let mut binding_vars = HashSet::new();
        for binding in self.bindings.values() {
            binding
                .scheme
                .ty
                .collect_free_type_variables(&mut binding_vars);
            for constraint_ty in binding.scheme.constraints.values() {
                constraint_ty.collect_free_type_variables(&mut binding_vars);
            }
            for obligation in &binding.scheme.trait_obligations {
                obligation
                    .target_ty
                    .collect_free_type_variables(&mut binding_vars);
                for argument in &obligation.arguments {
                    argument.collect_free_type_variables(&mut binding_vars);
                }
            }
            vars.extend(
                binding_vars
                    .drain()
                    .filter(|var| !binding.scheme.quantifiers.contains(var)),
            );
        }
        if let Some(parent) = &self.parent {
            parent.collect_free_type_variables(vars);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeck::{BuiltinType, Type};

    #[test]
    fn builder_defaults_match_struct_default() {
        let built = TypecheckConfig::builder().build();
        assert_eq!(built.type_row_mode, TypeRowMode::Integrated);
        assert_eq!(built.recover.max_suggestions, 3);
    }

    #[test]
    fn dualwrite_creates_directory() {
        let tempdir = tempfile::tempdir().expect("tempdir");
        let guards =
            DualWriteGuards::with_root(tempdir.path(), "Run-01", "Case A").expect("guards");
        assert!(guards.root().exists());
        guards
            .write_bytes("foo/bar.txt", "hello")
            .expect("write bytes");
        assert!(guards.root().join("foo/bar.txt").exists());
    }

    #[test]
    fn source_lookup_enforces_stdlib_surface_visibility() {
        let scheme = Scheme::simple(Type::builtin(BuiltinType::Unit));
        let mut env = TypeEnv::new();
        for (name, role, visibility, canonical) in [
            (
                "std.parse.char_lit",
                SurfaceRole::CanonicalPublic,
                SurfaceVisibility::Public,
                "std.parse.char_lit",
            ),
            (
                "base.runtime.text_builder.builder",
                SurfaceRole::InternalHelper,
                SurfaceVisibility::Internal,
                "std.text.builder",
            ),
        ] {
            env.insert_with_surface(
                name,
                scheme.clone(),
                SurfaceMetadata::stdlib("std.parse", role, visibility, Some(canonical)),
            );
        }

        assert!(env.lookup_source("std.parse.char_lit").is_some());
        assert!(env.lookup_source("base.runtime.text_builder.builder").is_none());
        assert!(env.lookup_source("base.runtime.text_builder.builder").is_none());
    }
}

/// 型引数とモジュール修飾を除いた名前で所有者を比べる。
fn prop_owner_key(owner: &str) -> &str {
    let base = owner.split('<').next().unwrap_or(owner);
    base.rsplit(['.', ':']).next().unwrap_or(base)
}
