//! Configuration facade for merging diffs and working with manifests.
//!
//! Wraps `PersistentMap::merge_with_change_set` and provides helpers for sending
//! a [`ChangeSet`](crate::collections::audit_bridge::ChangeSet) to the audit log.
//! Also exposes the `reml.toml` manifest types and compatibility settings.
//!
//! The Wave 1 follow-up renamed this file from `config/mod.rs`.
//! The public module path remains `crate::config`.
//!
//! This is the current public facade for `std.system.config`.
//! It re-exports the public API and owns the runtime config fixtures.
//! Manifest validation, plugin policy and registry metadata helpers, and native
//! exports have separate implementations.
pub mod collection_diff;
pub mod compat;
#[path = "manifest_bridge.rs"]
pub mod manifest;
#[cfg(feature = "experimental_migration")]
pub mod migration;
pub mod plugin_install_cache;
pub(crate) mod plugin_policy;
pub mod plugin_registry;

pub use collection_diff::{ChangeKind, ConfigChange, SchemaDiff, SchemaDiffMetadata};
pub use compat::{
    compatibility_profile, compatibility_profile_for_stage, compatibility_violation_diagnostic,
    invalid_compatibility_option, resolve_compat, validate_compatibility_features,
    CommentPair, CompatibilityDiagnosticBuilder, CompatibilityLayer,
    CompatibilityProfile, CompatibilityProfileError, CompatibilityViolationKind,
    ConfigCompatibility, ConfigCompatibilityOverrides, ConfigCompatibilitySource,
    ConfigCompatibilitySources, ConfigFormat, ConfigSource,
    ConfigTriviaProfile, DuplicateKeyPolicy, KeyPolicy, NumberCompatibility, ResolveCompatOptions,
    ResolvedConfigCompatibility, TrailingCommaMode, CONFIG_COMPAT_DUPLICATE_KEY_CODE,
    CONFIG_COMPAT_NUMBER_CODE, CONFIG_COMPAT_TRAILING_COMMA_CODE, CONFIG_COMPAT_UNQUOTED_KEY_CODE,
};
pub use manifest::{
    decode_manifest, declared_effects, ensure_schema_version_compatibility, iter_dsl, load_manifest,
    prepare_manifest, update_dsl_signature, validate_manifest, validate_manifest_capabilities,
    validate_manifest_sources,
    CapabilityId, ConfigCompatibilityEntry, ConfigRoot,
    Contact, DependencySpec, DslEntry, DslExportRef, DslExportSignature, DslSignatureStageBounds,
    Manifest, ManifestBuilder, ManifestCapabilities, ManifestCapabilityError, ManifestLoader,
    ManifestParseError, NativeFfiSection, OptimizeLevel, PackageName, PluginMetadataSection,
    PluginRuntimeArtifactEntry, ProjectKind, ProjectSection, ProjectStage, RegistrySection,
    RunCapabilityEntry, RunSection, RunTargetSection, SemanticVersion, TargetTriple, ValidatedManifest,
};
#[cfg(feature = "experimental_migration")]
pub use migration::{
    backup_before_migration, estimate_migration_cost, rollback_migration, validate_migration,
    BackupHandle, MigrationCost, MigrationDuration, MigrationError, MigrationPlan,
    MigrationRiskLevel, MigrationStep, ReorganizationStrategy, TypeConversionPlan, ValidationError,
    MIGRATION_EFFECT_TAG,
};
pub use plugin_install_cache::{
    default_plugin_install_cache_path, find_plugin_install_project_root,
    load_plugin_bootstrap_contracts_for_current_project, load_plugin_bootstrap_contracts_for_source,
    load_plugin_bootstrap_payloads_for_current_project, load_plugin_install_cache,
    plugin_install_cache_path_for_project_root, record_plugin_install_entries_for_current_project,
    save_plugin_install_cache_atomic, PluginInstallCache, PluginInstallCacheCapability,
    PluginInstallCacheEntry, PluginInstallCacheError, PLUGIN_INSTALL_CACHE_RELATIVE_PATH,
    PLUGIN_INSTALL_CACHE_SCHEMA_VERSION,
};
pub use plugin_policy::{
    default_plugin_policy_for_stage, is_prod_permissive_combination,
    parse_plugin_policy_mode_value, parse_plugin_policy_stage_value,
    resolve_plugin_policy_from_env, resolve_plugin_policy_precedence, PluginPolicyMode,
    PluginPolicyResolutionInput, PluginPolicySource, PluginPolicyStage, ResolvedPluginPolicy,
    REML_PLUGIN_POLICY_ENV, REML_PLUGIN_STAGE_ENV,
};
pub use plugin_registry::{
    parse_registry_plugin_metadata_json, parse_registry_plugin_metadata_value,
    RegistryPluginMetadataError,
};

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::collections::{
    audit_bridge::{AuditBridgeError, ChangeSet},
    persistent::btree::PersistentMap,
};
use crate::data::{ChangeEntry, ChangeSet as DataChangeSet};

