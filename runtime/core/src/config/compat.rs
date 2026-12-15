//! Configuration compatibility profiles and violation diagnostics.
//!
//! Builds profiles by format, stage, and input source for Reml configuration
//! parsing and generates diagnostics for compatibility violations.
//! Use [`ConfigCompatibility`], [`compatibility_profile_for_stage`], and [`resolve_compat`]
//! as the entry points.

use crate::{
    prelude::ensure::{DiagnosticSeverity, GuardDiagnostic},
    stage::StageId,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    collections::BTreeSet,
    fmt,
    path::{Path, PathBuf},
    str::FromStr,
};

/// Domain shared by compatibility diagnostics.
const CONFIG_COMPAT_DOMAIN: &str = "config";

/// Diagnostic code for a trailing comma violation.
pub const CONFIG_COMPAT_TRAILING_COMMA_CODE: &str = "config.compat.trailing_comma";
/// Diagnostic code for an unquoted key violation.
pub const CONFIG_COMPAT_UNQUOTED_KEY_CODE: &str = "config.compat.unquoted_key";
/// Diagnostic code for a duplicate key violation.
pub const CONFIG_COMPAT_DUPLICATE_KEY_CODE: &str = "config.compat.duplicate_key";
/// Diagnostic code for a numeric format violation.
pub const CONFIG_COMPAT_NUMBER_CODE: &str = "config.compat.number_format";
pub const CONFIG_COMPAT_OPTION_INVALID_CODE: &str = "config.compat.option_invalid";
pub const CONFIG_FEATURE_MISMATCH_CODE: &str = "config.feature.mismatch";

/// CLIの互換設定と同名の項目を提供する環境変数。
pub const CONFIG_COMPAT_ENV_FIELDS: &[(&str, &str)] = &[
    ("REML_CONFIG_TRIVIA", "trivia"),
    ("REML_CONFIG_TRAILING_COMMA", "trailing_comma"),
    ("REML_CONFIG_UNQUOTED_KEY", "unquoted_key"),
    ("REML_CONFIG_DUPLICATE_KEY", "duplicate_key"),
    ("REML_CONFIG_NUMBER", "number"),
    ("REML_CONFIG_FEATURE_GUARD", "feature_guard"),
];

/// Compatibility settings for a configuration file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConfigCompatibility {
    /// Compatibility settings for comments and other trivia.
    #[serde(default)]
    pub trivia: ConfigTriviaProfile,
    /// Trailing comma policy.
    #[serde(default)]
    pub trailing_comma: TrailingCommaMode,
    /// Unquoted key policy.
    #[serde(default)]
    pub unquoted_key: KeyPolicy,
    /// Duplicate key policy.
    #[serde(default)]
    pub duplicate_key: DuplicateKeyPolicy,
    /// Numeric representation compatibility mode.
    #[serde(default)]
    pub number: NumberCompatibility,
    /// Names of guards controlling compatibility features.
    #[serde(default)]
    pub feature_guard: BTreeSet<String>,
}

/// 設定元が明示した項目を保持する。`Some` の空集合も指定値として扱う。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigCompatibilityOverrides {
    pub trivia: Option<ConfigTriviaProfile>,
    pub trailing_comma: Option<TrailingCommaMode>,
    pub unquoted_key: Option<KeyPolicy>,
    pub duplicate_key: Option<DuplicateKeyPolicy>,
    pub number: Option<NumberCompatibility>,
    pub feature_guard: Option<BTreeSet<String>>,
}

impl ConfigCompatibilityOverrides {
    /// CLIと環境変数で同じ項目名と値を受け付ける。
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        fn parse<T: for<'de> Deserialize<'de>>(value: &str) -> Result<T, String> {
            serde_json::from_value(Value::String(value.to_owned())).map_err(|error| error.to_string())
        }
        match key {
            "trailing_comma" => self.trailing_comma = Some(parse(value)?),
            "unquoted_key" => self.unquoted_key = Some(parse(value)?),
            "duplicate_key" => self.duplicate_key = Some(parse(value)?),
            "number" => self.number = Some(parse(value)?),
            "trivia" => {
                self.trivia = Some(serde_json::from_str(value).map_err(|error| error.to_string())?);
            }
            "feature_guard" => {
                let mut features = BTreeSet::new();
                if !value.trim().is_empty() {
                    for item in value.split(',').map(str::trim) {
                        if item.is_empty() {
                            return Err("feature名が空です".into());
                        }
                        features.insert(item.to_owned());
                    }
                }
                self.feature_guard = Some(features);
            }
            _ => return Err("未知の設定項目です".into()),
        }
        Ok(())
    }
}

