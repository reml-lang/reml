//! Project-local plugin install cache.
//!
//! プロジェクトの通常導入と開発用バンドルの有効化を記録し、MIRへ渡す。

use super::plugin_policy::{resolve_plugin_policy_from_env, PluginPolicyStage};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use reml_mir::{
    MirPluginBootstrap, MirPluginCapability, MirPluginRuntimeArtifact,
    MIR_PLUGIN_BOOTSTRAP_SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

/// Plugin installation cache schema version.
pub const PLUGIN_INSTALL_CACHE_SCHEMA_VERSION: &str = "reml.plugin.install-cache/2";
const LEGACY_PLUGIN_INSTALL_CACHE_SCHEMA_VERSION: &str = "reml.plugin.install-cache/1";

/// Path to the installation cache relative to the project root.
pub const PLUGIN_INSTALL_CACHE_RELATIVE_PATH: &str = ".reml/plugins/installed.json";
const PLUGIN_DEVELOPMENT_CACHE_RELATIVE_PATH: &str = ".reml/plugins/development.json";

/// Failure during an installation cache operation.
#[derive(Debug, Error)]
pub enum PluginInstallCacheError {
    /// I/O error.
    #[error("plugin install cache io error: {0}")]
    Io(#[from] io::Error),
    /// JSON error.
    #[error("plugin install cache json error: {0}")]
    Json(#[from] serde_json::Error),
    /// Schema mismatch.
    #[error("plugin install cache schema mismatch: {0}")]
    InvalidSchema(String),
    /// The bundle could not be loaded.
    #[error("plugin install cache bundle error: {0}")]
    Bundle(String),
    /// The manifest could not be loaded.
    #[error("plugin install cache manifest error: {0}")]
    Manifest(String),
}

/// Top-level plugin installation cache.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginInstallCache {
    /// Schema version.
    pub schema_version: String,
    /// Installed plugins.
    #[serde(default)]
    pub plugins: Vec<PluginInstallCacheEntry>,
    /// Creation time.
    pub created_at: String,
    /// Last update time.
    pub updated_at: String,
}

/// One plugin entry in the installation cache.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginInstallCacheEntry {
    pub plugin_id: String,
    pub plugin_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_hash: Option<String>,
    pub install_route: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<String>,
    pub manifest_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_manifest_path: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<PluginInstallCacheCapability>,
    #[serde(default)]
    pub runtime_artifacts: Vec<Value>,
    #[serde(default)]
    pub entrypoints: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abi_version: Option<String>,
    pub policy_stage: String,
    pub policy_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integrity_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_status: Option<String>,
}

/// One capability entry in the installation cache.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInstallCacheCapability {
    pub id: String,
    pub stage: String,
    #[serde(default)]
    pub declared_effects: Vec<String>,
}

impl PluginInstallCache {
    /// Creates an empty cache.
    pub fn empty(now: String) -> Self {
        Self {
            schema_version: PLUGIN_INSTALL_CACHE_SCHEMA_VERSION.to_string(),
            plugins: Vec::new(),
            created_at: now.clone(),
            updated_at: now,
        }
    }

