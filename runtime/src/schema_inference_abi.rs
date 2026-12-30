//! Schema mapping, statistics updates, and inference auditing ABI.
use super::data_value_abi::{runtime_data_error_value, runtime_json_from_value};
use super::schema_abi::{
    runtime_column_stats_arc_clone, runtime_column_stats_into_ptr,
    runtime_column_stats_result_owner, runtime_schema_arc_clone, runtime_schema_into_ptr,
    runtime_schema_result_owner, RuntimeColumnStatsHandle, RuntimeSchemaHandle,
};
use super::{
    config_string_from_value, dec_ref, reml_get_type_tag, reml_result_err_payload,
    reml_result_ok_payload, runtime_box_string, runtime_build_guard_diagnostic_payload,
    runtime_iter_values_from_input, RemlRecord, REML_TAG_RECORD,
};
use crate::data::schema_mapping::{parse_pairs, validate_fields};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

#[export_name = "reml_std_encode_schema_merge_stats_v1"]
pub extern "C" fn reml_std_encode_schema_merge_stats_v1(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    let Some(left) = (unsafe { runtime_column_stats_arc_clone(left) }) else {
        return std::ptr::null_mut();
    };
    let Some(right) = (unsafe { runtime_column_stats_arc_clone(right) }) else {
        return std::ptr::null_mut();
    };
    runtime_column_stats_into_ptr(RuntimeColumnStatsHandle {
        value: crate::data::merge_stats(left.value.clone(), right.value.clone()),
    })
}

#[export_name = "reml_std_encode_schema_update_stats_v1"]
pub extern "C" fn reml_std_encode_schema_update_stats_v1(
    column: *mut c_void,
    values: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let Some(column) = (unsafe { runtime_column_stats_arc_clone(column) }) else {
            unsafe { dec_ref(values) };
            return std::ptr::null_mut();
        };
        let Some(items) = (unsafe { runtime_iter_values_from_input(values) }) else {
            unsafe { dec_ref(values) };
            return std::ptr::null_mut();
        };
        if crate::callback::panicked() {
            unsafe { dec_ref(values) };
            return std::ptr::null_mut();
        }
        let mut decoded = Vec::with_capacity(items.len());
        for item in items {
            let Some(json) = (unsafe { runtime_json_from_value(item) }) else {
                unsafe { dec_ref(values) };
                return std::ptr::null_mut();
            };
            decoded.push(json.as_serde().clone());
        }
        unsafe { dec_ref(values) };
        match crate::data::update_stats(column.value.clone(), decoded) {
            Ok(value) => {
                let stats = runtime_column_stats_into_ptr(RuntimeColumnStatsHandle { value });
                unsafe { reml_result_ok_payload(runtime_column_stats_result_owner(stats)) }
            }
            Err(diagnostic) => unsafe {
                reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
            },
        }
    })
}

pub(super) fn runtime_mapping_error(code: &str) -> *mut c_void {
    unsafe { crate::runtime_owned_record(vec![runtime_box_string(code)]) }
}

#[derive(Default)]
struct InferenceAuditState {
    presence: BTreeMap<String, usize>,
    null_fields: BTreeSet<String>,
    integral_fields: BTreeSet<String>,
    decimal_fields: BTreeSet<String>,
    enum_candidates: BTreeMap<String, BTreeSet<String>>,
    object_count: usize,
}

fn collect_inference_observations(state: &mut InferenceAuditState, samples: &[Value]) {
    for sample in samples {
        let Value::Object(fields) = sample else {
            continue;
        };
        state.object_count += 1;
        for (name, value) in fields {
            observe_inference_field(state, name, value);
        }
    }
}

fn observe_inference_field(state: &mut InferenceAuditState, name: &str, value: &Value) {
    *state.presence.entry(name.to_owned()).or_default() += 1;
    match value {
        Value::Null => {
            state.null_fields.insert(name.to_owned());
        }
        Value::Number(number) if number.is_i64() || number.is_u64() => {
            state.integral_fields.insert(name.to_owned());
        }
        Value::Number(_) => {
            state.decimal_fields.insert(name.to_owned());
        }
        Value::String(value) => {
            let candidates = state.enum_candidates.entry(name.to_owned()).or_default();
            if candidates.len() <= 16 {
                candidates.insert(value.clone());
            }
        }
        _ => {}
    }
}

fn inference_nullability(
    presence: &BTreeMap<String, usize>,
    null_fields: &BTreeSet<String>,
    object_count: usize,
) -> Vec<Value> {
    presence
        .iter()
        .filter(|(name, count)| **count < object_count || null_fields.contains(*name))
        .map(|(name, _)| Value::String(name.clone()))
        .collect()
}

fn inference_numeric_promotions(
    integral_fields: &BTreeSet<String>,
    decimal_fields: &BTreeSet<String>,
) -> Vec<Value> {
    integral_fields
        .intersection(decimal_fields)
        .cloned()
        .map(Value::String)
        .collect()
}