impl Default for ConfigCompatibility {
    fn default() -> Self {
        Self::strict_json()
    }
}

impl ConfigCompatibility {
    /// Strict JSON profile for `Stage::Stable`.
    pub fn strict_json() -> Self {
        Self {
            trivia: ConfigTriviaProfile::strict_json(),
            trailing_comma: TrailingCommaMode::Forbid,
            unquoted_key: KeyPolicy::Forbid,
            duplicate_key: DuplicateKeyPolicy::Error,
            number: NumberCompatibility::Strict,
            feature_guard: BTreeSet::new(),
        }
    }

    /// Relaxed JSON profile for the Beta and Experimental stages.
    pub fn relaxed_json() -> Self {
        Self {
            trivia: ConfigTriviaProfile::json_relaxed(),
            trailing_comma: TrailingCommaMode::ArraysAndObjects,
            unquoted_key: KeyPolicy::AllowAlpha,
            duplicate_key: DuplicateKeyPolicy::LastWriteWins,
            number: NumberCompatibility::AllowLeadingPlus,
            feature_guard: BTreeSet::new(),
        }
    }

    /// Strict TOML profile with compatibility extensions explicitly restricted.
    pub fn strict_toml() -> Self {
        Self {
            trivia: ConfigTriviaProfile::toml_relaxed(),
            trailing_comma: TrailingCommaMode::Forbid,
            unquoted_key: KeyPolicy::AllowAlphaNumeric,
            duplicate_key: DuplicateKeyPolicy::Error,
            number: NumberCompatibility::Strict,
            feature_guard: BTreeSet::new(),
        }
    }

    /// Relaxed TOML profile, the default for `Stage::Stable`.
    pub fn relaxed_toml() -> Self {
        Self {
            trivia: ConfigTriviaProfile::toml_relaxed(),
            trailing_comma: TrailingCommaMode::ArraysAndObjects,
            unquoted_key: KeyPolicy::AllowAlphaNumeric,
            duplicate_key: DuplicateKeyPolicy::Error,
            number: NumberCompatibility::Strict,
            feature_guard: BTreeSet::new(),
        }
    }

    /// Initial settings for each format at `Stage::Stable`.
    pub fn stable(format: ConfigFormat) -> Self {
        match format {
            ConfigFormat::Json => Self::strict_json(),
            ConfigFormat::Toml => Self::relaxed_toml(),
        }
    }
}

/// Builds the recommended compatibility profile for a stage and format.
pub fn compatibility_profile_for_stage(
    format: ConfigFormat,
    stage: StageId,
) -> ConfigCompatibility {
    match stage {
        StageId::Stable => ConfigCompatibility::stable(format),
        StageId::Beta => match format {
            ConfigFormat::Json => ConfigCompatibility::relaxed_json(),
            ConfigFormat::Toml => ConfigCompatibility::relaxed_toml(),
        },
        StageId::Alpha => match format {
            ConfigFormat::Json => ConfigCompatibility::relaxed_json(),
            ConfigFormat::Toml => ConfigCompatibility::strict_toml(),
        },
        StageId::Experimental => match format {
            ConfigFormat::Json => ConfigCompatibility::relaxed_json(),
            ConfigFormat::Toml => ConfigCompatibility::relaxed_toml(),
        },
    }
}

/// Formats supported by the `config.compatibility` section.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConfigFormat {
    /// JSON configuration file.
    Json,
    /// TOML configuration file.
    Toml,
}

impl ConfigFormat {
    /// Returns the format name as a string.
    pub fn as_str(&self) -> &'static str {
        match self {
            ConfigFormat::Json => "json",
            ConfigFormat::Toml => "toml",
        }
    }
}

