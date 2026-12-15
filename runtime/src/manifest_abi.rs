//! Public manifest ABI and the boxed and compiled layouts for DSL signatures.
use super::collections_set_abi::runtime_set_values;
use super::data_value_abi::{
    runtime_json_from_value, runtime_json_value, runtime_manifest_from_validated_value,
    runtime_manifest_from_value, runtime_manifest_value, runtime_typed_manifest_from_value,
    runtime_validated_manifest_value,
};
use super::{
    config_string_from_value, dec_ref, ok_result, reml_box_bool, reml_get_type_tag,
    reml_result_err_payload, reml_tuple_from, runtime_box_iter_values, runtime_box_string,
    runtime_build_guard_diagnostic_payload, runtime_collect_ptr_list, runtime_config_unit_payload,
    runtime_owned_list, runtime_owned_record, runtime_string_from_abi, Map_u002Eempty_map,
    RemlRecord, Set_u002Efrom_list, REML_TAG_ARRAY, REML_TAG_LIST, REML_TAG_RECORD,
};
use std::ffi::c_void;

use super::collections_map_abi::{runtime_map_entries, runtime_map_insert_owned_local};

#[export_name = "Manifest_u002Eload_manifest"]
pub extern "C" fn reml_runtime_manifest_load_manifest(path: *mut c_void) -> *mut c_void {
    let path = match unsafe { config_string_from_value(path) } {
        Ok(Some(path)) => path,
        Ok(None) => String::new(),
        Err(message) => {
            let diagnostic = crate::prelude::ensure::GuardDiagnostic {
                code: "manifest.decode.invalid",
                domain: "runtime",
                severity: crate::prelude::ensure::DiagnosticSeverity::Error,
                message: format!("manifest path decode failed: {message}"),
                notes: Vec::new(),
                extensions: serde_json::Map::new(),
                audit_metadata: serde_json::Map::new(),
            };
            return unsafe {
                reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
            };
        }
    };

    match crate::config::load_manifest(std::path::Path::new(&path)) {
        Ok(manifest) => ok_result(runtime_manifest_value(manifest)),
        Err(diagnostic) => unsafe {
            reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
        },
    }
}

unsafe fn runtime_manifest_effect_set(values: impl IntoIterator<Item = String>) -> *mut c_void {
    let values = values
        .into_iter()
        .map(|value| unsafe { runtime_box_string(&value) })
        .collect::<Vec<_>>();
    let list = unsafe { runtime_owned_list(values) };
    let set = Set_u002Efrom_list(list);
    unsafe { dec_ref(list) };
    set
}