/// Canonical valid payload for the `std.system.config.parse_yaml_stream` gate.
///
/// Fixture shape exchanged by the current runtime `parse_yaml_stream` and `load`
/// bridge. The canonical public Reml schema is separate.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ConfigLoadFixture {
    pub service: ConfigLoadService,
    #[serde(default)]
    pub schema: ConfigLoadSchemaHints,
}

/// Service shape required by the `config_load` gate.
///
/// Minimal payload shared by the representative fixture and runtime oracle.
/// The public `AppConfig` model is defined separately.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ConfigLoadService {
    pub port: i64,
    pub name: String,
    pub host: String,
    pub enabled: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub timeout_seconds: Option<f64>,
    #[serde(default)]
    pub notes: Option<String>,
}

/// Schema-aware hints required by the `config_load` gate.
///
/// Holds the subset of schema information the runtime bridge carries into diagnostics,
/// comparison, and diff application. The public `Schema<T>` contract is separate.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
pub struct ConfigLoadSchemaHints {
    pub manifest_path: Option<String>,
    pub compatibility: Option<String>,
    #[serde(default)]
    pub feature_guard: Vec<String>,
    #[serde(default)]
    pub diff: Vec<String>,
}

/// Extended payload in `Diagnostic.extensions["config"]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigLoadDiagnosticPayload {
    pub message: String,
    pub code: String,
    pub reason: String,
    pub source: String,
    pub key_path: Vec<String>,
    pub snapshot_line: i64,
    pub snapshot_column: i64,
    pub snapshot_fragment: String,
    pub manifest_path: Option<String>,
    pub compatibility: Option<String>,
    pub feature_guard: Vec<String>,
    pub diff: Vec<String>,
}

fn config_snapshot_fragment(body: &str, line: usize) -> String {
    body.lines()
        .nth(line.saturating_sub(1))
        .map(|value| value.trim_end().to_string())
        .unwrap_or_default()
}

fn config_key_path_from_fragment(fragment: &str) -> Vec<String> {
    let head = fragment
        .split(':')
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("service");
    vec![head.to_string()]
}

fn config_decode_invalid_payload(
    path: &Path,
    body: &str,
    line: usize,
    column: usize,
) -> ConfigLoadDiagnosticPayload {
    let fragment = config_snapshot_fragment(body, line);
    ConfigLoadDiagnosticPayload {
        message: "config.decode.invalid".into(),
        code: "config.decode.invalid".into(),
        reason: "decode.invalid".into(),
        source: "file".into(),
        key_path: config_key_path_from_fragment(&fragment),
        snapshot_line: line as i64,
        snapshot_column: column as i64,
        snapshot_fragment: fragment,
        manifest_path: Some(path.display().to_string()),
        compatibility: Some("yaml-stream-current".into()),
        feature_guard: vec!["config.parse.yaml-stream".into()],
        diff: Vec::new(),
    }
}