impl FromStr for ConfigFormat {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "json" => Ok(Self::Json),
            "toml" => Ok(Self::Toml),
            _ => Err("json または toml を指定してください"),
        }
    }
}

/// Compatibility profile identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompatibilityProfile {
    /// Strict JSON profile.
    StrictJson,
    /// Relaxed JSON profile.
    JsonRelaxed,
    /// Strict TOML profile.
    TomlStrict,
    /// Relaxed TOML profile.
    TomlRelaxed,
}

impl CompatibilityProfile {
    /// Returns the format covered by the profile.
    pub fn format(&self) -> ConfigFormat {
        match self {
            CompatibilityProfile::StrictJson | CompatibilityProfile::JsonRelaxed => {
                ConfigFormat::Json
            }
            CompatibilityProfile::TomlStrict | CompatibilityProfile::TomlRelaxed => {
                ConfigFormat::Toml
            }
        }
    }

    /// Returns the profile's string label.
    pub fn label(&self) -> &'static str {
        match self {
            CompatibilityProfile::StrictJson => "strict-json",
            CompatibilityProfile::JsonRelaxed => "json-relaxed",
            CompatibilityProfile::TomlStrict => "toml-strict",
            CompatibilityProfile::TomlRelaxed => "toml-relaxed",
        }
    }

    /// Builds compatibility settings for the profile.
    pub fn into_compat(self) -> ConfigCompatibility {
        match self {
            CompatibilityProfile::StrictJson => ConfigCompatibility::strict_json(),
            CompatibilityProfile::JsonRelaxed => ConfigCompatibility::relaxed_json(),
            CompatibilityProfile::TomlStrict => ConfigCompatibility::strict_toml(),
            CompatibilityProfile::TomlRelaxed => ConfigCompatibility::relaxed_toml(),
        }
    }
}

impl FromStr for CompatibilityProfile {
    type Err = CompatibilityProfileError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let normalized = s.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "strict" | "strict-json" | "json-strict" => Ok(CompatibilityProfile::StrictJson),
            "json-relaxed" | "relaxed-json" => Ok(CompatibilityProfile::JsonRelaxed),
            "toml" | "toml-strict" | "strict-toml" => Ok(CompatibilityProfile::TomlStrict),
            "toml-relaxed" | "relaxed-toml" => Ok(CompatibilityProfile::TomlRelaxed),
            _ => Err(CompatibilityProfileError::new(s)),
        }
    }
}

/// Error parsing a profile name.
#[derive(Debug, Clone)]
pub struct CompatibilityProfileError {
    /// Input string passed to the parser.
    requested: String,
}

impl CompatibilityProfileError {
    /// Builds an error containing the unrecognized profile name.
    pub fn new(requested: impl Into<String>) -> Self {
        Self {
            requested: requested.into(),
        }
    }

    /// Returns the profile name that could not be parsed.
    pub fn requested(&self) -> &str {
        &self.requested
    }
}

impl fmt::Display for CompatibilityProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "未知の互換プロファイル `{}`", self.requested)
    }
}

impl std::error::Error for CompatibilityProfileError {}

/// Converts a recognized profile name to `ConfigCompatibility`.
pub fn compatibility_profile(name: &str) -> Result<ConfigCompatibility, CompatibilityProfileError> {
    CompatibilityProfile::from_str(name).map(CompatibilityProfile::into_compat)
}

/// Compatibility layer associated with a source such as the CLI, environment, or manifest.
#[derive(Debug, Clone)]
pub struct CompatibilityLayer {
    /// Compatibility settings to apply.
    pub compatibility: ConfigCompatibility,
    /// Profile name supplied by the user.
    pub profile_label: Option<String>,
    specified: Option<ConfigCompatibilityOverrides>,
}

impl CompatibilityLayer {
    /// Creates a compatibility layer.
    pub fn new(compatibility: ConfigCompatibility, profile_label: Option<String>) -> Self {
        Self {
            compatibility,
            profile_label,
            specified: None,
        }
    }

