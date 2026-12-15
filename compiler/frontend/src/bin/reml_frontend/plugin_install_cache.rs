//! Resolves install-cache artifacts, loads manifests and capabilities, and assembles cache entries.
use reml_runtime::config::load_manifest;
use reml_runtime::runtime::plugin::{PluginBundleManifest, PluginLoader};
use reml_runtime::runtime::plugin_contract::{
    PluginActionRequest, PluginInstallResponse, PluginInstalledEntry, PluginResolvedRuntimeArtifact,
};
use reml_runtime_core::config::{
    Manifest, ManifestCapabilities, PluginInstallCacheCapability, PluginInstallCacheEntry,
    ProjectKind,
};
use reml_runtime_core::stage::StageRequirement;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

struct CacheLabels {
    route: String,
    locator: Option<String>,
    policy_stage: String,
    policy_mode: String,
}

struct CacheMetadata<'a> {
    bundle_hash: &'a Option<String>,
    bundle_id: &'a Option<String>,
    bundle_version: &'a Option<String>,
    integrity_status: &'a Option<String>,
    signature_status: &'a Option<String>,
    native_bundle_path: Option<String>,
}

pub(super) fn build_plugin_install_cache_entries(
    request: &PluginActionRequest,
    response: &PluginInstallResponse,
) -> Result<Vec<PluginInstallCacheEntry>, Box<dyn std::error::Error>> {
    let bundle_ref = request.bundle_ref.as_deref().unwrap_or(
        response
            .resolved_artifacts
            .first()
            .map(String::as_str)
            .unwrap_or(""),
    );
    let loader = PluginLoader::new();
    let bundle = loader.load_bundle_manifest(bundle_ref)?;
    let bundle_dir = Path::new(bundle_ref)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let labels = resolve_labels(request);
    let runtime_artifacts =
        resolve_runtime_artifacts(&response.resolved_runtime_artifacts, &bundle_dir)?;

    let metadata = CacheMetadata {
        bundle_hash: &bundle.bundle_hash,
        bundle_id: &response.bundle_id,
        bundle_version: &response.bundle_version,
        integrity_status: &response.integrity_status,
        signature_status: &response.signature_status,
        native_bundle_path: if runtime_artifacts
            .iter()
            .any(|artifact| artifact["kind"] == "native")
        {
            Some(fs::canonicalize(bundle_ref)?.to_string_lossy().into_owned())
        } else {
            None
        },
    };
    response
        .installed_plugins
        .iter()
        .map(|installed| {
            let (manifest_path, manifest) =
                load_installed_manifest(&bundle, &bundle_dir, &installed.plugin_id)?;
            let capabilities = cache_capabilities(&manifest)?;
            Ok(build_entry(
                installed,
                &manifest_path,
                &manifest,
                capabilities,
                &metadata,
                &labels,
                &runtime_artifacts,
            ))
        })
        .collect()
}

fn resolve_labels(request: &PluginActionRequest) -> CacheLabels {
    let route = request
        .extensions
        .get("install.route")
        .and_then(Value::as_str)
        .unwrap_or(if request.bundle_ref.is_some() {
            "bundle"
        } else {
            "registry"
        })
        .to_string();
    let locator = request
        .extensions
        .get("install.locator")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| Some(request.plugin_ref.clone()));
    let policy_stage = format!("{:?}", request.stage).to_ascii_lowercase();
    let policy_mode = format!("{:?}", request.policy_profile).to_ascii_lowercase();
    CacheLabels {
        route,
        locator,
        policy_stage,
        policy_mode,
    }
}

fn resolve_runtime_artifacts(
    artifacts: &[PluginResolvedRuntimeArtifact],
    bundle_dir: &Path,
) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    artifacts
        .iter()
        .map(|artifact| {
            let mut value = serde_json::to_value(artifact)?;
            if let Some(path_or_uri) = value.get("path_or_uri").and_then(Value::as_str) {
                if !path_or_uri.contains("://") {
                    let absolute = canonical_plugin_cache_path(bundle_dir, path_or_uri)?;
                    value["path_or_uri"] = Value::String(absolute.to_string_lossy().to_string());
                }
            }
            Ok::<Value, Box<dyn std::error::Error>>(value)
        })
        .collect::<Result<Vec<_>, _>>()
}