/// Reads the `std-system-config-load` YAML fixture and normalizes it to the gate payload.
#[expect(
    clippy::result_large_err,
    reason = "config APIs return the complete structured diagnostic contract by value"
)]
pub fn parse_yaml_stream_fixture(
    path: &Path,
) -> Result<ConfigLoadFixture, ConfigLoadDiagnosticPayload> {
    let body = fs::read_to_string(path).map_err(|_| ConfigLoadDiagnosticPayload {
        message: "config.decode.invalid".into(),
        code: "config.decode.invalid".into(),
        reason: "decode.invalid".into(),
        source: "file".into(),
        key_path: vec!["service".into()],
        snapshot_line: 1,
        snapshot_column: 1,
        snapshot_fragment: String::new(),
        manifest_path: Some(path.display().to_string()),
        compatibility: Some("yaml-stream-current".into()),
        feature_guard: vec!["config.parse.yaml-stream".into()],
        diff: Vec::new(),
    })?;
    serde_yaml::from_str::<ConfigLoadFixture>(&body).map_err(|error| {
        let (line, column) = if let Some(location) = error.location() {
            (location.line(), location.column())
        } else {
            (1, 1)
        };
        config_decode_invalid_payload(path, &body, line, column)
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "all fields map one-to-one to the stable config diagnostic envelope"
)]
fn config_runtime_diagnostic(
    code: &str,
    reason: &str,
    source: &str,
    key_path: Vec<String>,
    manifest_path: Option<String>,
    compatibility: Option<String>,
    feature_guard: Vec<String>,
    diff: Vec<String>,
) -> ConfigLoadDiagnosticPayload {
    ConfigLoadDiagnosticPayload {
        message: code.into(),
        code: code.into(),
        reason: reason.into(),
        source: source.into(),
        key_path,
        snapshot_line: 1,
        snapshot_column: 1,
        snapshot_fragment: String::new(),
        manifest_path,
        compatibility,
        feature_guard,
        diff,
    }
}

/// Loads the payload supported by the `std.system.config.load` gate.
#[expect(
    clippy::result_large_err,
    reason = "config APIs return the complete structured diagnostic contract by value"
)]
pub fn load_runtime_config_fixture(
    path: &Path,
) -> Result<ConfigLoadFixture, ConfigLoadDiagnosticPayload> {
    parse_yaml_stream_fixture(path)
}

/// Validates the payload supported by the `std.system.config.validate` gate.
#[expect(
    clippy::result_large_err,
    reason = "config APIs return the complete structured diagnostic contract by value"
)]
pub fn validate_runtime_config_fixture(
    value: &ConfigLoadFixture,
) -> Result<(), ConfigLoadDiagnosticPayload> {
    if value.service.name.trim().is_empty() {
        return Err(config_runtime_diagnostic(
            "config.validate.invalid",
            "validate.invalid",
            "runtime",
            vec!["service".into(), "name".into()],
            value.schema.manifest_path.clone(),
            value.schema.compatibility.clone(),
            value.schema.feature_guard.clone(),
            value.schema.diff.clone(),
        ));
    }
    if value.service.port <= 0 {
        return Err(config_runtime_diagnostic(
            "config.validate.invalid",
            "validate.invalid",
            "runtime",
            vec!["service".into(), "port".into()],
            value.schema.manifest_path.clone(),
            value.schema.compatibility.clone(),
            value.schema.feature_guard.clone(),
            value.schema.diff.clone(),
        ));
    }
    Ok(())
}

fn config_value_diff_entries(old: &ConfigLoadFixture, new: &ConfigLoadFixture) -> Vec<ChangeEntry> {
    let mut entries = Vec::new();

    if old.service.port != new.service.port {
        entries.push(ChangeEntry::updated(
            vec!["service".into(), "port".into()],
            json!(old.service.port),
            json!(new.service.port),
        ));
    }
    if old.service.name != new.service.name {
        entries.push(ChangeEntry::updated(
            vec!["service".into(), "name".into()],
            json!(old.service.name),
            json!(new.service.name),
        ));
    }
    if old.service.host != new.service.host {
        entries.push(ChangeEntry::updated(
            vec!["service".into(), "host".into()],
            json!(old.service.host),
            json!(new.service.host),
        ));
    }
    if old.service.enabled != new.service.enabled {
        entries.push(ChangeEntry::updated(
            vec!["service".into(), "enabled".into()],
            json!(old.service.enabled),
            json!(new.service.enabled),
        ));
    }
    if old.service.tags != new.service.tags {
        entries.push(ChangeEntry::updated(
            vec!["service".into(), "tags".into()],
            json!(old.service.tags),
            json!(new.service.tags),
        ));
    }
    if old.service.timeout_seconds != new.service.timeout_seconds {
        entries.push(ChangeEntry::updated(
            vec!["service".into(), "timeout_seconds".into()],
            json!(old.service.timeout_seconds),
            json!(new.service.timeout_seconds),
        ));
    }
    if old.service.notes != new.service.notes {
        entries.push(ChangeEntry::updated(
            vec!["service".into(), "notes".into()],
            json!(old.service.notes),
            json!(new.service.notes),
        ));
    }
    if old.schema.manifest_path != new.schema.manifest_path {
        entries.push(ChangeEntry::updated(
            vec!["schema".into(), "manifest_path".into()],
            json!(old.schema.manifest_path),
            json!(new.schema.manifest_path),
        ));
    }
    if old.schema.compatibility != new.schema.compatibility {
        entries.push(ChangeEntry::updated(
            vec!["schema".into(), "compatibility".into()],
            json!(old.schema.compatibility),
            json!(new.schema.compatibility),
        ));
    }
    if old.schema.feature_guard != new.schema.feature_guard {
        entries.push(ChangeEntry::updated(
            vec!["schema".into(), "feature_guard".into()],
            json!(old.schema.feature_guard),
            json!(new.schema.feature_guard),
        ));
    }
    if old.schema.diff != new.schema.diff {
        entries.push(ChangeEntry::updated(
            vec!["schema".into(), "diff".into()],
            json!(old.schema.diff),
            json!(new.schema.diff),
        ));
    }

    entries
}