unsafe fn runtime_manifest_signature_value(
    fallback_name: &str,
    value: &serde_json::Value,
) -> *mut c_void {
    let object = value.as_object();
    let name = object
        .and_then(|value| value.get("name"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or(fallback_name);
    let category = object
        .and_then(|value| value.get("category"))
        .and_then(serde_json::Value::as_str)
        .map_or(std::ptr::null_mut(), |value| unsafe {
            runtime_box_string(value)
        });
    let allows_effects = signature_strings(object, "allows_effects")
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let requires_capabilities = signature_strings(object, "requires_capabilities")
        .map(|value| unsafe { runtime_box_string(value) })
        .collect::<Vec<_>>();
    let bounds = object
        .and_then(|value| value.get("stage_bounds"))
        .and_then(serde_json::Value::as_object);
    let stage_bounds = unsafe { box_signature_stage_bounds(bounds) };
    let extra = unsafe { box_signature_extra(object) };
    unsafe {
        runtime_owned_record(vec![
            runtime_box_string(name),
            category,
            runtime_manifest_effect_set(allows_effects),
            runtime_owned_list(requires_capabilities),
            stage_bounds,
            extra,
        ])
    }
}

unsafe fn runtime_manifest_dsl_export_ref(
    value: &crate::config::manifest::DslExportRef,
) -> *mut c_void {
    let signature = value
        .signature
        .as_ref()
        .map_or(std::ptr::null_mut(), |signature| unsafe {
            runtime_manifest_signature_value(&value.name, signature)
        });
    unsafe { runtime_owned_record(vec![runtime_box_string(&value.name), signature]) }
}

unsafe fn runtime_manifest_dsl_entry(value: &crate::config::manifest::DslEntry) -> *mut c_void {
    let exports = value
        .exports
        .iter()
        .map(|value| unsafe { runtime_manifest_dsl_export_ref(value) })
        .collect::<Vec<_>>();
    let capabilities = value
        .capabilities
        .iter()
        .map(|value| unsafe { runtime_box_string(&value.0) })
        .collect::<Vec<_>>();
    unsafe {
        runtime_owned_record(vec![
            runtime_box_string(&value.entry.to_string_lossy()),
            runtime_owned_list(exports),
            runtime_box_string(&value.kind.to_string()),
            runtime_manifest_effect_set(value.expect_effects.iter().flatten().cloned()),
            reml_box_bool(u8::from(value.allow_prerelease)),
            runtime_owned_list(capabilities),
            value
                .summary
                .as_deref()
                .map_or(std::ptr::null_mut(), |value| runtime_box_string(value)),
        ])
    }
}

#[export_name = "Manifest_u002Evalidate_manifest"]
pub extern "C" fn reml_runtime_manifest_validate_manifest(manifest: *mut c_void) -> *mut c_void {
    let manifest = match unsafe { runtime_manifest_from_value(manifest) } {
        Ok(manifest) => manifest,
        Err(diagnostic) => {
            return unsafe {
                reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
            };
        }
    };

    match crate::config::validate_manifest(&manifest) {
        Ok(()) => ok_result(unsafe { runtime_config_unit_payload() }),
        Err(diagnostic) => unsafe {
            reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
        },
    }
}

#[export_name = "Manifest_u002Edeclared_effects"]
pub extern "C" fn reml_runtime_manifest_declared_effects(
    manifest: *mut c_void,
    dsl: *mut c_void,
) -> *mut c_void {
    let manifest = match unsafe { runtime_manifest_from_value(manifest) } {
        Ok(manifest) => manifest,
        Err(diagnostic) => {
            return unsafe {
                reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
            };
        }
    };
    let dsl = match unsafe { config_string_from_value(dsl) } {
        Ok(Some(dsl)) => dsl,
        _ => {
            let diagnostic = crate::prelude::ensure::GuardDiagnostic {
                code: "manifest.decode.invalid",
                domain: "runtime",
                severity: crate::prelude::ensure::DiagnosticSeverity::Error,
                message: "manifest DSL name decode failed".into(),
                notes: Vec::new(),
                extensions: serde_json::Map::new(),
                audit_metadata: serde_json::Map::new(),
            };
            return unsafe {
                reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
            };
        }
    };

    match crate::config::declared_effects(&manifest, &dsl) {
        Ok(effects) => ok_result(unsafe { runtime_manifest_effect_set(effects) }),
        Err(diagnostic) => unsafe {
            reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
        },
    }
}

#[export_name = "reml_std_encode_manifest_declared_effects_v1"]
pub extern "C" fn reml_std_encode_manifest_declared_effects_v1(
    manifest: *mut c_void,
    dsl: *mut c_void,
) -> *mut c_void {
    reml_runtime_manifest_declared_effects(manifest, dsl)
}

#[export_name = "Manifest_u002Eupdate_dsl_signature"]
pub extern "C" fn reml_runtime_manifest_update_dsl_signature(
    manifest: *mut c_void,
    dsl: crate::parse::ffi::reml_string_t,
    _signature: *mut c_void,
) -> *mut c_void {
    let manifest_value = match unsafe { runtime_manifest_from_value(manifest) } {
        Ok(manifest) => manifest,
        Err(_) => return std::ptr::null_mut(),
    };
    let dsl = unsafe { runtime_string_from_abi(dsl) };
    if crate::config::declared_effects(&manifest_value, &dsl).is_err() {
        return std::ptr::null_mut();
    }
    runtime_manifest_value(manifest_value)
}

fn runtime_project_stage(value: &str) -> crate::config::manifest::ProjectStage {
    use crate::config::manifest::ProjectStage;
    match value {
        "experimental" => ProjectStage::Experimental,
        "beta" => ProjectStage::Beta,
        "stable" => ProjectStage::Stable,
        other => ProjectStage::Unknown(other.to_owned()),
    }
}

unsafe fn runtime_decode_dsl_stage_bounds(
    value: *mut c_void,
) -> Result<Option<crate::config::manifest::DslSignatureStageBounds>, String> {
    if value.is_null() {
        return Ok(None);
    }
    if unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return Err("manifest DSL stage bounds are not a record".into());
    }
    let record = unsafe { &*(value as *const RemlRecord) };
    if record.field_count != 3 || record.values.is_null() {
        return Err("manifest DSL stage bounds have invalid layout".into());
    }
    let stage = |index| -> Result<Option<crate::config::manifest::ProjectStage>, String> {
        unsafe { config_string_from_value(*record.values.add(index)) }
            .map(|value| value.map(|value| runtime_project_stage(&value)))
    };
    Ok(Some(crate::config::manifest::DslSignatureStageBounds {
        // The backend orders record payload fields lexicographically by name.
        minimum: stage(2)?,
        maximum: stage(1)?,
        current: stage(0)?,
    }))
}

pub(super) unsafe fn runtime_decode_dsl_export_signature(
    value: *mut c_void,
) -> Result<crate::config::manifest::DslExportSignature, String> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return Err("manifest DSL signature is not a record".into());
    }
    let record = unsafe { &*(value as *const RemlRecord) };
    if record.field_count != 6 || record.values.is_null() {
        return Err("manifest DSL signature has invalid layout".into());
    }
    let field = |index| unsafe { *record.values.add(index) };
    // Compiled DslExportSignature record order.
    // allows_effects, category, extra, name, requires_capabilities, stage_bounds.
    let name = unsafe { config_string_from_value(field(3)) }?
        .ok_or_else(|| "manifest DSL signature name is null".to_string())?;
    let category = unsafe { config_string_from_value(field(1)) }?;
    let allows_effects = unsafe { decode_signature_effects(field(0)) }?;
    let requires_capabilities = unsafe { decode_signature_capabilities(field(4)) }?;
    let stage_bounds = unsafe { runtime_decode_dsl_stage_bounds(field(5)) }?;
    let extra = unsafe { decode_signature_extra(field(2)) }?;
    Ok(crate::config::manifest::DslExportSignature {
        name,
        category,
        allows_effects,
        requires_capabilities,
        stage_bounds,
        extra,
    })
}

