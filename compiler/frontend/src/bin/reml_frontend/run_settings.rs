//! Owns CLI execution settings, builds `RunConfig`, and applies configuration layers.
use super::lsp_settings::{LspConfigOverrides, LspOverrideFlags};
use reml_frontend::{
    diagnostic::filter::{AuditPolicy, DiagnosticFilter},
    lexer::IdentifierProfile,
    parser::{LeftRecursionMode, RunConfig, SyntaxRecoveryLimits, SyntaxRecoveryMode},
};
use reml_runtime::{run_config::RunConfigManifestOverrides, text::LocaleId};
use reml_runtime_core::{
    config::{
        resolve_compat, CompatibilityLayer, ConfigFormat, ResolveCompatOptions,
        ResolvedConfigCompatibility,
    },
    stage::StageId as RuntimeStageId,
};
use serde_json::{json, Map, Value};
use std::ops::{Deref, DerefMut};
#[derive(Clone)]
/// Wrapper for execution settings assembled from the CLI.
pub(super) struct RunSettings {
    pub(super) config: RunConfig,
    pub(super) experimental_effects: bool,
    pub(super) lex_identifier_profile: IdentifierProfile,
    pub(super) lex_identifier_locale: Option<LocaleId>,
    pub(super) syntax_recovery: Option<SyntaxRecoveryMode>,
    pub(super) syntax_limits: SyntaxRecoveryLimits,
    pub(super) diagnostic_filter: Option<DiagnosticFilter>,
    pub(super) audit_policy: Option<AuditPolicy>,
    pub(super) config_compat_cli: Option<CompatibilityLayer>,
    pub(super) config_compat_env: Option<CompatibilityLayer>,
    pub(super) config_compat_manifest: Option<CompatibilityLayer>,
    pub(super) config_compat_arguments: Vec<(String, String)>,
    pub(super) config_stage: RuntimeStageId,
    pub(super) config_format: ConfigFormat,
}

impl Default for RunSettings {
    /// Builds the default `RunSettings`.
    fn default() -> Self {
        let config = RunConfig {
            trace: false,
            legacy_result: true,
            left_recursion: LeftRecursionMode::Off,
            ..RunConfig::default()
        };
        Self {
            config,
            experimental_effects: false,
            lex_identifier_profile: IdentifierProfile::Unicode,
            lex_identifier_locale: None,
            syntax_recovery: None,
            syntax_limits: SyntaxRecoveryLimits::default(),
            diagnostic_filter: None,
            audit_policy: None,
            config_compat_cli: None,
            config_compat_env: None,
            config_compat_manifest: None,
            config_compat_arguments: Vec::new(),
            config_stage: RuntimeStageId::Stable,
            config_format: ConfigFormat::Toml,
        }
    }
}

impl Deref for RunSettings {
    type Target = RunConfig;

    /// Provides a shared reference to `RunConfig`.
    fn deref(&self) -> &Self::Target {
        &self.config
    }
}

impl DerefMut for RunSettings {
    /// Provides a mutable reference to `RunConfig`.
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.config
    }
}

impl RunSettings {
    /// Builds a `RunConfig` with the extensions applied.
    pub(super) fn to_run_config(&self) -> RunConfig {
        let mut config = self.config.clone();
        config = config.with_extension("lex", |existing| self.lex_extension(existing));
        if self.syntax_recovery.is_some()
            || self.syntax_limits.max_diagnostics.is_some()
            || self.syntax_limits.max_recoveries.is_some()
        {
            config = config.with_extension("source_syntax", |existing| {
                let mut payload = existing
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                if let Some(mode) = self.syntax_recovery {
                    payload.insert("recovery".into(), json!(mode.as_str()));
                }
                if let Some(limit) = self.syntax_limits.max_diagnostics {
                    payload.insert("max_diagnostics".into(), json!(limit));
                }
                if let Some(limit) = self.syntax_limits.max_recoveries {
                    payload.insert("max_recoveries".into(), json!(limit));
                }
                Value::Object(payload)
            });
        }
        if let Some(filter) = &self.diagnostic_filter {
            config = config.with_extension("diagnostics", |existing| {
                diagnostic_payload(existing, filter)
            });
        }
        if let Some(policy) = &self.audit_policy {
            config = config.with_extension("audit", |existing| audit_payload(existing, policy));
        }
        if self.experimental_effects {
            config = config.with_extension("effects", experimental_effect_payload);
        }
        let resolved_compat = self.resolve_config_compat();
        config.set_config_compat(resolved_compat.clone());
        config = config.with_extension("config", |existing| {
            config_compat_payload(existing, &resolved_compat)
        });
        config
    }

    /// Applies overrides from the LSP configuration file.
    pub(super) fn apply_lsp_config_overrides(
        &mut self,
        overrides: LspConfigOverrides,
        flags: LspOverrideFlags,
    ) {
        apply_lsp_parser_switches(&mut self.config, &overrides);
        apply_lsp_diagnostic_switches(&mut self.config, &overrides, &flags);
        if let Some(legacy_result) = overrides.legacy_result {
            self.config.legacy_result = legacy_result;
        }
        if let Some(experimental_effects) = overrides.experimental_effects {
            if !flags.experimental_effects_overridden {
                self.experimental_effects = experimental_effects;
            }
        }
        if let Some(extensions) = overrides.extensions {
            for (key, value) in extensions {
                self.config = self.config.clone().insert_extension(key, value);
            }
        }
    }