    /// 疎な指定を解決時まで保持する。プロファイルを選んだ層は全項目を指定する。
    pub fn from_overrides(
        base: ConfigCompatibility,
        profile_label: Option<String>,
        overrides: ConfigCompatibilityOverrides,
    ) -> Self {
        let mut resolved = ResolvedConfigCompatibility::with_defaults(ConfigFormat::Json, StageId::Stable);
        resolved.compatibility = base;
        resolved.apply_overrides(&overrides, ConfigCompatibilitySource::Default);
        Self {
            compatibility: resolved.compatibility,
            profile_label,
            specified: Some(overrides),
        }
    }

    pub fn with_profile(
        profile: CompatibilityProfile,
        overrides: ConfigCompatibilityOverrides,
    ) -> Self {
        let layer = Self::from_overrides(
            profile.into_compat(), Some(profile.label().into()), overrides,
        );
        Self::new(layer.compatibility, layer.profile_label)
    }
}

/// Source used to resolve compatibility settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigCompatibilitySource {
    /// Selected by a command-line argument.
    Cli,
    /// Selected by an environment variable.
    Env,
    /// Selected by the manifest.
    Manifest,
    /// Selected by default.
    #[default]
    Default,
}

/// Canonical identity of the public Reml `std.system.config.ConfigSource` type.
///
/// Uses explicit conversions to and from the internal [`ConfigCompatibilitySource`] name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigSource {
    Cli,
    Env,
    Manifest,
    Default,
}

impl From<ConfigSource> for ConfigCompatibilitySource {
    fn from(value: ConfigSource) -> Self {
        match value {
            ConfigSource::Cli => Self::Cli,
            ConfigSource::Env => Self::Env,
            ConfigSource::Manifest => Self::Manifest,
            ConfigSource::Default => Self::Default,
        }
    }
}

impl From<ConfigCompatibilitySource> for ConfigSource {
    fn from(value: ConfigCompatibilitySource) -> Self {
        match value {
            ConfigCompatibilitySource::Cli => Self::Cli,
            ConfigCompatibilitySource::Env => Self::Env,
            ConfigCompatibilitySource::Manifest => Self::Manifest,
            ConfigCompatibilitySource::Default => Self::Default,
        }
    }
}

impl ConfigCompatibilitySource {
    /// Returns the source kind as a string.
    pub fn as_str(&self) -> &'static str {
        match self {
            ConfigCompatibilitySource::Cli => "cli",
            ConfigCompatibilitySource::Env => "env",
            ConfigCompatibilitySource::Manifest => "manifest",
            ConfigCompatibilitySource::Default => "default",
        }
    }
}

/// Input to `resolve_compat`.
#[derive(Debug, Clone)]
pub struct ResolveCompatOptions {
    /// Configuration format to resolve.
    pub format: ConfigFormat,
    /// Current stage.
    pub stage: StageId,
    /// Compatibility layer from the CLI.
    pub cli: Option<CompatibilityLayer>,
    /// Compatibility layer from the environment.
    pub env: Option<CompatibilityLayer>,
    /// Compatibility layer from the manifest.
    pub manifest: Option<CompatibilityLayer>,
}

impl Default for ResolveCompatOptions {
    fn default() -> Self {
        Self {
            format: ConfigFormat::Toml,
            stage: StageId::Stable,
            cli: None,
            env: None,
            manifest: None,
        }
    }
}

/// Resolved compatibility settings.
#[derive(Debug, Clone)]
pub struct ResolvedConfigCompatibility {
    /// Format targeted by the resolution.
    pub format: ConfigFormat,
    /// Source selected by the resolution.
    pub source: ConfigCompatibilitySource,
    /// Selected profile name.
    pub profile_label: Option<String>,
    /// Resolved compatibility settings.
    pub compatibility: ConfigCompatibility,
    /// 項目ごとの採用元。
    pub sources: ConfigCompatibilitySources,
    pub stage: StageId,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ConfigCompatibilitySources {
    pub trivia: ConfigCompatibilitySource,
    pub trailing_comma: ConfigCompatibilitySource,
    pub unquoted_key: ConfigCompatibilitySource,
    pub duplicate_key: ConfigCompatibilitySource,
    pub number: ConfigCompatibilitySource,
    pub feature_guard: ConfigCompatibilitySource,
    pub profile_label: ConfigCompatibilitySource,
}

impl ResolvedConfigCompatibility {
    /// Maps the internal provider spelling to the canonical public `ConfigSource`.
    pub fn public_source(&self) -> ConfigSource {
        self.source.into()
    }

