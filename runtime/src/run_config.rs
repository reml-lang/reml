//! Parser and runtime settings and manifest overrides.
//!
//! [`RunConfig`](crate::run_config::RunConfig) collects the runtime flags used
//! by the `std.system.config` and manifest bridges. Extension settings from `reml.toml`
//! are normalized into a JSON-compatible payload by [`apply_manifest_overrides`](crate::run_config::apply_manifest_overrides).

use crate::{
    config::{
        compat::{
            resolve_compat, CompatibilityLayer, ConfigCompatibility, ResolveCompatOptions,
            ResolvedConfigCompatibility,
        },
        manifest::Manifest,
        ConfigFormat,
    },
    stage::StageId,
    text::LocaleId,
};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// Left recursion mode.
///
/// Controls left recursion during parser execution.
///
/// # Examples
///
/// ```
/// use reml_runtime::run_config::LeftRecursionStrategy;
///
/// let strategy = LeftRecursionStrategy::Auto;
/// assert_eq!(strategy, LeftRecursionStrategy::Auto);
/// ```
///
/// # Notes
///
/// - Values can be copied without transferring ownership.
/// - The stateless value can safely be shared between threads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LeftRecursionStrategy {
    /// Disables left recursion.
    Off,
    /// Always enables left recursion.
    On,
    /// Selects left recursion automatically from the input or settings.
    #[default]
    Auto,
}

/// JSON object associated with a run configuration extension namespace.
///
/// # Examples
///
/// ```
/// use reml_runtime::run_config::RunConfigExtensionValue;
/// use serde_json::json;
///
/// let mut value = RunConfigExtensionValue::new();
/// value.insert("enabled".into(), json!(true));
/// ```
///
/// # Notes
///
/// - The caller owns the result.
/// - The caller manages the lifetime of its references.
/// - The object holds no mutable references and supports concurrent shared reads.
pub type RunConfigExtensionValue = Map<std::string::String, Value>;

/// Map of all `extensions`.
///
/// Stores a JSON-compatible value for each namespace.
///
/// # Examples
///
/// ```
/// use reml_runtime::run_config::RunConfigExtensions;
/// use serde_json::json;
///
/// let mut extensions = RunConfigExtensions::new();
/// let mut payload = serde_json::Map::new();
/// payload.insert("key".into(), json!(1));
/// extensions.insert("example".into(), payload);
/// ```
///
/// # Notes
///
/// - The caller owns the result.
/// - The caller manages the lifetime of its references.
/// - The map holds no mutable references and supports concurrent shared reads.
pub type RunConfigExtensions = HashMap<std::string::String, RunConfigExtensionValue>;

/// Normalized shared settings from `RunConfig.extensions["stream"]`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct StreamRunConfigExtension {
    /// Whether streaming is enabled.
    pub enabled: bool,
    /// Continuation checkpoint name.
    pub checkpoint: Option<String>,
    /// Resume hint passed to the feeder.
    pub resume_hint: Option<String>,
    /// Flow settings.
    pub flow: Option<StreamFlowExtension>,
    /// Additional observability statistics.
    pub stats: Option<Value>,
    /// Minimum demand in bytes.
    pub demand_min_bytes: Option<u64>,
    /// Recommended demand in bytes.
    pub demand_preferred_bytes: Option<u64>,
    /// Parsing chunk size.
    pub chunk_size: Option<u64>,
}

/// Shared settings from `extensions["stream"].flow`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct StreamFlowExtension {
    /// Flow policy.
    pub policy: Option<String>,
    /// Maximum lag in bytes under backpressure.
    pub max_lag_bytes: Option<u64>,
    /// Number of closed checkpoints.
    pub checkpoints_closed: Option<u64>,
    /// Number of awaits.
    pub await_count: Option<u64>,
    /// Number of resumes.
    pub resume_count: Option<u64>,
    /// Number of backpressure events.
    pub backpressure_count: Option<u64>,
}

/// Settings used during parser execution.
///
/// `RunConfig` groups feature flags and extension settings. Callers can
/// clone it for the scopes that need their own configuration.
///
/// # Examples
///
/// ```
/// use reml_runtime::run_config::RunConfig;
///
/// let config = RunConfig::default();
/// assert!(!config.require_eof);
/// ```
///
/// # Notes
///
/// - The caller owns the `RunConfig`.
/// - The configuration owns its extension settings and the caller manages their borrows.
/// - Concurrent shared reads are safe subject to how each `Value` is used.
#[derive(Clone, Debug, PartialEq)]
pub struct RunConfig {
    /// Whether the parser requires the end of input.
    pub require_eof: bool,
    /// Whether packrat parsing is enabled.
    pub packrat: bool,
    /// Whether runtime profiling is enabled.
    pub profile: bool,
    /// Left recursion strategy.
    pub left_recursion: LeftRecursionStrategy,
    /// Whether trace output is enabled.
    pub trace: bool,
    /// Whether warnings are merged in the output.
    pub merge_warnings: bool,
    /// Whether to return results in the legacy format.
    pub legacy_result: bool,
    /// Locale override. The default applies when omitted.
    pub locale: Option<LocaleId>,
    /// Map of extension settings.
    pub extensions: RunConfigExtensions,
}

