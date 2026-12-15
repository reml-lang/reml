//! 保存候補のディレクトリにバンドルと成果物を配置する。
use super::plugin_models::{RemotePluginRegistryResolution, RemotePluginRegistryResponse};
use super::remote_cache::write_remote_cache_file;
use super::remote_io::fetch_remote_bytes;
use super::remote_io::fetch_remote_text;
use super::remote_io::ScopedRegistryAuth;
use super::remote_paths::is_http_url;
use super::remote_paths::remote_url_filename;
use super::remote_paths::remote_url_parent;
use super::remote_paths::resolve_remote_url;
use super::remote_paths::sanitize_remote_cache_path;
use reml_runtime::StageRequirement;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

pub(super) fn materialize_remote_plugin_bundle(
    cache_dir: &Path,
    bundle_url: &str,
    response: &RemotePluginRegistryResponse,
    agent: &ureq::Agent,
    auth: &ScopedRegistryAuth<'_>,
) -> Result<RemotePluginRegistryResolution, Box<dyn std::error::Error>> {
    let remote_metadata = serde_json::to_value(response)?;
    let (_bundle_body, mut bundle_json, bundle_parent_url) = fetch_bundle(agent, bundle_url, auth)?;
    let mut normalized_metadata = materialize_remote_registry_metadata(
        &response.metadata,
        &bundle_parent_url,
        cache_dir,
        agent,
        auth,
    )?;
    let normalized_artifacts = normalized_metadata
        .get("plugin")
        .and_then(|plugin| plugin.get("runtime_artifacts"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    materialize_plugins(
        &mut bundle_json,
        &bundle_parent_url,
        cache_dir,
        &normalized_artifacts,
        agent,
        auth,
    )?;
    let bundle_path = cache_dir.join("bundle.json");
    write_remote_cache_file(
        cache_dir,
        Path::new("bundle.json"),
        &serde_json::to_vec_pretty(&bundle_json)?,
    )?;
    publish_metadata(cache_dir, &remote_metadata, &normalized_metadata)?;

    Ok(RemotePluginRegistryResolution {
        bundle_path: bundle_path.to_string_lossy().to_string(),
        metadata: std::mem::take(&mut normalized_metadata),
        remote_metadata,
        fetch_evidence: Value::Null,
    })
}

fn fetch_bundle(
    agent: &ureq::Agent,
    bundle_url: &str,
    auth: &ScopedRegistryAuth<'_>,
) -> Result<(String, Value, String), Box<dyn std::error::Error>> {
    let bundle_body = fetch_remote_text(agent, bundle_url, auth)?;
    let bundle_json: Value = serde_json::from_str(&bundle_body)
        .map_err(|error| format!("remote bundle JSON の解析に失敗しました: {error}"))?;
    let bundle_parent_url = remote_url_parent(bundle_url)?;
    Ok((bundle_body, bundle_json, bundle_parent_url))
}

fn materialize_plugins(
    bundle_json: &mut Value,
    bundle_parent_url: &str,
    cache_dir: &Path,
    normalized_artifacts: &[Value],
    agent: &ureq::Agent,
    auth: &ScopedRegistryAuth<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    let plugins = bundle_json
        .get_mut("plugins")
        .and_then(Value::as_array_mut)
        .ok_or("remote bundle JSON には plugins[] が必要です")?;
    for plugin in plugins {
        let plugin_object = plugin
            .as_object_mut()
            .ok_or("remote bundle plugins[] entry は object である必要があります")?;
        if plugin_object.contains_key("module_path") {
            return Err("bundle module_path is retired; use runtime_artifacts".into());
        }
        let manifest_path = plugin_object
            .get("manifest_path")
            .and_then(Value::as_str)
            .ok_or("remote bundle plugins[] entry には manifest_path が必要です")?;
        let manifest_rel = sanitize_remote_cache_path(manifest_path)?;
        let manifest_url = resolve_remote_url(bundle_parent_url, manifest_path)?;
        let manifest_body = fetch_remote_text(agent, &manifest_url, auth)?;
        write_remote_cache_file(cache_dir, &manifest_rel, manifest_body.as_bytes())?;
        if !normalized_artifacts.is_empty() {
            let mut bundle_artifacts = normalized_artifacts.to_vec();
            for artifact in &mut bundle_artifacts {
                if let Some(requirement) = artifact.get_mut("stage_requirement") {
                    if requirement.is_object() {
                        let stage =
                            serde_json::from_value::<StageRequirement>(requirement.clone())?;
                        let value = match stage {
                            StageRequirement::Exact(stage) => format!("exact:{}", stage.as_str()),
                            StageRequirement::AtLeast(stage) => {
                                format!("at_least:{}", stage.as_str())
                            }
                        };
                        *requirement = Value::String(value);
                    }
                }
            }
            plugin_object.insert(
                "runtime_artifacts".to_string(),
                Value::Array(bundle_artifacts),
            );
        }
    }

    Ok(())
}

fn publish_metadata(
    cache_dir: &Path,
    remote_metadata: &Value,
    normalized_metadata: &Value,
) -> Result<(), Box<dyn std::error::Error>> {
    write_remote_cache_file(
        cache_dir,
        Path::new("registry-response.json"),
        &serde_json::to_vec_pretty(remote_metadata)?,
    )?;
    write_remote_cache_file(
        cache_dir,
        Path::new("registry-plugin-metadata.normalized.json"),
        &serde_json::to_vec_pretty(normalized_metadata)?,
    )?;

    Ok(())
}

fn materialize_remote_registry_metadata(
    metadata: &Value,
    bundle_parent_url: &str,
    cache_dir: &Path,
    agent: &ureq::Agent,
    auth: &ScopedRegistryAuth<'_>,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut normalized = metadata.clone();
    let artifacts = metadata_artifacts(&mut normalized)?;
    for (index, artifact) in artifacts.iter_mut().enumerate() {
        materialize_artifact(index, artifact, bundle_parent_url, cache_dir, agent, auth)?;
    }
    Ok(normalized)
}

pub(super) fn normalized_registry_metadata(
    metadata: &Value,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut normalized = metadata.clone();
    for (index, artifact) in metadata_artifacts(&mut normalized)?.iter_mut().enumerate() {
        let original_path = artifact["path_or_uri"]
            .as_str()
            .ok_or("registry metadata runtime_artifacts[] entry には path_or_uri が必要です")?;
        artifact["path_or_uri"] = Value::String(local_artifact_path(index, original_path));
    }
    Ok(normalized)
}

fn metadata_artifacts(metadata: &mut Value) -> Result<&mut Vec<Value>, Box<dyn std::error::Error>> {
    metadata
        .get_mut("plugin")
        .and_then(|plugin| plugin.get_mut("runtime_artifacts"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "registry metadata には plugin.runtime_artifacts[] が必要です".into())
}

fn local_artifact_path(index: usize, original_path: &str) -> String {
    if is_http_url(original_path) {
        let filename =
            remote_url_filename(original_path).unwrap_or_else(|| format!("artifact-{index}.wasm"));
        format!("artifacts/{filename}")
    } else {
        original_path.to_owned()
    }
}

fn materialize_artifact(
    index: usize,
    artifact: &mut Value,
    bundle_parent_url: &str,
    cache_dir: &Path,
    agent: &ureq::Agent,
    auth: &ScopedRegistryAuth<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    let artifact_object = artifact
        .as_object_mut()
        .ok_or("registry metadata runtime_artifacts[] entry は object である必要があります")?;
    let original_path = artifact_object
        .get("path_or_uri")
        .and_then(Value::as_str)
        .ok_or("registry metadata runtime_artifacts[] entry には path_or_uri が必要です")?
        .to_string();
    let local_path = local_artifact_path(index, &original_path);
    let local_rel = sanitize_remote_cache_path(&local_path)?;
    let artifact_url = if is_http_url(&original_path) {
        original_path
    } else {
        resolve_remote_url(bundle_parent_url, &original_path)?
    };
    let digest = artifact_object
        .get("digest")
        .and_then(Value::as_str)
        .ok_or("registry plugin metadata の必須フィールド `digest` が不足しています")?;
    let digest = digest.strip_prefix("sha256:").unwrap_or(digest);
    if super::remote_snapshot::decode::<32>(digest).is_none() {
        return Err("registry.artifact.digest_invalid: 成果物のSHA-256を確認してください".into());
    }
    let bytes = fetch_remote_bytes(agent, &artifact_url, auth)?;
    if !digest.eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(&bytes))) {
        return Err("registry.artifact.checksum_mismatch".into());
    }
    write_remote_cache_file(cache_dir, &local_rel, &bytes)?;
    artifact_object.insert("path_or_uri".to_string(), Value::String(local_path));
    Ok(())
}