    fn with_defaults(format: ConfigFormat, stage: StageId) -> Self {
        Self {
            format,
            source: ConfigCompatibilitySource::Default,
            profile_label: Some(default_profile_label(format, stage)),
            compatibility: compatibility_profile_for_stage(format, stage),
            sources: ConfigCompatibilitySources::default(),
            stage,
        }
    }

    fn apply_overrides(&mut self, overrides: &ConfigCompatibilityOverrides, source: ConfigCompatibilitySource) {
        macro_rules! field {
            ($name:ident) => {
                if let Some(value) = &overrides.$name {
                    self.compatibility.$name = value.clone();
                    self.sources.$name = source;
                    self.source = source;
                }
            };
        }
        field!(trivia);
        field!(trailing_comma);
        field!(unquoted_key);
        field!(duplicate_key);
        field!(number);
        field!(feature_guard);
    }

    fn apply_layer(&mut self, layer: CompatibilityLayer, source: ConfigCompatibilitySource) {
        if let Some(specified) = layer.specified {
            self.apply_overrides(&specified, source);
            if layer.profile_label.is_some() {
                self.profile_label = layer.profile_label;
                self.sources.profile_label = source;
                self.source = source;
            }
            return;
        }
        self.source = source;
        self.profile_label = layer.profile_label;
        self.compatibility = layer.compatibility;
        self.sources = ConfigCompatibilitySources {
            trivia: source,
            trailing_comma: source,
            unquoted_key: source,
            duplicate_key: source,
            number: source,
            feature_guard: source,
            profile_label: source,
        };
    }
}

/// 明示した項目ごとに `CLI > 環境変数 > マニフェスト > 既定値` を適用する。
pub fn resolve_compat(options: ResolveCompatOptions) -> ResolvedConfigCompatibility {
    let mut resolved = ResolvedConfigCompatibility::with_defaults(options.format, options.stage);
    for (source, layer) in [
        (ConfigCompatibilitySource::Manifest, options.manifest),
        (ConfigCompatibilitySource::Env, options.env),
        (ConfigCompatibilitySource::Cli, options.cli),
    ] {
        if let Some(layer) = layer {
            resolved.apply_layer(layer, source);
        }
    }
    resolved
}

/// 出所と指定項目を保持した設定入力の診断を作る。
pub fn invalid_compatibility_option(
    source: ConfigCompatibilitySource,
    key_path: &[&str],
    location: &str,
    detail: &str,
) -> GuardDiagnostic {
    let mut extensions = Map::new();
    extensions.insert("config".into(), json!({
        "source": source,
        "location": location,
        "key_path": key_path,
    }));
    GuardDiagnostic {
        code: CONFIG_COMPAT_OPTION_INVALID_CODE,
        domain: CONFIG_COMPAT_DOMAIN,
        severity: DiagnosticSeverity::Error,
        message: format!("{location} の設定「{}」が無効です。{detail}", key_path.join(".")),
        notes: Vec::new(),
        extensions,
        audit_metadata: Map::new(),
    }
}

/// 実行対象の対応と互換設定の両方で要求featureを照合する。
pub fn validate_compatibility_features(
    resolved: &ResolvedConfigCompatibility,
    required: &BTreeSet<String>,
    target: &BTreeSet<String>,
    manifest_path: Option<&Path>,
) -> Option<GuardDiagnostic> {
    let stage = resolved.stage;
    let missing_in_target: Vec<_> = required.difference(target).collect();
    let missing_in_compat: Vec<_> = required.difference(&resolved.compatibility.feature_guard).collect();
    if missing_in_target.is_empty() && missing_in_compat.is_empty() {
        return None;
    }
    let severity = if missing_in_target.is_empty() && stage == StageId::Experimental {
        DiagnosticSeverity::Warning
    } else {
        DiagnosticSeverity::Error
    };
    let mut extensions = Map::new();
    extensions.insert("config".into(), json!({
        "source": resolved.sources.feature_guard,
        "key_path": ["config", "compatibility", resolved.format.as_str(), "feature_guard"],
        "manifest_path": manifest_path,
        "compatibility": {"format": resolved.format, "stage": stage.as_str(), "profile": resolved.profile_label},
        "compatibility_sources": resolved.sources,
        "feature_guard": {
            "required": required,
            "compat_declared": resolved.compatibility.feature_guard,
            "target_active": target,
            "missing_in_target": missing_in_target,
            "missing_in_compat": missing_in_compat,
        },
    }));
    let message = format!(
        "要求featureを利用できません。対象に不足するfeatureは {missing_in_target:?}、互換設定に不足するfeatureは {missing_in_compat:?} です"
    );
    let audit_metadata = [
        ("config.source".into(), json!(resolved.sources.feature_guard)),
        ("config.compatibility_sources".into(), json!(resolved.sources)),
    ].into_iter().collect();
    Some(GuardDiagnostic {
        code: CONFIG_FEATURE_MISMATCH_CODE,
        domain: CONFIG_COMPAT_DOMAIN,
        severity,
        message,
        notes: Vec::new(),
        extensions,
        audit_metadata,
    })
}

/// Returns the default profile name for the stage and format.
fn default_profile_label(format: ConfigFormat, stage: StageId) -> String {
    match (format, stage) {
        (ConfigFormat::Json, StageId::Stable) => "strict-json".to_string(),
        (ConfigFormat::Json, _) => "json-relaxed".to_string(),
        (ConfigFormat::Toml, StageId::Alpha) => "toml-strict".to_string(),
        (ConfigFormat::Toml, _) => "toml-relaxed".to_string(),
    }
}

/// Kind of compatibility violation in a configuration file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompatibilityViolationKind {
    /// Trailing comma violation.
    TrailingComma,
    /// Unquoted key violation.
    UnquotedKey,
    /// Duplicate key violation.
    DuplicateKey,
    /// Numeric representation violation.
    NumberFormat,
}