impl Default for RunConfig {
    fn default() -> Self {
        Self {
            require_eof: false,
            packrat: false,
            profile: false,
            left_recursion: LeftRecursionStrategy::Auto,
            trace: false,
            merge_warnings: true,
            legacy_result: false,
            locale: None,
            extensions: RunConfigExtensions::new(),
        }
    }
}

impl RunConfig {
    /// Returns a configuration with the specified extension namespace updated.
    ///
    /// Passes an empty map as the initial value if no entry exists.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::run_config::RunConfig;
    /// use serde_json::json;
    ///
    /// let base = RunConfig::default();
    /// let updated = base.with_extension("example", |mut ext| {
    ///     ext.insert("enabled".into(), json!(true));
    ///     ext
    /// });
    /// assert!(updated.extension("example").is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the updated `RunConfig`.
    /// - The closure takes ownership of the current extension value.
    /// - Shared reads are thread-safe. The caller controls how the `Value` is used.
    pub fn with_extension<F>(&self, key: &str, update: F) -> Self
    where
        F: FnOnce(RunConfigExtensionValue) -> RunConfigExtensionValue,
    {
        let mut extensions = self.extensions.clone();
        let current = extensions.remove(key).unwrap_or_default();
        extensions.insert(key.to_string(), update(current));
        Self {
            extensions,
            ..self.clone()
        }
    }

    /// Borrows extension settings for the specified namespace.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::run_config::RunConfig;
    /// use serde_json::json;
    ///
    /// let config = RunConfig::default().with_extension("example", |mut ext| {
    ///     ext.insert("flag".into(), json!(true));
    ///     ext
    /// });
    /// assert!(config.extension("example").is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value borrows from `self`.
    /// - The shared reference supports concurrent reads.
    pub fn extension(&self, key: &str) -> Option<&RunConfigExtensionValue> {
        self.extensions.get(key)
    }
}