#[export_name = "reml_std_encode_manifest_load_manifest_v1"]
pub extern "C" fn reml_std_encode_manifest_load_manifest_v1(path: *mut c_void) -> *mut c_void {
    reml_runtime_manifest_load_manifest(path)
}

#[export_name = "reml_std_encode_manifest_validate_manifest_v1"]
pub extern "C" fn reml_std_encode_manifest_validate_manifest_v1(
    manifest: *mut c_void,
) -> *mut c_void {
    let manifest = match unsafe { runtime_typed_manifest_from_value(manifest) } {
        Ok(manifest) => manifest,
        Err(diagnostic) => unsafe {
            return reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic));
        },
    };
    match crate::config::validate_manifest(&manifest) {
        Ok(()) => ok_result(unsafe { runtime_config_unit_payload() }),
        Err(diagnostic) => unsafe {
            reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
        },
    }
}

#[no_mangle]
pub extern "C" fn reml_std_encode_manifest_prepare_manifest_v1(
    manifest: *mut c_void,
) -> *mut c_void {
    match unsafe { runtime_typed_manifest_from_value(manifest) }
        .and_then(crate::config::prepare_manifest)
    {
        Ok(manifest) => ok_result(runtime_validated_manifest_value(manifest)),
        Err(diagnostic) => unsafe {
            reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
        },
    }
}

#[no_mangle]
pub extern "C" fn reml_std_encode_manifest_as_manifest_v1(validated: *mut c_void) -> *mut c_void {
    unsafe { runtime_manifest_from_validated_value(validated) }
        .map_or(std::ptr::null_mut(), runtime_manifest_value)
}

#[export_name = "reml_std_encode_manifest_update_dsl_signature_v1"]
pub extern "C" fn reml_std_encode_manifest_update_dsl_signature_v1(
    manifest: *mut c_void,
    dsl: *mut c_void,
    signature: *mut c_void,
) -> *mut c_void {
    let Ok(manifest) = (unsafe { runtime_typed_manifest_from_value(manifest) }) else {
        return std::ptr::null_mut();
    };
    let Ok(Some(dsl)) = (unsafe { config_string_from_value(dsl) }) else {
        return std::ptr::null_mut();
    };
    let Ok(signature) = (unsafe { runtime_decode_dsl_export_signature(signature) }) else {
        return std::ptr::null_mut();
    };
    match crate::config::update_dsl_signature(manifest, dsl, signature) {
        Ok(manifest) => runtime_manifest_value(manifest),
        Err(_) => std::ptr::null_mut(),
    }
}

#[export_name = "Manifest_u002Eiter_dsl"]
pub extern "C" fn reml_runtime_manifest_iter_dsl(manifest: *mut c_void) -> *mut c_void {
    let manifest_value = match unsafe { runtime_manifest_from_value(manifest) } {
        Ok(manifest) => manifest,
        Err(_) => return runtime_box_iter_values(Vec::new()),
    };

    let values = crate::config::iter_dsl(&manifest_value)
        .map(|(dsl, entry)| {
            let key = unsafe { runtime_box_string(dsl) };
            let value = unsafe { runtime_manifest_dsl_entry(entry) };
            let mut fields = [key, value];
            let tuple = unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) };
            unsafe {
                dec_ref(key);
                dec_ref(value);
            }
            tuple
        })
        .collect::<Vec<_>>();
    runtime_box_iter_values(values)
}