fn inference_enum_candidates(
    enum_candidates: BTreeMap<String, BTreeSet<String>>,
) -> serde_json::Map<String, Value> {
    enum_candidates
        .into_iter()
        .filter(|(_, values)| !values.is_empty() && values.len() <= 16)
        .map(|(name, values)| {
            (
                name,
                Value::Array(values.into_iter().map(Value::String).collect()),
            )
        })
        .collect()
}

fn inference_audit_envelope(
    status: &str,
    sample_count: usize,
    field_count: usize,
    error_code: Option<&str>,
    nullability: Vec<Value>,
    numeric_promotions: Vec<Value>,
    enum_candidates: serde_json::Map<String, Value>,
) -> crate::audit::AuditEnvelope {
    let mut envelope = crate::audit::AuditEnvelope::new();
    envelope.capability = Some("audit".into());
    envelope.insert_metadata("event.kind", Value::String("data.schema.infer".into()));
    envelope.insert_metadata("event.domain", Value::String("std.encode".into()));
    envelope.insert_metadata("inference.status", Value::String(status.into()));
    envelope.insert_metadata(
        "inference.observed_samples",
        Value::Number(sample_count.into()),
    );
    envelope.insert_metadata(
        "inference.inferred_fields",
        Value::Number(field_count.into()),
    );
    envelope.insert_metadata(
        "data.inference.sample_count",
        Value::Number(sample_count.into()),
    );
    envelope.insert_metadata("data.inference.nullability", Value::Array(nullability));
    envelope.insert_metadata(
        "data.inference.numeric_promotions",
        Value::Array(numeric_promotions),
    );
    envelope.insert_metadata(
        "data.inference.enum_candidates",
        Value::Object(enum_candidates),
    );
    if let Some(code) = error_code {
        envelope.insert_metadata("inference.error_code", Value::String(code.into()));
    }
    envelope
}

fn publish_inference_audit(envelope: crate::audit::AuditEnvelope) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut event = crate::audit::AuditEvent::new(timestamp, envelope);
    event.category = Some("std.encode".into());
    crate::capability::registry::CapabilityRegistry::registry().record_audit_event(event);
}

fn record_encode_infer_audit(
    status: &str,
    samples: &[Value],
    field_count: usize,
    error_code: Option<&str>,
) {
    let mut state = InferenceAuditState::default();
    collect_inference_observations(&mut state, samples);
    let InferenceAuditState {
        presence,
        null_fields,
        integral_fields,
        decimal_fields,
        enum_candidates,
        object_count,
    } = state;
    let nullability = inference_nullability(&presence, &null_fields, object_count);
    let numeric_promotions = inference_numeric_promotions(&integral_fields, &decimal_fields);
    let enum_candidates = inference_enum_candidates(enum_candidates);
    let envelope = inference_audit_envelope(
        status,
        samples.len(),
        field_count,
        error_code,
        nullability,
        numeric_promotions,
        enum_candidates,
    );
    publish_inference_audit(envelope);
}

#[export_name = "reml_std_encode_schema_map_schema_v1"]
pub extern "C" fn reml_std_encode_schema_map_schema_v1(
    from_schema: *mut c_void,
    to_schema: *mut c_void,
    mapping: *mut c_void,
) -> *mut c_void {
    let Some(from_schema) = (unsafe { runtime_schema_arc_clone(from_schema) }) else {
        return unsafe {
            reml_result_err_payload(runtime_mapping_error("data.schema.mapping.invalid_from"))
        };
    };
    let Some(to_schema) = (unsafe { runtime_schema_arc_clone(to_schema) }) else {
        return unsafe {
            reml_result_err_payload(runtime_mapping_error("data.schema.mapping.invalid_to"))
        };
    };
    let description = match unsafe { mapping_description(mapping) } {
        Ok(description) => description,
        Err(code) => return unsafe { reml_result_err_payload(runtime_mapping_error(code)) },
    };
    let pairs = match parse_pairs(&description) {
        Ok(pairs) => pairs,
        Err(code) => {
            return unsafe { reml_result_err_payload(runtime_mapping_error(code)) };
        }
    };
    if let Err(code) = validate_fields(&from_schema.value, &to_schema.value, &pairs) {
        return unsafe { reml_result_err_payload(runtime_mapping_error(code)) };
    }
    let mapped = runtime_schema_into_ptr(RuntimeSchemaHandle::new(to_schema.value.clone()));
    unsafe { reml_result_ok_payload(runtime_schema_result_owner(mapped)) }
}