/// Normalizes and returns `RunConfig.extensions["stream"]`.
pub fn stream_extension(run_config: &RunConfig) -> Option<StreamRunConfigExtension> {
    let extension = run_config.extension("stream")?;
    let flow_object = extension.get("flow").and_then(Value::as_object);
    let backpressure = flow_object
        .and_then(|flow| flow.get("backpressure"))
        .and_then(Value::as_object);

    Some(StreamRunConfigExtension {
        enabled: extension
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        checkpoint: extension
            .get("checkpoint")
            .and_then(Value::as_str)
            .map(str::to_owned),
        resume_hint: extension
            .get("resume_hint")
            .and_then(Value::as_str)
            .map(str::to_owned),
        flow: Some(StreamFlowExtension {
            policy: flow_object
                .and_then(|flow| flow.get("policy"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| {
                    extension
                        .get("flow_policy")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                }),
            max_lag_bytes: backpressure
                .and_then(|value| value.get("max_lag_bytes"))
                .and_then(Value::as_u64)
                .or_else(|| extension.get("flow_max_lag").and_then(Value::as_u64)),
            checkpoints_closed: flow_object
                .and_then(|flow| flow.get("checkpoints_closed"))
                .and_then(Value::as_u64),
            await_count: flow_object
                .and_then(|flow| flow.get("await_count"))
                .and_then(Value::as_u64),
            resume_count: flow_object
                .and_then(|flow| flow.get("resume_count"))
                .and_then(Value::as_u64),
            backpressure_count: flow_object
                .and_then(|flow| flow.get("backpressure_count"))
                .and_then(Value::as_u64),
        }),
        stats: extension.get("stats").cloned(),
        demand_min_bytes: extension.get("demand_min_bytes").and_then(Value::as_u64),
        demand_preferred_bytes: extension
            .get("demand_preferred_bytes")
            .and_then(Value::as_u64),
        chunk_size: extension.get("chunk_size").and_then(Value::as_u64),
    })
}

/// Result of `apply_manifest_overrides`.
///
/// # Examples
///
/// ```
/// use reml_runtime::config::{manifest::Manifest, ConfigFormat, PackageName, ProjectSection, SemanticVersion};
/// use reml_runtime::run_config::{apply_manifest_overrides, ApplyManifestOverridesArgs};
/// use reml_runtime::StageId;
///
/// let manifest = Manifest::builder()
///     .project(ProjectSection {
///         name: PackageName("example".into()),
///         version: SemanticVersion("0.1.0".into()),
///         ..ProjectSection::default()
///     })
///     .finish()
///     .expect("valid manifest");
/// let args = ApplyManifestOverridesArgs {
///     manifest: &manifest,
///     format: ConfigFormat::Toml,
///     stage: StageId::Stable,
/// };
/// let overrides = apply_manifest_overrides(args);
/// assert!(overrides.manifest_extension.contains_key("source"));
/// ```
///
/// # Notes
///
/// - The caller owns the result.
/// - The caller manages the lifetime of its references.
/// - Shared reads are thread-safe.
#[derive(Debug, Clone, Default)]
pub struct RunConfigManifestOverrides {
    /// Manifest-derived extension payload.
    pub manifest_extension: Map<String, Value>,
    /// Compatibility layer reconstructed from the manifest.
    pub compatibility_layer: Option<CompatibilityLayer>,
    /// Manifest setting for the parser's canonical language reader mode.
    pub canonical_language: Option<Value>,
}

/// Input to the construction of manifest-derived run configuration extensions.
///
/// # Examples
///
/// ```
/// use reml_runtime::config::{manifest::Manifest, ConfigFormat, PackageName, ProjectSection, SemanticVersion};
/// use reml_runtime::run_config::ApplyManifestOverridesArgs;
/// use reml_runtime::StageId;
///
/// let manifest = Manifest::builder()
///     .project(ProjectSection {
///         name: PackageName("example".into()),
///         version: SemanticVersion("0.1.0".into()),
///         ..ProjectSection::default()
///     })
///     .finish()
///     .expect("valid manifest");
/// let args = ApplyManifestOverridesArgs {
///     manifest: &manifest,
///     format: ConfigFormat::Toml,
///     stage: StageId::Stable,
/// };
/// let _ = args;
/// ```
pub struct ApplyManifestOverridesArgs<'a> {
    /// Parsed manifest.
    pub manifest: &'a Manifest,
    /// Format used to select the manifest compatibility layer.
    pub format: ConfigFormat,
    /// Stage to execute.
    pub stage: StageId,
}

/// Returns a new `RunConfig` that applies the config compatibility layer.
///
/// # Examples
///
/// ```
/// use reml_runtime::config::ConfigCompatibility;
/// use reml_runtime::run_config::{with_compat, RunConfig};
///
/// let config = RunConfig::default();
/// let updated = with_compat(&config, ConfigCompatibility::relaxed_json());
/// assert!(updated.extension("config").is_some());
/// ```
pub fn with_compat(run_config: &RunConfig, compat: ConfigCompatibility) -> RunConfig {
    run_config.with_extension("config", |mut extension| {
        if let Ok(value) = serde_json::to_value(&compat) {
            extension.insert("compatibility".into(), value);
        }
        extension
    })
}

/// Reconstructs the compatibility layer from `RunConfig.extensions["config"]`.
///
/// Returns a layer only if `compatibility` is an object that decodes as `ConfigCompatibility`.
/// A string `compatibility_profile` is retained as the `profile_label`.
pub fn compatibility_layer_from_run_config(run_config: &RunConfig) -> Option<CompatibilityLayer> {
    let config_extension = run_config.extension("config")?;
    let compatibility_value = config_extension.get("compatibility")?;
    let compatibility: ConfigCompatibility =
        serde_json::from_value(compatibility_value.clone()).ok()?;
    let profile_label = config_extension
        .get("compatibility_profile")
        .and_then(|value| value.as_str())
        .map(ToOwned::to_owned);
    Some(CompatibilityLayer::new(compatibility, profile_label))
}

/// Resolves the compatibility settings using run configuration precedence.
///
/// Checks the run configuration's config extension, environment, manifest, and defaults in that order.
pub fn resolve_compat_with_run_config(
    run_config: &RunConfig,
    format: ConfigFormat,
    stage: StageId,
    env: Option<CompatibilityLayer>,
    manifest: Option<CompatibilityLayer>,
) -> ResolvedConfigCompatibility {
    let cli = compatibility_layer_from_run_config(run_config);
    resolve_compat(ResolveCompatOptions {
        format,
        stage,
        cli,
        env,
        manifest,
    })
}