/// Computes a diff within the subset supported by the `std.system.config.compare` gate.
pub fn compare_runtime_config_fixture(
    old: &ConfigLoadFixture,
    new: &ConfigLoadFixture,
) -> Result<(), DataChangeSet> {
    let entries = config_value_diff_entries(old, new);
    if entries.is_empty() {
        Ok(())
    } else {
        Err(DataChangeSet::from_entries(entries))
    }
}

fn config_diff_path(path: &[String]) -> String {
    path.join(".")
}

fn json_value_as_string_list(value: &Value) -> Option<Vec<String>> {
    value.as_array().map(|values| {
        values
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    })
}

/// Applies a diff within the subset supported by the `std.system.config.apply_diff` gate.
#[expect(
    clippy::result_large_err,
    reason = "config APIs return the complete structured diagnostic contract by value"
)]
pub fn apply_runtime_config_diff(
    value: &ConfigLoadFixture,
    diff: &DataChangeSet,
) -> Result<ConfigLoadFixture, ConfigLoadDiagnosticPayload> {
    let mut updated = value.clone();

    for entry in &diff.entries {
        let current = entry.current.as_ref().ok_or_else(|| {
            config_runtime_diagnostic(
                "config.apply_diff.invalid",
                "apply_diff.invalid",
                "diff",
                entry.path.clone(),
                updated.schema.manifest_path.clone(),
                updated.schema.compatibility.clone(),
                updated.schema.feature_guard.clone(),
                vec![config_diff_path(&entry.path)],
            )
        })?;

        match entry.path.as_slice() {
            [section, field] if section == "service" && field == "port" => {
                updated.service.port = current.as_i64().ok_or_else(|| {
                    config_runtime_diagnostic(
                        "config.apply_diff.invalid",
                        "apply_diff.invalid",
                        "diff",
                        entry.path.clone(),
                        updated.schema.manifest_path.clone(),
                        updated.schema.compatibility.clone(),
                        updated.schema.feature_guard.clone(),
                        vec![config_diff_path(&entry.path)],
                    )
                })?;
            }
            [section, field] if section == "service" && field == "name" => {
                updated.service.name = current.as_str().map(str::to_owned).ok_or_else(|| {
                    config_runtime_diagnostic(
                        "config.apply_diff.invalid",
                        "apply_diff.invalid",
                        "diff",
                        entry.path.clone(),
                        updated.schema.manifest_path.clone(),
                        updated.schema.compatibility.clone(),
                        updated.schema.feature_guard.clone(),
                        vec![config_diff_path(&entry.path)],
                    )
                })?;
            }
            [section, field] if section == "service" && field == "host" => {
                updated.service.host = current.as_str().map(str::to_owned).ok_or_else(|| {
                    config_runtime_diagnostic(
                        "config.apply_diff.invalid",
                        "apply_diff.invalid",
                        "diff",
                        entry.path.clone(),
                        updated.schema.manifest_path.clone(),
                        updated.schema.compatibility.clone(),
                        updated.schema.feature_guard.clone(),
                        vec![config_diff_path(&entry.path)],
                    )
                })?;
            }
            [section, field] if section == "service" && field == "enabled" => {
                updated.service.enabled = current.as_bool().ok_or_else(|| {
                    config_runtime_diagnostic(
                        "config.apply_diff.invalid",
                        "apply_diff.invalid",
                        "diff",
                        entry.path.clone(),
                        updated.schema.manifest_path.clone(),
                        updated.schema.compatibility.clone(),
                        updated.schema.feature_guard.clone(),
                        vec![config_diff_path(&entry.path)],
                    )
                })?;
            }
            [section, field] if section == "service" && field == "tags" => {
                updated.service.tags = json_value_as_string_list(current).ok_or_else(|| {
                    config_runtime_diagnostic(
                        "config.apply_diff.invalid",
                        "apply_diff.invalid",
                        "diff",
                        entry.path.clone(),
                        updated.schema.manifest_path.clone(),
                        updated.schema.compatibility.clone(),
                        updated.schema.feature_guard.clone(),
                        vec![config_diff_path(&entry.path)],
                    )
                })?;
            }
            [section, field] if section == "service" && field == "timeout_seconds" => {
                updated.service.timeout_seconds = if current.is_null() {
                    None
                } else {
                    Some(current.as_f64().ok_or_else(|| {
                        config_runtime_diagnostic(
                            "config.apply_diff.invalid",
                            "apply_diff.invalid",
                            "diff",
                            entry.path.clone(),
                            updated.schema.manifest_path.clone(),
                            updated.schema.compatibility.clone(),
                            updated.schema.feature_guard.clone(),
                            vec![config_diff_path(&entry.path)],
                        )
                    })?)
                };
            }
            [section, field] if section == "service" && field == "notes" => {
                updated.service.notes = if current.is_null() {
                    None
                } else {
                    Some(current.as_str().map(str::to_owned).ok_or_else(|| {
                        config_runtime_diagnostic(
                            "config.apply_diff.invalid",
                            "apply_diff.invalid",
                            "diff",
                            entry.path.clone(),
                            updated.schema.manifest_path.clone(),
                            updated.schema.compatibility.clone(),
                            updated.schema.feature_guard.clone(),
                            vec![config_diff_path(&entry.path)],
                        )
                    })?)
                };
            }
            [section, field] if section == "schema" && field == "manifest_path" => {
                updated.schema.manifest_path = if current.is_null() {
                    None
                } else {
                    Some(current.as_str().map(str::to_owned).ok_or_else(|| {
                        config_runtime_diagnostic(
                            "config.apply_diff.invalid",
                            "apply_diff.invalid",
                            "diff",
                            entry.path.clone(),
                            updated.schema.manifest_path.clone(),
                            updated.schema.compatibility.clone(),
                            updated.schema.feature_guard.clone(),
                            vec![config_diff_path(&entry.path)],
                        )
                    })?)
                };
            }
            [section, field] if section == "schema" && field == "compatibility" => {
                updated.schema.compatibility =
                    Some(current.as_str().map(str::to_owned).ok_or_else(|| {
                        config_runtime_diagnostic(
                            "config.apply_diff.invalid",
                            "apply_diff.invalid",
                            "diff",
                            entry.path.clone(),
                            updated.schema.manifest_path.clone(),
                            updated.schema.compatibility.clone(),
                            updated.schema.feature_guard.clone(),
                            vec![config_diff_path(&entry.path)],
                        )
                    })?);
            }
            [section, field] if section == "schema" && field == "feature_guard" => {
                updated.schema.feature_guard =
                    json_value_as_string_list(current).ok_or_else(|| {
                        config_runtime_diagnostic(
                            "config.apply_diff.invalid",
                            "apply_diff.invalid",
                            "diff",
                            entry.path.clone(),
                            updated.schema.manifest_path.clone(),
                            updated.schema.compatibility.clone(),
                            updated.schema.feature_guard.clone(),
                            vec![config_diff_path(&entry.path)],
                        )
                    })?;
            }
            [section, field] if section == "schema" && field == "diff" => {
                updated.schema.diff = json_value_as_string_list(current).ok_or_else(|| {
                    config_runtime_diagnostic(
                        "config.apply_diff.invalid",
                        "apply_diff.invalid",
                        "diff",
                        entry.path.clone(),
                        updated.schema.manifest_path.clone(),
                        updated.schema.compatibility.clone(),
                        updated.schema.feature_guard.clone(),
                        vec![config_diff_path(&entry.path)],
                    )
                })?;
            }
            _ => {
                return Err(config_runtime_diagnostic(
                    "config.apply_diff.invalid",
                    "apply_diff.invalid",
                    "diff",
                    entry.path.clone(),
                    updated.schema.manifest_path.clone(),
                    updated.schema.compatibility.clone(),
                    updated.schema.feature_guard.clone(),
                    vec![config_diff_path(&entry.path)],
                ));
            }
        }
    }

    validate_runtime_config_fixture(&updated)?;
    Ok(updated)
}