impl CompatibilityViolationKind {
    /// Returns the diagnostic code for the violation.
    pub fn code(&self) -> &'static str {
        match self {
            CompatibilityViolationKind::TrailingComma => CONFIG_COMPAT_TRAILING_COMMA_CODE,
            CompatibilityViolationKind::UnquotedKey => CONFIG_COMPAT_UNQUOTED_KEY_CODE,
            CompatibilityViolationKind::DuplicateKey => CONFIG_COMPAT_DUPLICATE_KEY_CODE,
            CompatibilityViolationKind::NumberFormat => CONFIG_COMPAT_NUMBER_CODE,
        }
    }

    /// Returns the violation's identifying label.
    pub fn label(&self) -> &'static str {
        match self {
            CompatibilityViolationKind::TrailingComma => "trailing_comma",
            CompatibilityViolationKind::UnquotedKey => "unquoted_key",
            CompatibilityViolationKind::DuplicateKey => "duplicate_key",
            CompatibilityViolationKind::NumberFormat => "number_format",
        }
    }

    /// Returns the default diagnostic message.
    fn default_message(&self) -> &'static str {
        match self {
            CompatibilityViolationKind::TrailingComma => {
                "許可されていないトレーリングカンマが検出されました"
            }
            CompatibilityViolationKind::UnquotedKey => {
                "互換ポリシーで禁止された bare key が検出されました"
            }
            CompatibilityViolationKind::DuplicateKey => "設定内で重複したキーが検出されました",
            CompatibilityViolationKind::NumberFormat => {
                "互換ポリシーに反する数値表現が検出されました"
            }
        }
    }
}

/// Metadata for a compatibility violation diagnostic.
pub struct CompatibilityDiagnosticContext<'a> {
    pub source: &'a str,
    pub path: Option<&'a Path>,
    pub key_path: &'a [&'a str],
    pub format: Option<ConfigFormat>,
    pub profile_label: Option<&'a str>,
    pub stage: Option<StageId>,
    pub detail: Option<String>,
}

