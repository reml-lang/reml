//! Connects a Wasm plugin pinned in MIR from the install cache to public source invocations.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

use serde_json::Value;

use crate::{
    capability::{PluginCapabilityClass, PluginSandboxProfile},
    config::manifest::load_manifest,
    runtime::{
        plugin::{
            normalize_sandbox_constraint, PluginError, PluginInvokeErrorCode,
            PluginSandboxOverrides,
        },
        plugin_bridge::{
            PluginExecutionBridge, PluginInstance, PluginInvokeRequest, PluginLoadRequest,
            PluginWasmBridge,
        },
    },
};

struct PublicWasmPlugin {
    bridge: PluginWasmBridge,
    instance: PluginInstance,
}

static PUBLIC_WASM_PLUGINS: OnceLock<Mutex<HashMap<String, PublicWasmPlugin>>> = OnceLock::new();

fn plugins() -> &'static Mutex<HashMap<String, PublicWasmPlugin>> {
    PUBLIC_WASM_PLUGINS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Validates the MIR bootstrapping payload and loads a Wasm instance for public invocation.
pub fn bootstrap_public_wasm_plugin(value: &Value) -> Result<(), String> {
    let entrypoints = value
        .get("entrypoints")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if entrypoints.is_empty() {
        return Ok(());
    }
    if value.get("policy_mode").and_then(Value::as_str) != Some("strict") {
        return Err("runtime.plugin.invoke.policy_not_strict".to_string());
    }
    if value.get("integrity_status").and_then(Value::as_str) != Some("integrity_checked") {
        return Err("runtime.plugin.invoke.integrity_not_checked".to_string());
    }
    let plugin_id = required_text(value, "plugin_id")?;
    let manifest_path = PathBuf::from(required_text(value, "manifest_path")?);
    let manifest = load_manifest(&manifest_path)
        .map_err(|error| format!("runtime.plugin.invoke.manifest_invalid: {}", error.message))?;
    if manifest.project.name.0 != plugin_id {
        return Err("runtime.plugin.invoke.plugin_id_mismatch".to_string());
    }
    let declared_entrypoints = entrypoints
        .iter()
        .map(|entrypoint| {
            entrypoint
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .map(str::to_string)
                .ok_or_else(|| "runtime.plugin.invoke.entrypoint_invalid".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    if manifest.plugin.entrypoints != declared_entrypoints
        || value.get("abi_version").and_then(Value::as_str)
            != manifest.plugin.abi_version.as_deref()
    {
        return Err("runtime.plugin.invoke.manifest_identity_mismatch".to_string());
    }

    let artifacts = value
        .get("runtime_artifacts")
        .and_then(Value::as_array)
        .ok_or_else(|| "runtime.plugin.invoke.artifact_missing".to_string())?;
    let artifact = artifacts
        .iter()
        .find(|artifact| artifact.get("kind").and_then(Value::as_str) == Some("wasm"))
        .ok_or_else(|| "runtime.plugin.invoke.wasm_artifact_missing".to_string())?;
    let module_path = PathBuf::from(required_text(artifact, "path_or_uri")?);
    let expected_digest = artifact
        .get("digest")
        .and_then(Value::as_str)
        .ok_or_else(|| "runtime.plugin.invoke.digest_missing".to_string())?;
    let manifest_profile = manifest
        .plugin
        .runtime_artifacts
        .iter()
        .find(|candidate| candidate.kind == "wasm")
        .and_then(|candidate| candidate.capability_profile.as_deref());
    let selected_profile = artifact
        .get("capability_profile")
        .and_then(Value::as_str)
        .or(manifest_profile);
    if selected_profile != Some("safe") {
        return Err("runtime.plugin.invoke.public_profile_unsupported".to_string());
    }

    let bridge = PluginWasmBridge::new();
    let sandbox = normalize_sandbox_constraint(
        PluginCapabilityClass::Safe,
        PluginSandboxProfile::Strict,
        PluginSandboxOverrides::default(),
        true,
    );
    let instance = bridge
        .load(PluginLoadRequest {
            manifest: &manifest,
            bundle_hash: value.get("bundle_hash").and_then(Value::as_str),
            module_path: Some(&module_path),
            expected_module_digest: Some(expected_digest),
            sandbox_constraint: sandbox,
        })
        .map_err(|error| error.to_string())?;

    let mut guard = plugins()
        .lock()
        .map_err(|_| "runtime.plugin.invoke.state_poisoned".to_string())?;
    if let Some(previous) = guard.remove(&plugin_id) {
        previous
            .bridge
            .unload(previous.instance)
            .map_err(|error| error.to_string())?;
    }
    guard.insert(plugin_id, PublicWasmPlugin { bridge, instance });
    Ok(())
}

/// Invokes an allowlisted entry point on a bootstrapped Wasm plugin.
pub fn invoke_public_wasm_plugin(
    plugin_id: &str,
    entrypoint: &str,
    payload: Vec<u8>,
) -> Result<Vec<u8>, PluginError> {
    let mut guard = plugins()
        .lock()
        .map_err(|_| PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::InternalState,
            message: "public wasm plugin state lock is poisoned".to_string(),
        })?;
    let plugin = guard
        .remove(plugin_id)
        .ok_or_else(|| PluginError::NotLoaded {
            plugin_id: plugin_id.to_string(),
        })?;
    drop(guard);
    let invoke_result = plugin.bridge.invoke(
        &plugin.instance,
        PluginInvokeRequest {
            entrypoint: entrypoint.to_string(),
            payload,
        },
    );
    let unload_result = plugin.bridge.unload(plugin.instance);
    match (invoke_result, unload_result) {
        (Ok(response), Ok(())) => Ok(response.payload),
        (Err(invoke_error), _) => Err(invoke_error),
        (Ok(_), Err(unload_error)) => Err(unload_error),
    }
}

fn required_text(value: &Value, field: &str) -> Result<String, String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("runtime.plugin.invoke.{field}_missing"))
}