/// Sequence counter for avoiding temporary filename collisions.
static CHANGE_SET_SEQ: AtomicU64 = AtomicU64::new(0);

/// Configuration merge result and audit diff.
///
/// # Examples
///
/// ```
/// # use reml_runtime::collections::persistent::btree::PersistentMap;
/// # use reml_runtime::config::merge_maps_with_audit;
/// let base = PersistentMap::new().insert("alpha".to_string(), 1);
/// let delta = PersistentMap::new().insert("alpha".to_string(), 2);
/// let outcome = merge_maps_with_audit(&base, &delta, |_, _left, right| right.clone())
///     .expect("merge");
/// let _ = outcome.merged.len();
/// let _ = outcome.change_set.total();
/// ```
pub struct ConfigMergeOutcome<K, V> {
    /// Map after the merge.
    pub merged: PersistentMap<K, V>,
    /// Diff snapshot for the audit log.
    pub change_set: ChangeSet,
}

impl<K, V> ConfigMergeOutcome<K, V> {
    /// Converts the `ChangeSet` to a JSON value.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::collections::persistent::btree::PersistentMap;
    /// # use reml_runtime::config::merge_maps_with_audit;
    /// let base = PersistentMap::new().insert("alpha".to_string(), 1);
    /// let delta = PersistentMap::new().insert("alpha".to_string(), 2);
    /// let outcome = merge_maps_with_audit(&base, &delta, |_, _left, right| right.clone())
    ///     .expect("merge");
    /// let value = outcome.change_set_json();
    /// assert!(value.is_object());
    /// ```
    pub fn change_set_json(&self) -> Value {
        self.change_set.to_value()
    }