fn load_installed_manifest(
    bundle: &PluginBundleManifest,
    bundle_dir: &Path,
    plugin_id: &str,
) -> Result<(PathBuf, Manifest), Box<dyn std::error::Error>> {
    let manifest_path = bundle
        .plugins
        .iter()
        .find(|manifest| manifest.project.name.0 == plugin_id)
        .and_then(|manifest| manifest.manifest_path().cloned())
        .or_else(|| {
            bundle
                .manifest_paths
                .first()
                .map(|path| bundle_dir.join(path))
        })
        .ok_or_else(|| format!("manifest path not found for installed plugin {}", plugin_id))?;
    let manifest_path = fs::canonicalize(&manifest_path).map_err(|error| {
        format!(
            "plugin manifest canonicalize failed: {}: {error}",
            manifest_path.display()
        )
    })?;
    let manifest = load_manifest(&manifest_path)
        .map_err(|error| format!("{}: {error:?}", manifest_path.to_string_lossy()))?;
    if !matches!(manifest.project.kind, ProjectKind::Plugin) {
        return Err(format!("{} is not plugin manifest", manifest_path.to_string_lossy()).into());
    }
    Ok((manifest_path, manifest))
}

fn cache_capabilities(
    manifest: &Manifest,
) -> Result<Vec<PluginInstallCacheCapability>, Box<dyn std::error::Error>> {
    let capabilities = ManifestCapabilities::from_manifest(manifest)?
        .iter()
        .map(|(id, record)| PluginInstallCacheCapability {
            id: id.clone(),
            stage: stage_requirement_cache_label(record.stage),
            declared_effects: record.declared_effects.clone(),
        })
        .collect::<Vec<_>>();
    Ok(capabilities)
}

fn build_entry(
    installed: &PluginInstalledEntry,
    manifest_path: &Path,
    manifest: &Manifest,
    capabilities: Vec<PluginInstallCacheCapability>,
    metadata: &CacheMetadata<'_>,
    labels: &CacheLabels,
    runtime_artifacts: &[Value],
) -> PluginInstallCacheEntry {
    PluginInstallCacheEntry {
        plugin_id: installed.plugin_id.clone(),
        plugin_version: manifest.project.version.0.clone(),
        bundle_id: metadata.bundle_id.clone(),
        bundle_version: metadata.bundle_version.clone(),
        bundle_hash: metadata.bundle_hash.clone(),
        install_route: labels.route.clone(),
        locator: labels.locator.clone(),
        manifest_path: manifest_path.to_string_lossy().to_string(),
        bundle_manifest_path: metadata.native_bundle_path.clone(),
        capabilities,
        runtime_artifacts: runtime_artifacts.to_vec(),
        entrypoints: manifest.plugin.entrypoints.clone(),
        abi_version: manifest.plugin.abi_version.clone(),
        policy_stage: labels.policy_stage.clone(),
        policy_mode: labels.policy_mode.clone(),
        integrity_status: metadata.integrity_status.clone(),
        signature_status: metadata.signature_status.clone(),
    }
}

fn canonical_plugin_cache_path(
    bundle_dir: &Path,
    path: &str,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let path = Path::new(path);
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        bundle_dir.join(path)
    };
    fs::canonicalize(&candidate).map_err(|error| {
        format!(
            "plugin artifact canonicalize failed: {}: {error}",
            candidate.display()
        )
        .into()
    })
}

fn stage_requirement_cache_label(requirement: StageRequirement) -> String {
    match requirement {
        StageRequirement::Exact(stage) | StageRequirement::AtLeast(stage) => {
            stage.as_str().to_string()
        }
    }
}