#[export_name = "reml_std_encode_schema_infer_schema_v1"]
pub extern "C" fn reml_std_encode_schema_infer_schema_v1(samples: *mut c_void) -> *mut c_void {
    crate::callback::propagating(|| {
        let Some(values) = (unsafe { runtime_iter_values_from_input(samples) }) else {
            unsafe { dec_ref(samples) };
            record_encode_infer_audit("error", &[], 0, Some("data.infer.invalid_samples"));
            return std::ptr::null_mut();
        };
        if crate::callback::panicked() {
            unsafe { dec_ref(samples) };
            return std::ptr::null_mut();
        }
        let mut decoded = Vec::with_capacity(values.len());
        for value in values {
            let Some(value) = (unsafe { runtime_json_from_value(value) }) else {
                unsafe { dec_ref(samples) };
                record_encode_infer_audit("error", &decoded, 0, Some("data.infer.invalid_sample"));
                return std::ptr::null_mut();
            };
            decoded.push(value.as_serde().clone());
        }
        unsafe { dec_ref(samples) };
        match crate::data::infer_schema("InferredSchema", decoded.clone()) {
            Ok(schema) => {
                record_encode_infer_audit("ok", &decoded, schema.fields.len(), None);
                unsafe {
                    let schema = runtime_schema_into_ptr(RuntimeSchemaHandle::new(schema));
                    reml_result_ok_payload(runtime_schema_result_owner(schema))
                }
            }
            Err(error) => {
                record_encode_infer_audit("error", &decoded, 0, Some(error.code));
                let violation = unsafe { runtime_box_string(error.code) };
                let error = runtime_data_error_value(violation);
                unsafe { dec_ref(violation) };
                unsafe { reml_result_err_payload(error) }
            }
        }
    })
}
pub(super) unsafe fn mapping_description(mapping: *mut c_void) -> Result<String, &'static str> {
    if mapping.is_null() || unsafe { reml_get_type_tag(mapping) } != REML_TAG_RECORD {
        return Err("data.schema.mapping.invalid_descriptor");
    }
    let record = unsafe { &*(mapping as *const RemlRecord) };
    if record.field_count != 1 || record.values.is_null() {
        return Err("data.schema.mapping.invalid_descriptor");
    }
    Ok(unsafe { config_string_from_value(*record.values) }
        .ok()
        .flatten()
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn schema_mapping_preserves_syntax_and_duplicate_check_precedence() {
        assert_eq!(
            parse_pairs(" a -> x , b -> y ").unwrap(),
            [("a", "x"), ("b", "y")]
        );
        for input in ["", "a", "->b", "a->", "a->b->c", "a->b,"] {
            assert_eq!(
                parse_pairs(input),
                Err("data.schema.mapping.invalid_syntax")
            );
        }
        for input in ["a->x,a->y", "a->x,b->x", "a->x,a->y,invalid"] {
            assert_eq!(
                parse_pairs(input),
                Err("data.schema.mapping.duplicate_field")
            );
        }
    }

    fn last_inference_metadata() -> serde_json::Map<String, Value> {
        let events =
            crate::capability::registry::CapabilityRegistry::registry().capability_checks();
        let event = events
            .iter()
            .rev()
            .find(|event| event.event_kind() == Some("data.schema.infer"))
            .unwrap();
        assert_eq!(event.category.as_deref(), Some("std.encode"));
        assert_eq!(event.envelope.capability.as_deref(), Some("audit"));
        event.envelope.metadata.clone()
    }

    #[test]
    fn schema_inference_audit_handles_nonobjects_null_numeric_promotion_and_enum_limits() {
        let samples = [
            json!({"n":null,"num":1,"enum":"x"}),
            json!({"num":1.5,"enum":"y"}),
            json!(false),
        ];
        record_encode_infer_audit("ok", &samples, 3, None);
        let metadata = last_inference_metadata();
        assert_eq!(metadata["inference.observed_samples"], json!(3));
        assert_eq!(metadata["inference.inferred_fields"], json!(3));
        assert_eq!(metadata["data.inference.sample_count"], json!(3));
        assert_eq!(metadata["data.inference.nullability"], json!(["n"]));
        assert_eq!(
            metadata["data.inference.numeric_promotions"],
            json!(["num"])
        );
        assert_eq!(
            metadata["data.inference.enum_candidates"],
            json!({"enum":["x","y"]})
        );
        assert_eq!(metadata["inference.status"], json!("ok"));
        assert_eq!(metadata["event.domain"], json!("std.encode"));
        assert!(!metadata.contains_key("inference.error_code"));
        let samples = (0..17)
            .map(|n| json!({"big":n.to_string(),"small":(n%16).to_string()}))
            .collect::<Vec<_>>();
        record_encode_infer_audit("error", &samples, 0, Some("data.infer.test"));
        let metadata = last_inference_metadata();
        let candidates = metadata["data.inference.enum_candidates"]
            .as_object()
            .unwrap();
        assert!(!candidates.contains_key("big"));
        assert_eq!(candidates["small"].as_array().unwrap().len(), 16);
        assert_eq!(metadata["inference.error_code"], json!("data.infer.test"));
    }
}