    /// Writes the `ChangeSet` to the given path.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::collections::persistent::btree::PersistentMap;
    /// # use reml_runtime::config::merge_maps_with_audit;
    /// # use std::time::{SystemTime, UNIX_EPOCH};
    /// # use std::fs;
    /// let base = PersistentMap::new().insert("alpha".to_string(), 1);
    /// let delta = PersistentMap::new().insert("alpha".to_string(), 2);
    /// let outcome = merge_maps_with_audit(&base, &delta, |_, _left, right| right.clone())
    ///     .expect("merge");
    /// let mut path = std::env::temp_dir();
    /// let stamp = SystemTime::now()
    ///     .duration_since(UNIX_EPOCH)
    ///     .unwrap()
    ///     .as_millis();
    /// path.push(format!("reml-change-set-doc-{stamp}.json"));
    /// outcome.write_change_set(&path).expect("write");
    /// # let _ = fs::remove_file(&path);
    /// ```
    ///
    /// # Errors
    ///
    /// - If serialization to JSON fails.
    /// - A parent directory could not be created or writing failed.
    pub fn write_change_set(&self, path: impl AsRef<Path>) -> io::Result<()> {
        write_change_set_to_path(&self.change_set, path)
    }
}

/// Wraps `PersistentMap::merge_with_change_set` and packages its output
/// as a result for Config and Data.
///
/// # Examples
///
/// ```
/// # use reml_runtime::collections::persistent::btree::PersistentMap;
/// # use reml_runtime::config::merge_maps_with_audit;
/// let base = PersistentMap::new().insert("alpha".to_string(), 1);
/// let delta = PersistentMap::new().insert("alpha".to_string(), 2);
/// let outcome = merge_maps_with_audit(&base, &delta, |_, _left, right| right.clone())
///     .expect("merge");
/// assert_eq!(outcome.change_set.summary().updated, 1);
/// ```
///
/// # Errors
///
/// - A JSON conversion required to build the `ChangeSet` failed.
///
/// # Notes
///
/// - The `resolver` resolves conflicts between values for the same key.
/// - The returned `ChangeSet` can be serialized to JSON for the audit log.
pub fn merge_maps_with_audit<K, V, F>(
    base: &PersistentMap<K, V>,
    delta: &PersistentMap<K, V>,
    resolver: F,
) -> Result<ConfigMergeOutcome<K, V>, AuditBridgeError>
where
    K: Ord + Clone + Serialize,
    V: Clone + Serialize,
    F: FnMut(&K, &V, &V) -> V,
{
    let (merged, change_set) = base.merge_with_change_set(delta, resolver)?;
    Ok(ConfigMergeOutcome { merged, change_set })
}