    /// Builds JSON for the lex extension.
    pub(super) fn lex_extension(&self, existing: Option<&Value>) -> Value {
        let mut payload = existing
            .and_then(|value| value.as_object().cloned())
            .unwrap_or_default();
        payload.insert(
            "identifier_profile".to_string(),
            json!(self.lex_identifier_profile.as_str()),
        );
        if let Some(locale) = &self.lex_identifier_locale {
            payload.insert("identifier_locale".to_string(), json!(locale.canonical()));
        }
        payload
            .entry("profile".to_string())
            .or_insert_with(|| json!("strict_json"));
        Value::Object(payload)
    }

    /// Resolves the configuration compatibility layer.
    pub(super) fn resolve_config_compat(&self) -> ResolvedConfigCompatibility {
        resolve_compat(ResolveCompatOptions {
            format: self.config_format,
            stage: self.config_stage,
            cli: self.config_compat_cli.clone(),
            env: self.config_compat_env.clone(),
            manifest: self.config_compat_manifest.clone(),
        })
    }

    /// Returns the resolved configuration compatibility layer.
    pub(super) fn resolved_config_compat(&self) -> ResolvedConfigCompatibility {
        self.resolve_config_compat()
    }

    /// Updates the configuration compatibility stage.
    pub(super) fn set_config_stage(&mut self, stage: RuntimeStageId) {
        self.config_stage = stage;
    }

    /// Returns the configuration compatibility stage.
    pub(super) fn config_stage(&self) -> RuntimeStageId {
        self.config_stage
    }

    /// Returns the configuration format.
    pub(super) fn config_format(&self) -> ConfigFormat {
        self.config_format
    }

    /// Applies manifest-derived `RunConfig` extensions.
    pub(super) fn apply_manifest_overrides(&mut self, overrides: RunConfigManifestOverrides) {
        if let Some(layer) = overrides.compatibility_layer {
            self.config_compat_manifest = Some(layer);
        }
        if let Some(canonical_language) = overrides.canonical_language {
            self.config = self
                .config
                .clone()
                .insert_extension("canonical_language", canonical_language);
        }
        let manifest_payload = Value::Object(overrides.manifest_extension);
        self.config = self.config.with_extension("config", |existing| {
            let mut payload = existing
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_default();
            payload.insert("manifest".into(), manifest_payload.clone());
            Value::Object(payload)
        });
    }

    /// Returns the diagnostic filter.
    pub(super) fn diagnostic_filter(&self) -> Option<&DiagnosticFilter> {
        self.diagnostic_filter.as_ref()
    }

    /// Returns the audit policy.
    pub(super) fn audit_policy(&self) -> Option<&AuditPolicy> {
        self.audit_policy.as_ref()
    }
}

fn diagnostic_payload(existing: Option<&Value>, filter: &DiagnosticFilter) -> Value {
    let mut payload = extension_object(existing);
    payload.insert("filter".to_string(), filter.to_value());
    Value::Object(payload)
}

fn audit_payload(existing: Option<&Value>, policy: &AuditPolicy) -> Value {
    let mut payload = extension_object(existing);
    payload.insert("policy".to_string(), policy.to_value());
    Value::Object(payload)
}

fn experimental_effect_payload(existing: Option<&Value>) -> Value {
    let mut payload = extension_object(existing);
    payload.insert("experimental_effects".to_string(), json!(true));
    Value::Object(payload)
}

fn config_compat_payload(
    existing: Option<&Value>,
    resolved_compat: &ResolvedConfigCompatibility,
) -> Value {
    let mut payload = extension_object(existing);
    if let Ok(value) = serde_json::to_value(&resolved_compat.compatibility) {
        payload.insert("compatibility".to_string(), value);
    }
    payload.insert(
        "compatibility_source".to_string(),
        json!(resolved_compat.source.as_str()),
    );
    payload.insert(
        "compatibility_sources".into(),
        json!(resolved_compat.sources),
    );
    payload.insert(
        "features".into(),
        json!(resolved_compat.compatibility.feature_guard),
    );
    if let Some(label) = &resolved_compat.profile_label {
        payload.insert("compatibility_profile".to_string(), json!(label));
    }
    Value::Object(payload)
}

fn extension_object(existing: Option<&Value>) -> Map<String, Value> {
    existing
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

fn apply_lsp_parser_switches(config: &mut RunConfig, overrides: &LspConfigOverrides) {
    if let Some(require_eof) = overrides.require_eof {
        config.require_eof = require_eof;
    }
    if let Some(packrat) = overrides.packrat {
        config.packrat = packrat;
    }
    if let Some(left_recursion) = overrides.left_recursion {
        config.left_recursion = left_recursion;
    }
}

fn apply_lsp_diagnostic_switches(
    config: &mut RunConfig,
    overrides: &LspConfigOverrides,
    flags: &LspOverrideFlags,
) {
    if let Some(trace) = overrides.trace {
        if !flags.trace_overridden {
            config.trace = trace;
        }
    }
    if let Some(merge_warnings) = overrides.merge_warnings {
        if !flags.merge_warnings_overridden {
            config.merge_warnings = merge_warnings;
        }
    }
}