    /// Validates the schema and minimum contract.
    pub fn validate(&self) -> Result<(), PluginInstallCacheError> {
        if self.schema_version != PLUGIN_INSTALL_CACHE_SCHEMA_VERSION {
            return Err(PluginInstallCacheError::InvalidSchema(format!(
                "expected {PLUGIN_INSTALL_CACHE_SCHEMA_VERSION}, got {}",
                self.schema_version
            )));
        }
        for plugin in &self.plugins {
            if plugin.plugin_id.trim().is_empty() {
                return Err(PluginInstallCacheError::InvalidSchema(
                    "plugins[].plugin_id is empty".to_string(),
                ));
            }
            if plugin.manifest_path.trim().is_empty() {
                return Err(PluginInstallCacheError::InvalidSchema(format!(
                    "plugin {} manifest_path is empty",
                    plugin.plugin_id
                )));
            }
            if plugin.capabilities.is_empty() {
                return Err(PluginInstallCacheError::InvalidSchema(format!(
                    "plugin {} has no capabilities",
                    plugin.plugin_id
                )));
            }
            if !plugin.entrypoints.is_empty() {
                let (kind, artifact_abi) = match plugin.abi_version.as_deref() {
                    Some("reml.bytes.v1") => ("wasm", None),
                    Some(reml_contracts::native_plugin::ABI_VERSION) => {
                        if plugin
                            .bundle_manifest_path
                            .as_deref()
                            .is_none_or(str::is_empty)
                        {
                            return Err(PluginInstallCacheError::InvalidSchema(format!(
                                "plugin {} native entrypoints require a signed bundle path",
                                plugin.plugin_id
                            )));
                        }
                        ("native", plugin.abi_version.as_deref())
                    }
                    _ => {
                        return Err(PluginInstallCacheError::InvalidSchema(format!(
                            "plugin {} entrypoints require a supported abi_version",
                            plugin.plugin_id
                        )));
                    }
                };
                let mut entrypoints = std::collections::BTreeSet::new();
                if plugin.entrypoints.iter().any(|entrypoint| {
                    entrypoint.trim().is_empty() || !entrypoints.insert(entrypoint)
                }) {
                    return Err(PluginInstallCacheError::InvalidSchema(format!(
                        "plugin {} entrypoints contain empty or duplicate values",
                        plugin.plugin_id
                    )));
                }
                if !plugin.runtime_artifacts.iter().any(|artifact| {
                    artifact.get("kind").and_then(Value::as_str) == Some(kind)
                        && artifact.get("digest").and_then(Value::as_str).is_some()
                        && artifact_abi.is_none_or(|abi| {
                            artifact.get("abi_version").and_then(Value::as_str) == Some(abi)
                        })
                }) {
                    return Err(PluginInstallCacheError::InvalidSchema(format!(
                        "plugin {} public entrypoints require a digested {kind} artifact",
                        plugin.plugin_id
                    )));
                }
            }
        }
        Ok(())
    }

    /// Returns the minimum payload for MIR `plugin_bootstrap[]`.
    pub fn bootstrap_payloads(&self) -> Result<Vec<Value>, PluginInstallCacheError> {
        self.validate()?;
        Ok(self
            .plugins
            .iter()
            .map(|plugin| {
                json!({
                    "schema_version": PLUGIN_INSTALL_CACHE_SCHEMA_VERSION,
                    "plugin_id": plugin.plugin_id,
                    "plugin_version": plugin.plugin_version,
                    "bundle_hash": plugin.bundle_hash,
                    "manifest_path": plugin.manifest_path,
                    "bundle_manifest_path": plugin.bundle_manifest_path,
                    "capabilities": plugin.capabilities,
                    "entrypoints": plugin.entrypoints,
                    "abi_version": plugin.abi_version,
                    "runtime_artifacts": plugin.runtime_artifacts,
                    "integrity_status": plugin.integrity_status,
                    "signature_status": plugin.signature_status,
                    "policy_mode": plugin.policy_mode,
                })
            })
            .collect())
    }