#[export_name = "reml_std_encode_manifest_iter_dsl_v1"]
pub extern "C" fn reml_std_encode_manifest_iter_dsl_v1(manifest: *mut c_void) -> *mut c_void {
    reml_runtime_manifest_iter_dsl(manifest)
}
fn signature_strings<'a>(
    object: Option<&'a serde_json::Map<String, serde_json::Value>>,
    key: &str,
) -> impl Iterator<Item = &'a str> {
    object
        .and_then(|value| value.get(key))
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
}

unsafe fn box_signature_stage_bounds(
    bounds: Option<&serde_json::Map<String, serde_json::Value>>,
) -> *mut c_void {
    bounds.map_or(std::ptr::null_mut(), |bounds| unsafe {
        runtime_owned_record(vec![
            bounds
                .get("minimum")
                .and_then(serde_json::Value::as_str)
                .map_or(std::ptr::null_mut(), |value| runtime_box_string(value)),
            bounds
                .get("maximum")
                .and_then(serde_json::Value::as_str)
                .map_or(std::ptr::null_mut(), |value| runtime_box_string(value)),
            bounds
                .get("current")
                .and_then(serde_json::Value::as_str)
                .map_or(std::ptr::null_mut(), |value| runtime_box_string(value)),
        ])
    })
}

unsafe fn box_signature_extra(
    object: Option<&serde_json::Map<String, serde_json::Value>>,
) -> *mut c_void {
    let mut extra = unsafe { Map_u002Eempty_map() };
    if let Some(object) = object {
        for (key, value) in object.iter().filter(|(key, _)| {
            !matches!(
                key.as_str(),
                "name" | "category" | "allows_effects" | "requires_capabilities" | "stage_bounds"
            )
        }) {
            extra = unsafe {
                runtime_map_insert_owned_local(
                    extra,
                    runtime_box_string(key),
                    runtime_json_value(crate::data::json::Json::from_serde(value.clone())),
                )
            };
        }
    }
    extra
}