/// Saves the `ChangeSet` as JSON.
///
/// # Examples
///
/// ```
/// # use reml_runtime::collections::persistent::btree::PersistentMap;
/// # use reml_runtime::config::{merge_maps_with_audit, write_change_set_to_path};
/// # use std::time::{SystemTime, UNIX_EPOCH};
/// # use std::fs;
/// let base = PersistentMap::new().insert("alpha".to_string(), 1);
/// let delta = PersistentMap::new().insert("alpha".to_string(), 2);
/// let outcome = merge_maps_with_audit(&base, &delta, |_, _left, right| right.clone())
///     .expect("merge");
/// let mut path = std::env::temp_dir();
/// let stamp = SystemTime::now()
///     .duration_since(UNIX_EPOCH)
///     .unwrap()
///     .as_millis();
/// path.push(format!("reml-change-set-doc-{stamp}.json"));
/// write_change_set_to_path(&outcome.change_set, &path).expect("write");
/// # let _ = fs::remove_file(&path);
/// ```
///
/// # Errors
///
/// - If serialization to JSON fails.
/// - A parent directory could not be created or writing failed.
pub fn write_change_set_to_path(change_set: &ChangeSet, path: impl AsRef<Path>) -> io::Result<()> {
    let value = change_set.to_value();
    // replaced to_value?
    let body = serde_json::to_string_pretty(&value).map_err(io::Error::other)?;
    if let Some(parent) = path.as_ref().parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, body)?;
    Ok(())
}

/// Saves the `ChangeSet` in a temporary file and returns its path.
///
/// # Examples
///
/// ```
/// # use reml_runtime::collections::persistent::btree::PersistentMap;
/// # use reml_runtime::config::{merge_maps_with_audit, write_change_set_to_temp_dir};
/// # use std::fs;
/// let base = PersistentMap::new().insert("alpha".to_string(), 1);
/// let delta = PersistentMap::new().insert("alpha".to_string(), 2);
/// let outcome = merge_maps_with_audit(&base, &delta, |_, _left, right| right.clone())
///     .expect("merge");
/// let path = write_change_set_to_temp_dir(&outcome.change_set).expect("write");
/// # let _ = fs::remove_file(&path);
/// ```
///
/// # Errors
///
/// - If serialization to JSON fails.
/// - Writing to the temporary directory failed.
///
/// # Notes
///
/// - The filename includes a timestamp and a sequence number.
pub fn write_change_set_to_temp_dir(change_set: &ChangeSet) -> io::Result<PathBuf> {
    let mut path = std::env::temp_dir();
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let seq = CHANGE_SET_SEQ.fetch_add(1, Ordering::Relaxed);
    let process = std::process::id();
    path.push(format!(
        "reml-config-change-set-{timestamp}-{process}-{seq}.json"
    ));
    write_change_set_to_path(change_set, &path)?;
    Ok(path)
}

/// Writes the `ChangeSet` to a temporary file and sets an environment variable for the CLI to read it.
///
/// Dropping the returned `CollectionsChangeSetEnv` clears `REML_COLLECTIONS_CHANGE_SET_PATH`
/// and attempts to delete the temporary file. Keep the handle alive while the CLI
/// runs and drop it afterward to clean up.
///
/// # Examples
///
/// ```
/// # use reml_runtime::collections::persistent::btree::PersistentMap;
/// # use reml_runtime::config::{merge_maps_with_audit, set_collections_change_set_env};
/// let base = PersistentMap::new().insert("alpha".to_string(), 1);
/// let delta = PersistentMap::new().insert("alpha".to_string(), 2);
/// let outcome = merge_maps_with_audit(&base, &delta, |_, _left, right| right.clone())
///     .expect("merge");
/// let env_key = "REML_COLLECTIONS_CHANGE_SET_PATH";
/// let guard = set_collections_change_set_env(&outcome.change_set).expect("set env");
/// let env_value = std::env::var(env_key).expect("env set");
/// assert_eq!(env_value, guard.path().display().to_string());
/// drop(guard);
/// assert!(std::env::var(env_key).is_err());
/// ```
///
/// # Errors
///
/// - Writing the temporary file failed.
///
/// # Notes
///
/// - The environment variable affects the entire process, so concurrent uses require mutual exclusion.
pub fn set_collections_change_set_env(
    change_set: &ChangeSet,
) -> io::Result<CollectionsChangeSetEnv> {
    CollectionsChangeSetEnv::new(change_set)
}

/// Handle that manages `REML_COLLECTIONS_CHANGE_SET_PATH`.
///
/// Its `Drop` clears the environment variable and tries to delete the temporary file.
///
/// # Examples
///
/// ```
/// # use reml_runtime::collections::persistent::btree::PersistentMap;
/// # use reml_runtime::config::{merge_maps_with_audit, set_collections_change_set_env};
/// let base = PersistentMap::new().insert("alpha".to_string(), 1);
/// let delta = PersistentMap::new().insert("alpha".to_string(), 2);
/// let outcome = merge_maps_with_audit(&base, &delta, |_, _left, right| right.clone())
///     .expect("merge");
/// let guard = set_collections_change_set_env(&outcome.change_set).expect("set env");
/// drop(guard);
/// ```
pub struct CollectionsChangeSetEnv {
    /// Path of the JSON file created by this handle.
    path: PathBuf,
}