    /// Returns a typed bootstrap contract for the MIR writer.
    pub fn bootstrap_contracts(&self) -> Result<Vec<MirPluginBootstrap>, PluginInstallCacheError> {
        self.validate()?;
        self.plugins
            .iter()
            .map(|plugin| {
                let runtime_artifacts = plugin
                    .runtime_artifacts
                    .iter()
                    .map(|artifact| {
                        let kind = required_artifact_text(artifact, "kind", &plugin.plugin_id)?;
                        let target = required_artifact_text(artifact, "target", &plugin.plugin_id)?;
                        let path_or_uri =
                            required_artifact_text(artifact, "path_or_uri", &plugin.plugin_id)?;
                        Ok(MirPluginRuntimeArtifact {
                            kind,
                            target,
                            path_or_uri,
                            abi_version: artifact
                                .get("abi_version")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                            digest: artifact
                                .get("digest")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                            capability_profile: artifact
                                .get("capability_profile")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                        })
                    })
                    .collect::<Result<Vec<_>, PluginInstallCacheError>>()?;
                Ok(MirPluginBootstrap {
                    schema_version: MIR_PLUGIN_BOOTSTRAP_SCHEMA_VERSION.to_string(),
                    plugin_id: plugin.plugin_id.clone(),
                    plugin_version: plugin.plugin_version.clone(),
                    bundle_hash: plugin.bundle_hash.clone(),
                    manifest_path: plugin.manifest_path.clone(),
                    bundle_manifest_path: plugin.bundle_manifest_path.clone(),
                    capabilities: plugin
                        .capabilities
                        .iter()
                        .map(|capability| MirPluginCapability {
                            id: capability.id.clone(),
                            stage: capability.stage.clone(),
                            declared_effects: capability.declared_effects.clone(),
                        })
                        .collect(),
                    entrypoints: plugin.entrypoints.clone(),
                    abi_version: plugin.abi_version.clone(),
                    runtime_artifacts,
                    integrity_status: plugin.integrity_status.clone(),
                    signature_status: plugin.signature_status.clone(),
                    policy_mode: Some(plugin.policy_mode.clone()),
                })
            })
            .collect()
    }

    fn upsert(&mut self, entry: PluginInstallCacheEntry, now: String) {
        if let Some(existing) = self
            .plugins
            .iter_mut()
            .find(|plugin| plugin.plugin_id == entry.plugin_id)
        {
            *existing = entry;
        } else {
            self.plugins.push(entry);
        }
        self.plugins
            .sort_by(|left, right| left.plugin_id.cmp(&right.plugin_id));
        self.updated_at = now;
    }
}

fn required_artifact_text(
    artifact: &Value,
    field: &str,
    plugin_id: &str,
) -> Result<String, PluginInstallCacheError> {
    artifact
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            PluginInstallCacheError::InvalidSchema(format!(
                "plugin {plugin_id} runtime_artifacts[].{field} is missing"
            ))
        })
}

/// Finds the project root for the installation cache.
pub fn find_plugin_install_project_root(start: impl AsRef<Path>) -> PathBuf {
    let start = start.as_ref();
    let start = if start.is_file() {
        start.parent().unwrap_or(start)
    } else {
        start
    };
    let mut current = start.to_path_buf();
    loop {
        if current.join("reml.toml").is_file() {
            return current;
        }
        if !current.pop() {
            break;
        }
    }
    start.to_path_buf()
}

/// Returns the cache path for a project root.
pub fn plugin_install_cache_path_for_project_root(root: impl AsRef<Path>) -> PathBuf {
    root.as_ref().join(PLUGIN_INSTALL_CACHE_RELATIVE_PATH)
}

/// Returns the cache path for the current working directory.
pub fn default_plugin_install_cache_path() -> Result<PathBuf, PluginInstallCacheError> {
    let cwd = std::env::current_dir()?;
    let root = find_plugin_install_project_root(cwd);
    Ok(plugin_install_cache_path_for_project_root(root))
}

/// Loads the cache, returning `None` if the file is missing.
pub fn load_plugin_install_cache(
    path: impl AsRef<Path>,
) -> Result<Option<PluginInstallCache>, PluginInstallCacheError> {
    let path = path.as_ref();
    if !path.exists() {
        return Ok(None);
    }
    let body = fs::read_to_string(path)?;
    let mut cache: PluginInstallCache = serde_json::from_str(&body)?;
    if cache.schema_version == LEGACY_PLUGIN_INSTALL_CACHE_SCHEMA_VERSION {
        for plugin in &mut cache.plugins {
            if plugin.integrity_status.is_none()
                && plugin.signature_status.as_deref() == Some("verified")
            {
                plugin.integrity_status = Some("integrity_checked".to_string());
                plugin.signature_status = None;
            }
        }
        cache.schema_version = PLUGIN_INSTALL_CACHE_SCHEMA_VERSION.to_string();
    }
    cache.validate()?;
    Ok(Some(cache))
}