/// Builds a `GuardDiagnostic` for a compatibility violation.
pub fn compatibility_violation_diagnostic(
    kind: CompatibilityViolationKind,
    context: CompatibilityDiagnosticContext<'_>,
) -> GuardDiagnostic {
    let CompatibilityDiagnosticContext {
        source,
        path,
        key_path,
        format,
        profile_label,
        stage,
        detail,
    } = context;
    let message = detail.unwrap_or_else(|| kind.default_message().to_string());
    let mut config_payload = Map::new();
    config_payload.insert("source".into(), Value::String(source.to_string()));
    if let Some(path) = path {
        config_payload.insert("path".into(), Value::String(path.display().to_string()));
    }
    if !key_path.is_empty() {
        config_payload.insert(
            "key_path".into(),
            Value::Array(
                key_path
                    .iter()
                    .map(|segment| Value::String((*segment).to_string()))
                    .collect(),
            ),
        );
    }
    let mut audit = Map::new();
    audit.insert("config.source".into(), Value::String(source.to_string()));
    if let Some(path) = path {
        audit.insert(
            "config.path".into(),
            Value::String(path.display().to_string()),
        );
    }
    if let Some(key_path_value) = config_payload.get("key_path") {
        audit.insert("config.key_path".into(), key_path_value.clone());
    }
    let mut compat_object = Map::new();
    compat_object.insert("violation".into(), Value::String(kind.label().to_string()));
    if let Some(format) = format {
        compat_object.insert("format".into(), Value::String(format.as_str().to_string()));
    }
    if let Some(profile) = profile_label {
        compat_object.insert("profile".into(), Value::String(profile.to_string()));
    }
    if let Some(stage) = stage {
        compat_object.insert("stage".into(), Value::String(stage.as_str().to_string()));
    }
    config_payload.insert("compatibility".into(), Value::Object(compat_object.clone()));
    audit.insert("config.compatibility".into(), Value::Object(compat_object));

    let mut extensions = Map::new();
    extensions.insert("config".into(), Value::Object(config_payload));

    GuardDiagnostic {
        code: kind.code(),
        domain: CONFIG_COMPAT_DOMAIN,
        severity: DiagnosticSeverity::Error,
        message,
        notes: Vec::new(),
        extensions,
        audit_metadata: audit,
    }
}

/// Lexical compatibility settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConfigTriviaProfile {
    /// Opening token for a line comment.
    #[serde(default = "ConfigTriviaProfile::default_line")]
    pub line: Vec<String>,
    /// Opening and closing block comment tokens.
    #[serde(default = "ConfigTriviaProfile::default_block")]
    pub block: Vec<CommentPair>,
    /// Whether shebangs are allowed.
    #[serde(default)]
    pub shebang: bool,
    /// Whether inline comments starting with `#` are allowed.
    #[serde(default)]
    pub hash_inline: bool,
    /// Prefixes recognized as doc comments.
    #[serde(default)]
    pub doc_comment: Option<String>,
}

impl Default for ConfigTriviaProfile {
    fn default() -> Self {
        Self::strict_json()
    }
}

impl ConfigTriviaProfile {
    /// Lexical compatibility profile for strict JSON.
    pub fn strict_json() -> Self {
        Self {
            line: Vec::new(),
            block: Vec::new(),
            shebang: false,
            hash_inline: false,
            doc_comment: None,
        }
    }

    /// Lexical compatibility profile for relaxed JSON.
    pub fn json_relaxed() -> Self {
        Self {
            line: vec!["//".into()],
            block: vec![CommentPair::non_nested("/*", "*/")],
            shebang: true,
            hash_inline: false,
            doc_comment: None,
        }
    }

    /// Lexical compatibility profile for relaxed TOML.
    pub fn toml_relaxed() -> Self {
        Self {
            line: vec!["#".into(), "//".into()],
            block: Vec::new(),
            shebang: false,
            hash_inline: true,
            doc_comment: None,
        }
    }

    /// Returns the default line comment tokens.
    fn default_line() -> Vec<String> {
        vec!["//".into()]
    }

    /// Returns the default block comment tokens.
    fn default_block() -> Vec<CommentPair> {
        vec![CommentPair::default()]
    }
}

