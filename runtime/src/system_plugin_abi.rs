//! ABI for plugin bootstrap registration and feature-specific invocation.
use super::{net_box_bytes, ok_result};
use super::{net_bytes_from_value, net_string_from_value};
use crate::abi_error_payload::plugin_invoke_error_result;
use serde_json::Value;
use std::{
    ffi::{c_char, c_void, CStr},
    str::FromStr,
};
#[export_name = "reml_std_system_runtime_bootstrap_plugin"]
pub extern "C" fn reml_runtime_bootstrap_plugin(payload_json: *const c_char) -> bool {
    if payload_json.is_null() {
        return false;
    }
    let payload = unsafe { CStr::from_ptr(payload_json) };
    let Ok(payload) = payload.to_str() else {
        return false;
    };
    runtime_bootstrap_plugin_from_json(payload).is_ok()
}

fn runtime_bootstrap_plugin_from_json(payload: &str) -> Result<(), String> {
    let value: Value = serde_json::from_str(payload).map_err(|error| error.to_string())?;
    bootstrap_metadata(&value, None)?;
    bootstrap_selected_plugin_feature(&value)?;
    Ok(())
}

#[no_mangle]
pub extern "C" fn reml_std_system_runtime_bootstrap_native_plugin_v1(
    payload_json: *const c_char,
    launch: u64,
) -> bool {
    if payload_json.is_null() {
        return false;
    }
    let result = std::panic::catch_unwind(|| {
        let payload = unsafe { CStr::from_ptr(payload_json) }
            .to_str()
            .map_err(|error| error.to_string())?;
        let value = serde_json::from_str(payload).map_err(|error| error.to_string())?;
        crate::runtime::plugin_public_native::bootstrap(&value, launch, |value| {
            let id = decode_bootstrap_plugin_id(value)?;
            bootstrap_metadata(
                value,
                reml_contracts::resource_plugin::required_capability(id),
            )
        })
    });
    match result {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            eprintln!("{error}");
            false
        }
        Err(_) => {
            eprintln!("runtime.plugin.invoke.internal_state: ネイティブ起動に失敗しました。");
            false
        }
    }
}

#[no_mangle]
pub extern "C" fn reml_std_system_runtime_shutdown_native_plugins_v1() -> bool {
    crate::runtime::plugin_public_native::shutdown()
}

fn bootstrap_metadata(value: &Value, launch_requirement: Option<&str>) -> Result<(), String> {
    let plugin_id = decode_bootstrap_plugin_id(value)?;
    let plugin_version = value
        .get("plugin_version")
        .and_then(Value::as_str)
        .map(str::to_string);
    let manifest_path = value
        .get("manifest_path")
        .and_then(Value::as_str)
        .map(std::path::PathBuf::from);
    let capabilities = decode_bootstrap_capabilities(value)?;
    let provides_capability = |capability: &&Value| {
        launch_requirement
            .is_none_or(|required| capability.get("id").and_then(Value::as_str) != Some(required))
    };
    let metadata = build_bootstrap_metadata(
        plugin_id,
        plugin_version,
        capabilities.iter().filter(provides_capability),
    );
    let registry = crate::capability::CapabilityRegistry::registry();
    for capability in capabilities.iter().filter(provides_capability) {
        register_bootstrap_capability(capability, registry, &metadata, &manifest_path)?;
    }
    Ok(())
}

/// 公開のプラグイン入口を、選択済みの提供元で呼び出す。
#[export_name = "reml_std_system_runtime_plugin_invoke"]
pub extern "C" fn reml_runtime_plugin_invoke(
    plugin_id: *mut c_void,
    entrypoint: *mut c_void,
    payload: *mut c_void,
) -> *mut c_void {
    let plugin_id = match unsafe { decode_plugin_invoke_id(plugin_id) } {
        Ok(value) => value,
        Err(error) => return error,
    };
    let entrypoint = match unsafe { decode_plugin_invoke_entrypoint(entrypoint) } {
        Ok(value) => value,
        Err(error) => return error,
    };
    let mut payload = match unsafe { decode_plugin_invoke_payload(payload) } {
        Ok(value) => value,
        Err(error) => return error,
    };
    if let Some(result) =
        crate::runtime::plugin_public_native::invoke(&plugin_id, &entrypoint, &mut payload)
    {
        return invoke_result(result, true);
    }
    #[cfg(feature = "wasm_plugin_host")]
    {
        invoke_selected_wasm_plugin(&plugin_id, &entrypoint, payload)
    }
    #[cfg(not(feature = "wasm_plugin_host"))]
    {
        let _ = (plugin_id, entrypoint, payload);
        plugin_invoke_error_result(
            "runtime.plugin.invoke.feature_unavailable",
            "runtime was built without wasm_plugin_host",
        )
    }
}