/// Writes the cache atomically.
pub fn save_plugin_install_cache_atomic(
    path: impl AsRef<Path>,
    cache: &PluginInstallCache,
) -> Result<(), PluginInstallCacheError> {
    cache.validate()?;
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(cache)?;
    fs::write(&tmp_path, body)?;
    fs::rename(tmp_path, path)?;
    Ok(())
}

/// Reads the current project's cache and returns the MIR bootstrap payloads.
pub fn load_plugin_bootstrap_payloads_for_current_project(
) -> Result<Vec<Value>, PluginInstallCacheError> {
    let root = find_plugin_install_project_root(std::env::current_dir()?);
    load_project_plugin_cache(&root)?.bootstrap_payloads()
}

/// Reads the current project's cache as typed MIR bootstrap contracts.
pub fn load_plugin_bootstrap_contracts_for_current_project(
) -> Result<Vec<MirPluginBootstrap>, PluginInstallCacheError> {
    load_plugin_bootstrap_contracts_for_source(std::env::current_dir()?)
}

/// ソースが属するプロジェクトの有効なプラグインを取得する。
pub fn load_plugin_bootstrap_contracts_for_source(
    source: impl AsRef<Path>,
) -> Result<Vec<MirPluginBootstrap>, PluginInstallCacheError> {
    let source = std::env::current_dir()?.join(source);
    let root = find_plugin_install_project_root(source);
    load_project_plugin_cache(&root)?.bootstrap_contracts()
}

fn load_project_plugin_cache(root: &Path) -> Result<PluginInstallCache, PluginInstallCacheError> {
    let mut installed =
        load_plugin_install_cache(plugin_install_cache_path_for_project_root(root))?
            .unwrap_or_else(|| PluginInstallCache::empty(now_rfc3339()));
    let stage = resolve_plugin_policy_from_env()
        .0
        .unwrap_or(PluginPolicyStage::Dev);
    if stage != PluginPolicyStage::Dev {
        installed
            .plugins
            .retain(|plugin| plugin.install_route != "bundle");
        return Ok(installed);
    }
    if let Some(development) =
        load_plugin_install_cache(root.join(PLUGIN_DEVELOPMENT_CACHE_RELATIVE_PATH))?
    {
        for plugin in development.plugins {
            installed.upsert(plugin, installed.updated_at.clone());
        }
    }
    Ok(installed)
}

/// Updates the current project's cache after a successful installation.
pub fn record_plugin_install_entries_for_current_project(
    entries: Vec<PluginInstallCacheEntry>,
) -> Result<PathBuf, PluginInstallCacheError> {
    let root = find_plugin_install_project_root(std::env::current_dir()?);
    let cache_path = if entries
        .first()
        .is_some_and(|plugin| plugin.install_route == "bundle")
    {
        root.join(PLUGIN_DEVELOPMENT_CACHE_RELATIVE_PATH)
    } else {
        plugin_install_cache_path_for_project_root(&root)
    };
    let parent = root.join(".reml/plugins");
    fs::create_dir_all(parent)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache_path.with_extension("lock"))?;
    lock.lock()?;
    let mut cache = match load_plugin_install_cache(&cache_path)? {
        Some(cache) => cache,
        None => PluginInstallCache::empty(now_rfc3339()),
    };
    let now = now_rfc3339();
    for entry in entries {
        cache.upsert(entry, now.clone());
    }
    save_plugin_install_cache_atomic(&cache_path, &cache)?;
    Ok(cache_path)
}

fn now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}