impl CollectionsChangeSetEnv {
    /// Writes the `ChangeSet` to a temporary file and sets the environment variable.
    fn new(change_set: &ChangeSet) -> io::Result<Self> {
        let path = write_change_set_to_temp_dir(change_set)?;
        let path_str = path.display().to_string();
        std::env::set_var("REML_COLLECTIONS_CHANGE_SET_PATH", &path_str);
        Ok(Self { path })
    }

    /// Returns the path of the written JSON file.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::collections::persistent::btree::PersistentMap;
    /// # use reml_runtime::config::{merge_maps_with_audit, set_collections_change_set_env};
    /// let base = PersistentMap::new().insert("alpha".to_string(), 1);
    /// let delta = PersistentMap::new().insert("alpha".to_string(), 2);
    /// let outcome = merge_maps_with_audit(&base, &delta, |_, _left, right| right.clone())
    ///     .expect("merge");
    /// let guard = set_collections_change_set_env(&outcome.change_set).expect("set env");
    /// let _ = guard.path();
    /// drop(guard);
    /// ```
    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    /// Extracts the generated path without running `Drop`.
    ///
    /// `REML_COLLECTIONS_CHANGE_SET_PATH` remains set after this call.
    /// The caller can clear it and delete the file when needed.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::collections::persistent::btree::PersistentMap;
    /// # use reml_runtime::config::{merge_maps_with_audit, set_collections_change_set_env};
    /// # use std::fs;
    /// let base = PersistentMap::new().insert("alpha".to_string(), 1);
    /// let delta = PersistentMap::new().insert("alpha".to_string(), 2);
    /// let outcome = merge_maps_with_audit(&base, &delta, |_, _left, right| right.clone())
    ///     .expect("merge");
    /// let guard = set_collections_change_set_env(&outcome.change_set).expect("set env");
    /// let path = guard.into_path();
    /// std::env::remove_var("REML_COLLECTIONS_CHANGE_SET_PATH");
    /// # let _ = fs::remove_file(&path);
    /// ```
    pub fn into_path(self) -> PathBuf {
        let path = self.path.clone();
        std::mem::forget(self);
        path
    }
}

impl Drop for CollectionsChangeSetEnv {
    fn drop(&mut self) {
        std::env::remove_var("REML_COLLECTIONS_CHANGE_SET_PATH");
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_map() -> PersistentMap<String, i32> {
        let mut map = PersistentMap::new();
        map = map.insert("alpha".into(), 1);
        map = map.insert("beta".into(), 2);
        map
    }

    #[test]
    fn merge_with_audit_records_changes() {
        let base = sample_map();
        let mut delta = PersistentMap::new();
        delta = delta.insert("beta".into(), 3);
        delta = delta.insert("gamma".into(), 4);
        let outcome =
            merge_maps_with_audit(&base, &delta, |_, _left, right| *right).expect("merge");
        let summary = outcome.change_set.summary();
        assert_eq!(summary.added, 1);
        assert_eq!(summary.updated, 1);
        assert_eq!(summary.removed, 0);
        assert_eq!(outcome.merged.len(), 3);
    }

    #[test]
    fn change_set_is_written_to_disk() {
        let base = sample_map();
        let mut delta = PersistentMap::new();
        delta = delta.insert("beta".into(), 5);
        let outcome = merge_maps_with_audit(&base, &delta, |_, _, right| *right).expect("merge");
        let path = write_change_set_to_temp_dir(&outcome.change_set).expect("write");
        let body = fs::read_to_string(&path).expect("read change_set");
        assert!(
            body.contains("collections.diff.map"),
            "expected JSON to include diff metadata: {body}"
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn collections_change_set_env_sets_variable() {
        let base = sample_map();
        let mut delta = PersistentMap::new();
        delta = delta.insert("gamma".into(), 7);
        let outcome =
            merge_maps_with_audit(&base, &delta, |_, _left, right| *right).expect("merge");
        let env_key = "REML_COLLECTIONS_CHANGE_SET_PATH";
        let guard = set_collections_change_set_env(&outcome.change_set).expect("set env");
        let env_value = std::env::var(env_key).expect("env set");
        assert_eq!(env_value, guard.path().display().to_string());
        drop(guard);
        assert!(std::env::var(env_key).is_err());
    }
}