fn decode_bootstrap_plugin_id(value: &Value) -> Result<&str, String> {
    let plugin_id = value
        .get("plugin_id")
        .and_then(Value::as_str)
        .ok_or_else(|| "plugin_id is missing".to_string())?;
    Ok(plugin_id)
}
fn decode_bootstrap_capabilities(value: &Value) -> Result<&[Value], String> {
    let capabilities = value
        .get("capabilities")
        .and_then(Value::as_array)
        .ok_or_else(|| "capabilities is missing".to_string())?;
    if capabilities.is_empty() {
        return Err("capabilities is empty".to_string());
    }
    Ok(capabilities)
}
fn build_bootstrap_metadata<'a>(
    plugin_id: &str,
    plugin_version: Option<String>,
    capabilities: impl Iterator<Item = &'a Value>,
) -> crate::capability::PluginCapabilityMetadata {
    let capability_ids = capabilities
        .filter_map(|capability| capability.get("id").and_then(Value::as_str))
        .map(str::to_string)
        .collect::<Vec<_>>();
    crate::capability::PluginCapabilityMetadata::new(
        plugin_id.to_string(),
        plugin_version,
        capability_ids,
    )
}
fn register_bootstrap_capability(
    capability: &Value,
    registry: &crate::capability::CapabilityRegistry,
    metadata: &crate::capability::PluginCapabilityMetadata,
    manifest_path: &Option<std::path::PathBuf>,
) -> Result<(), String> {
    let id = capability
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "capability id is missing".to_string())?;
    if registry.get(id).is_ok() {
        return Ok(());
    }
    let stage = decode_bootstrap_capability_stage(capability, id)?;
    let declared_effects = decode_bootstrap_declared_effects(capability);
    let effect_refs = declared_effects
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    registry
        .register_plugin_capability(
            id,
            stage,
            &effect_refs,
            metadata.clone(),
            manifest_path.clone(),
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}
fn bootstrap_selected_plugin_feature(value: &Value) -> Result<(), String> {
    #[cfg(feature = "wasm_plugin_host")]
    crate::runtime::plugin_public_invoke::bootstrap_public_wasm_plugin(value)?;
    #[cfg(not(feature = "wasm_plugin_host"))]
    if value
        .get("entrypoints")
        .and_then(Value::as_array)
        .is_some_and(|entrypoints| !entrypoints.is_empty())
    {
        return Err("runtime.plugin.invoke.feature_unavailable".to_string());
    }
    Ok(())
}
unsafe fn decode_plugin_invoke_text(
    value: *mut c_void,
    code: &str,
    message: &str,
) -> Result<String, *mut c_void> {
    unsafe { net_string_from_value(value) }.ok_or_else(|| plugin_invoke_error_result(code, message))
}
unsafe fn decode_plugin_invoke_payload(payload: *mut c_void) -> Result<Vec<u8>, *mut c_void> {
    unsafe { net_bytes_from_value(payload) }.map_err(|message| {
        plugin_invoke_error_result("runtime.plugin.invoke.payload_invalid", &message)
    })
}
#[cfg(feature = "wasm_plugin_host")]
fn invoke_selected_wasm_plugin(plugin_id: &str, entrypoint: &str, payload: Vec<u8>) -> *mut c_void {
    invoke_result(
        crate::runtime::plugin_public_invoke::invoke_public_wasm_plugin(
            plugin_id, entrypoint, payload,
        ),
        false,
    )
}

fn invoke_result(
    value: Result<Vec<u8>, crate::runtime::plugin::PluginError>,
    native: bool,
) -> *mut c_void {
    match value {
        Ok(response) => ok_result(unsafe { net_box_bytes(&response) }),
        Err(error) => {
            let code = match &error {
                crate::runtime::plugin::PluginError::InvocationFailed { code, .. } if native => {
                    code.diagnostic_code()
                }
                crate::runtime::plugin::PluginError::InvocationFailed { code, .. } => code.as_str(),
                crate::runtime::plugin::PluginError::NotLoaded { .. } => {
                    "runtime.plugin.invoke.not_loaded"
                }
                _ => "runtime.plugin.invoke.failed",
            };
            plugin_invoke_error_result(code, &error.to_string())
        }
    }
}