/// Builds the settings transferred from `reml.toml` to `RunConfig`.
///
/// # Examples
///
/// ```
/// use reml_runtime::config::{manifest::Manifest, ConfigFormat, PackageName, ProjectSection, SemanticVersion};
/// use reml_runtime::run_config::{apply_manifest_overrides, ApplyManifestOverridesArgs};
/// use reml_runtime::StageId;
///
/// let manifest = Manifest::builder()
///     .project(ProjectSection {
///         name: PackageName("example".into()),
///         version: SemanticVersion("0.1.0".into()),
///         ..ProjectSection::default()
///     })
///     .finish()
///     .expect("valid manifest");
/// let args = ApplyManifestOverridesArgs {
///     manifest: &manifest,
///     format: ConfigFormat::Toml,
///     stage: StageId::Stable,
/// };
/// let overrides = apply_manifest_overrides(args);
/// assert!(overrides.manifest_extension.contains_key("project"));
/// ```
///
/// # Notes
///
/// - The caller owns the result.
/// - The manifest is borrowed only for the duration of the call.
/// - Shared reads are thread-safe.
pub fn apply_manifest_overrides(
    args: ApplyManifestOverridesArgs<'_>,
) -> RunConfigManifestOverrides {
    let mut manifest_payload = Map::new();
    manifest_payload.insert("source".into(), json!("manifest"));
    if let Some(path) = args.manifest.manifest_path() {
        manifest_payload.insert("path".into(), Value::String(path.display().to_string()));
    }
    manifest_payload.insert(
        "runtime_stage".into(),
        Value::String(args.stage.as_str().to_string()),
    );
    manifest_payload.insert("project".into(), project_payload(args.manifest));
    if let Some(build) = build_payload(args.manifest) {
        manifest_payload.insert("build".into(), build);
    }

    let compatibility_layer = args.manifest.compatibility_layer(args.format, args.stage);
    if let Some(layer) = &compatibility_layer {
        manifest_payload.insert("compatibility_source".into(), json!("manifest"));
        if let Some(label) = layer.profile_label.as_ref() {
            manifest_payload.insert("compatibility_profile".into(), json!(label));
        }
        if let Ok(value) = serde_json::to_value(&layer.compatibility) {
            manifest_payload.insert("compatibility".into(), value);
        }
        let feature_guard: Vec<Value> = layer
            .compatibility
            .feature_guard
            .iter()
            .cloned()
            .map(Value::String)
            .collect();
        if !feature_guard.is_empty() {
            manifest_payload.insert("feature_guard".into(), Value::Array(feature_guard));
        }
    }

    let canonical_language = args.manifest.language.as_ref().map(|language| {
        json!({
            "profileId": language.profile,
            "profileVersion": language.version,
            "edition": language.edition,
            "profile": language.mode,
        })
    });

    RunConfigManifestOverrides {
        manifest_extension: manifest_payload,
        compatibility_layer,
        canonical_language,
    }
}

/// Converts the manifest's project section to a JSON payload.
fn project_payload(manifest: &Manifest) -> Value {
    let mut project = Map::new();
    project.insert("name".into(), json!(manifest.project.name.0));
    project.insert("version".into(), json!(manifest.project.version.0));
    project.insert("stage".into(), json!(manifest.project.stage.as_str()));
    if !manifest.project.capabilities.is_empty() {
        let caps = manifest
            .project
            .capabilities
            .iter()
            .map(|capability| Value::String(capability.0.clone()))
            .collect();
        project.insert("capabilities".into(), Value::Array(caps));
    }
    Value::Object(project)
}

/// Converts the build section to a JSON payload and returns `None` if it is empty.
fn build_payload(manifest: &Manifest) -> Option<Value> {
    let mut build = Map::new();
    if let Some(target) = manifest.build.target.as_ref() {
        if !target.0.is_empty() {
            build.insert("target".into(), json!(target.0));
        }
    }
    if !manifest.build.targets.is_empty() {
        let targets = manifest
            .build
            .targets
            .iter()
            .filter(|triple| !triple.0.is_empty())
            .map(|triple| Value::String(triple.0.clone()))
            .collect::<Vec<_>>();
        if !targets.is_empty() {
            build.insert("targets".into(), Value::Array(targets));
        }
    }
    if !manifest.build.features.is_empty() {
        let features = manifest
            .build
            .features
            .iter()
            .map(|feature| Value::String(feature.clone()))
            .collect::<Vec<_>>();
        build.insert("features".into(), Value::Array(features));
    }
    build.insert("optimize".into(), json!(manifest.build.optimize.as_str()));
    build.insert(
        "warnings_as_errors".into(),
        json!(manifest.build.warnings_as_errors),
    );
    if build.values().all(|value| *value == Value::Null) {
        None
    } else {
        Some(Value::Object(build))
    }
}