unsafe fn decode_signature_effects(value: *mut c_void) -> Result<Vec<String>, String> {
    let effect_values = unsafe { runtime_set_values(value) }
        .ok_or_else(|| "manifest DSL signature effects are not a Set".to_string())?;
    let allows_effects = effect_values
        .iter()
        .map(|value| unsafe { config_string_from_value(*value) })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|value| value.ok_or_else(|| "manifest DSL signature effect is null".to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(allows_effects)
}

unsafe fn decode_signature_capabilities(
    value: *mut c_void,
) -> Result<Vec<crate::config::CapabilityId>, String> {
    if !value.is_null()
        && !matches!(
            unsafe { reml_get_type_tag(value) },
            REML_TAG_LIST | REML_TAG_ARRAY
        )
    {
        return Err("manifest DSL signature capabilities are not a List".into());
    }
    let requires_capabilities = unsafe { runtime_collect_ptr_list(value) }
        .into_iter()
        .map(|value| unsafe { config_string_from_value(value) })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|value| {
            value
                .map(crate::config::CapabilityId)
                .ok_or_else(|| "manifest DSL signature capability is null".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(requires_capabilities)
}

unsafe fn decode_signature_extra(
    value: *mut c_void,
) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let mut extra = serde_json::Map::new();
    let entries = unsafe { runtime_map_entries(value) }
        .ok_or_else(|| "manifest DSL signature extra is not a Map".to_string())?;
    for (key, value) in entries {
        let key = unsafe { config_string_from_value(key) }?
            .ok_or_else(|| "manifest DSL signature extra key is null".to_string())?;
        let value = unsafe { runtime_json_from_value(value) }
            .ok_or_else(|| "manifest DSL signature extra value is not Json".to_string())?;
        extra.insert(key, value.as_serde().clone());
    }
    Ok(extra)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config_string_from_value, reml_box_i64};
    use serde_json::{json, Value};

    fn signature_projection(value: *mut c_void) -> Value {
        let record = unsafe { &*(value as *const RemlRecord) };
        assert_eq!(record.field_count, 6);
        let fields = unsafe { std::slice::from_raw_parts(record.values, 6) };
        let strings = |values: Vec<*mut c_void>| {
            values
                .into_iter()
                .map(|value| unsafe { config_string_from_value(value) }.unwrap())
                .collect::<Vec<_>>()
        };
        let bounds = if fields[4].is_null() {
            Value::Null
        } else {
            let bounds = unsafe { &*(fields[4] as *const RemlRecord) };
            assert_eq!(bounds.field_count, 3);
            json!(strings(
                unsafe { std::slice::from_raw_parts(bounds.values, 3) }.to_vec()
            ))
        };
        let extra = unsafe { runtime_map_entries(fields[5]) }
            .unwrap()
            .into_iter()
            .map(|(key, value)| {
                (
                    unsafe { config_string_from_value(key) }.unwrap().unwrap(),
                    unsafe { runtime_json_from_value(value) }
                        .unwrap()
                        .as_serde()
                        .clone(),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        json!({"name":unsafe { config_string_from_value(fields[0]) }.unwrap(), "category":unsafe { config_string_from_value(fields[1]) }.unwrap(), "effects":strings(unsafe { runtime_set_values(fields[2]) }.unwrap().to_vec()), "capabilities":strings(unsafe { runtime_collect_ptr_list(fields[3]) }), "bounds":bounds, "extra":extra})
    }

    #[test]
    fn manifest_signature_preserves_fallback_filtering_field_order_and_ownership() {
        for (input, expected) in [
            (
                Value::Null,
                json!({"name":"fallback","category":null,"effects":[],"capabilities":[],"bounds":null,"extra":{}}),
            ),
            (
                json!({"name":1,"category":false,"allows_effects":["config",null,9],"requires_capabilities":["net",false,"net"],"stage_bounds":{"minimum":"stable","maximum":"beta","current":"experimental"},"x":null}),
                json!({"name":"fallback","category":null,"effects":["config"],"capabilities":["net","net"],"bounds":["stable","beta","experimental"],"extra":{"x":null}}),
            ),
        ] {
            let value = unsafe { runtime_manifest_signature_value("fallback", &input) };
            drop(input);
            unsafe {
                crate::inc_ref(value);
                dec_ref(value);
            }
            assert_eq!(signature_projection(value), expected);
            unsafe { dec_ref(value) };
        }
    }

    fn compiled_signature_fields() -> Vec<*mut c_void> {
        unsafe {
            vec![
                runtime_manifest_effect_set(["config".to_owned()]),
                std::ptr::null_mut(),
                Map_u002Eempty_map(),
                runtime_box_string("name"),
                runtime_owned_list(vec![runtime_box_string("net")]),
                runtime_owned_record(vec![
                    runtime_box_string("experimental"),
                    runtime_box_string("stable"),
                    runtime_box_string("beta"),
                ]),
            ]
        }
    }

    #[test]
    fn compiled_manifest_signature_preserves_check_precedence_and_stage_order() {
        let signature = unsafe { runtime_owned_record(compiled_signature_fields()) };
        let decoded = unsafe { runtime_decode_dsl_export_signature(signature) }.unwrap();
        unsafe { dec_ref(signature) };
        assert_eq!(decoded.name, "name");
        assert_eq!(decoded.allows_effects, ["config"]);
        assert_eq!(decoded.requires_capabilities[0].0, "net");
        let bounds = decoded.stage_bounds.unwrap();
        assert!(matches!(
            bounds.minimum,
            Some(crate::config::manifest::ProjectStage::Beta)
        ));
        assert!(matches!(
            bounds.maximum,
            Some(crate::config::manifest::ProjectStage::Stable)
        ));
        assert!(matches!(
            bounds.current,
            Some(crate::config::manifest::ProjectStage::Experimental)
        ));
        for (index, error) in [
            (0, "manifest DSL signature effects are not a Set"),
            (1, "value is not a string"),
            (2, "manifest DSL signature extra is not a Map"),
            (3, "value is not a string"),
            (4, "manifest DSL signature capabilities are not a List"),
            (5, "manifest DSL stage bounds are not a record"),
        ] {
            let mut fields = compiled_signature_fields();
            unsafe { dec_ref(fields[index]) };
            fields[index] = unsafe { reml_box_i64(1) };
            let signature = unsafe { runtime_owned_record(fields) };
            assert_eq!(
                unsafe { runtime_decode_dsl_export_signature(signature) }.unwrap_err(),
                error
            );
            unsafe { dec_ref(signature) };
        }
        let mut fields = compiled_signature_fields();
        unsafe {
            dec_ref(fields[3]);
            dec_ref(fields[0]);
        }
        fields[3] = std::ptr::null_mut();
        fields[0] = unsafe { reml_box_i64(1) };
        let signature = unsafe { runtime_owned_record(fields) };
        assert_eq!(
            unsafe { runtime_decode_dsl_export_signature(signature) }.unwrap_err(),
            "manifest DSL signature name is null"
        );
        unsafe { dec_ref(signature) };
    }
}