fn decode_bootstrap_capability_stage(
    capability: &Value,
    id: &str,
) -> Result<crate::stage::StageId, String> {
    let stage = capability
        .get("stage")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("capability {id} stage is missing"))?;
    let stage = crate::stage::StageId::from_str(stage)
        .map_err(|error| format!("capability {id} stage is invalid: {error}"))?;
    Ok(stage)
}
fn decode_bootstrap_declared_effects(capability: &Value) -> Vec<String> {
    capability
        .get("declared_effects")
        .and_then(Value::as_array)
        .map(|effects| {
            effects
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
}
unsafe fn decode_plugin_invoke_id(value: *mut c_void) -> Result<String, *mut c_void> {
    unsafe {
        decode_plugin_invoke_text(
            value,
            "runtime.plugin.invoke.plugin_id_invalid",
            "plugin_id must be a string",
        )
    }
}
unsafe fn decode_plugin_invoke_entrypoint(value: *mut c_void) -> Result<String, *mut c_void> {
    unsafe {
        decode_plugin_invoke_text(
            value,
            "runtime.plugin.invoke.entrypoint_invalid",
            "entrypoint must be a string",
        )
    }
}

#[cfg(test)]
mod runtime_plugin_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, net_box_string, net_field_ptr, reml_adt_payload, reml_box_bool, reml_is_ctor_tag,
        RESULT_TAG_ERR,
    };
    fn assert_error(result: *mut c_void, expected: &str) {
        unsafe {
            assert!(reml_is_ctor_tag(result, RESULT_TAG_ERR));
            // Borrow the payload while holding the parent. Drop only the parent.
            let payload = reml_adt_payload(result);
            assert_eq!(
                net_string_from_value(net_field_ptr(payload, 0)).as_deref(),
                Some(expected)
            );
            dec_ref(result);
        }
    }
    #[test]
    fn bootstrap_rejects_missing_envelope_fields_before_registration() {
        assert!(runtime_bootstrap_plugin_from_json("{").is_err());
        for (value, error) in [
            (serde_json::json!({}), "plugin_id is missing"),
            (
                serde_json::json!({"plugin_id":"cmr.plugin"}),
                "capabilities is missing",
            ),
            (
                serde_json::json!({"plugin_id":"cmr.plugin","capabilities":[]}),
                "capabilities is empty",
            ),
        ] {
            assert_eq!(
                runtime_bootstrap_plugin_from_json(&value.to_string()).unwrap_err(),
                error
            );
        }
    }
    #[test]
    fn bootstrap_preserves_existing_skip_and_prefix_registration_on_later_failure() {
        crate::capability::registry::reset_for_tests();
        let value = serde_json::json!({"plugin_id":"cmr.plugin","capabilities":[{"id":"memory.buffered_io"},{"id":"cmr.plugin.prefix","stage":"beta","declared_effects":["audit",7]},{"id":"cmr.plugin.invalid","stage":"invalid"}]});
        let error = runtime_bootstrap_plugin_from_json(&value.to_string()).unwrap_err();
        assert!(error.starts_with("capability cmr.plugin.invalid stage is invalid:"));
        let registry = crate::capability::CapabilityRegistry::registry();
        assert!(registry.get("memory.buffered_io").is_ok());
        assert!(registry.get("cmr.plugin.prefix").is_ok());
        assert!(registry.get("cmr.plugin.invalid").is_err());
    }
    #[test]
    fn native_bootstrap_keeps_null_utf8_and_json_failure_contract() {
        assert!(!reml_runtime_bootstrap_plugin(std::ptr::null()));
        let invalid = [0xff_u8, 0];
        assert!(!reml_runtime_bootstrap_plugin(invalid.as_ptr().cast()));
        let invalid_json = std::ffi::CString::new("{").unwrap();
        assert!(!reml_runtime_bootstrap_plugin(invalid_json.as_ptr()));
    }
    #[test]
    fn invoke_retains_identifier_entrypoint_payload_rejection_priority_and_borrowed_inputs() {
        let null = std::ptr::null_mut();
        assert_error(
            reml_runtime_plugin_invoke(null, null, null),
            "runtime.plugin.invoke.plugin_id_invalid",
        );
        let id = unsafe { net_box_string("cmr.plugin") };
        assert_error(
            reml_runtime_plugin_invoke(id, null, null),
            "runtime.plugin.invoke.entrypoint_invalid",
        );
        let entry = unsafe { net_box_string("plugin.echo") };
        let invalid = unsafe { reml_box_bool(1) };
        assert_error(
            reml_runtime_plugin_invoke(id, entry, invalid),
            "runtime.plugin.invoke.payload_invalid",
        );
        unsafe {
            assert_eq!(net_string_from_value(id).as_deref(), Some("cmr.plugin"));
            assert_eq!(net_string_from_value(entry).as_deref(), Some("plugin.echo"));
            dec_ref(id);
            dec_ref(entry);
            dec_ref(invalid);
        }
    }
    #[cfg(not(feature = "wasm_plugin_host"))]
    #[test]
    fn entrypoints_unavailable_is_checked_after_capability_registration() {
        crate::capability::registry::reset_for_tests();
        let value = serde_json::json!({"plugin_id":"cmr.plugin.disabled","capabilities":[{"id":"cmr.plugin.disabled.cap","stage":"beta"}],"entrypoints":["plugin.echo"]});
        assert_eq!(
            runtime_bootstrap_plugin_from_json(&value.to_string()).unwrap_err(),
            "runtime.plugin.invoke.feature_unavailable"
        );
        assert!(crate::capability::CapabilityRegistry::registry()
            .get("cmr.plugin.disabled.cap")
            .is_ok());
    }
    #[test]
    fn invoke_valid_input_reaches_the_selected_feature_branch() {
        let id = unsafe { net_box_string("cmr.plugin.absent") };
        let entry = unsafe { net_box_string("plugin.echo") };
        #[cfg(not(feature = "wasm_plugin_host"))]
        assert_error(
            reml_runtime_plugin_invoke(id, entry, std::ptr::null_mut()),
            "runtime.plugin.invoke.feature_unavailable",
        );
        #[cfg(feature = "wasm_plugin_host")]
        assert_error(
            reml_runtime_plugin_invoke(id, entry, std::ptr::null_mut()),
            "runtime.plugin.invoke.not_loaded",
        );
        unsafe {
            dec_ref(id);
            dec_ref(entry);
        }
    }
    #[test]
    fn shared_text_error_boxer_keeps_native_code_and_parent_ownership() {
        let invalid = unsafe { reml_box_bool(1) };
        assert_error(
            crate::reml_std_text_bytes_decode_utf8_export(invalid),
            "text.unicode.invalid_bytes",
        );
        unsafe {
            dec_ref(invalid);
        }
    }
    #[cfg(feature = "wasm_plugin_host")]
    #[test]
    fn public_bootstrap_and_invoke_preserve_echo_and_single_consumption() {
        use crate::net_box_bytes;
        use sha2::{Digest, Sha256};
        crate::capability::registry::reset_for_tests();
        crate::runtime::bridge::RuntimeBridgeRegistry::global().clear();
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("reml.toml");
        let module = dir.path().join("plugin.wasm");
        std::fs::write(&manifest,"[project]\nname = \"cmr.plugin.echo\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n[plugin]\nentrypoints = [\"plugin.echo\"]\nabi_version = \"reml.bytes.v1\"\n[run.target]\ncapabilities = [{ id = \"cmr.plugin.echo.cap\", stage = \"beta\", declared_effects = [\"audit\"] }]\n").unwrap();
        let bytes=wat::parse_str(r#"(module (memory (export "memory") 1) (func (export "reml_plugin_abi_version") (result i32) i32.const 1) (func (export "plugin.echo") (param i32 i32) (result i32) local.get 1))"#).unwrap();
        std::fs::write(&module, &bytes).unwrap();
        let hash = format!("sha256:{:x}", Sha256::digest(&bytes));
        let value = serde_json::json!({"plugin_id":"cmr.plugin.echo","plugin_version":"0.1.0","manifest_path":manifest.to_string_lossy(),"capabilities":[{"id":"cmr.plugin.echo.cap","stage":"beta","declared_effects":["audit"]}],"entrypoints":["plugin.echo"],"abi_version":"reml.bytes.v1","runtime_artifacts":[{"kind":"wasm","target":"native","path_or_uri":module.to_string_lossy(),"digest":hash,"capability_profile":"safe"}],"integrity_status":"integrity_checked","policy_mode":"strict"});
        let payload = std::ffi::CString::new(value.to_string()).unwrap();
        assert!(reml_runtime_bootstrap_plugin(payload.as_ptr()));
        let id = unsafe { net_box_string("cmr.plugin.echo") };
        let entry = unsafe { net_box_string("plugin.echo") };
        let input = unsafe { net_box_bytes(b"public-abi-echo") };
        let result = reml_runtime_plugin_invoke(id, entry, input);
        unsafe {
            assert!(reml_is_ctor_tag(result, 0));
            assert_eq!(
                net_bytes_from_value(reml_adt_payload(result)).unwrap(),
                b"public-abi-echo"
            );
            dec_ref(result);
        }
        assert_error(
            reml_runtime_plugin_invoke(id, entry, input),
            "runtime.plugin.invoke.not_loaded",
        );
        unsafe {
            dec_ref(id);
            dec_ref(entry);
            dec_ref(input);
        }
    }
}