/// Block comment token pair.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommentPair {
    /// Opening token for a block comment.
    pub start: String,
    /// Closing token for a block comment.
    pub end: String,
    /// Whether block comments can nest.
    #[serde(default = "CommentPair::default_nested")]
    pub nested: bool,
}

impl CommentPair {
    /// Creates a block comment pair from the specified opening and closing tokens.
    pub fn new(start: impl Into<String>, end: impl Into<String>, nested: bool) -> Self {
        Self {
            start: start.into(),
            end: end.into(),
            nested,
        }
    }

    /// Creates a block comment pair that disallows nesting.
    pub fn non_nested(start: impl Into<String>, end: impl Into<String>) -> Self {
        Self::new(start, end, false)
    }

    /// Creates the default block comment pair.
    fn default() -> Self {
        Self::non_nested("/*", "*/")
    }

    /// Default nesting policy for block comments.
    fn default_nested() -> bool {
        true
    }
}

/// Trailing comma policy.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TrailingCommaMode {
    /// Disallows all trailing commas.
    #[default]
    Forbid,
    /// Allows trailing commas only in arrays.
    Arrays,
    /// Allows trailing commas only in objects.
    Objects,
    /// Allows trailing commas in both arrays and objects.
    ArraysAndObjects,
}

/// Unquoted key policy.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum KeyPolicy {
    /// Disallows unquoted keys.
    #[default]
    Forbid,
    /// Allows only ASCII letters.
    AllowAlpha,
    /// Allows only ASCII letters and digits.
    AllowAlphaNumeric,
}

/// Duplicate key policy.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateKeyPolicy {
    /// Rejects duplicate keys.
    #[default]
    Error,
    /// Keeps the last value.
    LastWriteWins,
    /// Collects all values.
    CollectAll,
}

/// Numeric compatibility mode.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NumberCompatibility {
    /// Allows only strict numeric syntax.
    #[default]
    Strict,
    /// Allows numbers with a leading `+`.
    AllowLeadingPlus,
    /// Allows hexadecimal floating-point representations.
    AllowHexFloat,
}

/// Builder for compatibility violation diagnostics.
pub struct CompatibilityDiagnosticBuilder {
    kind: CompatibilityViolationKind,
    source: String,
    path: Option<PathBuf>,
    key_path: Vec<String>,
    format: Option<ConfigFormat>,
    profile_label: Option<String>,
    stage: Option<StageId>,
    detail: Option<String>,
}

impl CompatibilityDiagnosticBuilder {
    /// Creates a compatibility violation diagnostic builder.
    pub fn new(kind: CompatibilityViolationKind, source: impl Into<String>) -> Self {
        Self {
            kind,
            source: source.into(),
            path: None,
            key_path: Vec::new(),
            format: None,
            profile_label: None,
            stage: None,
            detail: None,
        }
    }

    /// Sets the path reported by the diagnostic.
    pub fn path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// Sets the key path within the configuration.
    pub fn key_path(mut self, segments: &[&str]) -> Self {
        self.key_path = segments.iter().map(|s| s.to_string()).collect();
        self
    }

    /// Adds the format.
    pub fn format(mut self, format: ConfigFormat) -> Self {
        self.format = Some(format);
        self
    }

    /// Adds the profile label.
    pub fn profile_label(mut self, label: impl Into<String>) -> Self {
        self.profile_label = Some(label.into());
        self
    }

    /// Adds the stage.
    pub fn stage(mut self, stage: StageId) -> Self {
        self.stage = Some(stage);
        self
    }

    /// Overrides the detailed message.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Builds the diagnostic data.
    pub fn build(self) -> GuardDiagnostic {
        let key_path = self.key_path;
        let key_path_refs: Vec<&str> = key_path.iter().map(|s| s.as_str()).collect();
        compatibility_violation_diagnostic(
            self.kind,
            CompatibilityDiagnosticContext {
                source: &self.source,
                path: self.path.as_deref(),
                key_path: &key_path_refs,
                format: self.format,
                profile_label: self.profile_label.as_deref(),
                stage: self.stage,
                detail: self.detail,
            },
        )
    }
}
