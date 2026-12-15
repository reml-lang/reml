//! ABI construction, validation, and pure projection for type reference, field, and schema diff payloads.
#[cfg(test)]
use super::{
    config_bool_from_value, config_string_from_value, net_field_ptr, reml_get_type_tag,
    runtime_collect_ptr_list, RemlRecord, REML_TAG_LIST, REML_TAG_RECORD,
};
use super::{reml_box_bool, runtime_box_string};
use super::{runtime_box_option_string, runtime_owned_list, runtime_owned_record};
#[cfg(test)]
use std::collections::BTreeSet;
use std::ffi::c_void;

pub(super) const RUNTIME_TYPE_REF_SCHEMA_VERSION: &str = "reml.std.encode.type-ref/1";

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RuntimeTypeRefPayload {
    schema_version: String,
    data_type: crate::data::SchemaDataType,
}

pub(super) fn runtime_box_schema_data_type(data_type: &crate::data::SchemaDataType) -> *mut c_void {
    let payload = RuntimeTypeRefPayload {
        schema_version: RUNTIME_TYPE_REF_SCHEMA_VERSION.to_string(),
        data_type: data_type.clone(),
    };
    let encoded = serde_json::to_string(&payload)
        .expect("SchemaDataType backed by serde_json::Value must serialize");
    unsafe { runtime_owned_record(vec![runtime_box_string(&encoded)]) }
}

#[cfg(test)]
pub(super) unsafe fn runtime_decode_schema_data_type_payload(
    value: *mut c_void,
) -> Result<crate::data::SchemaDataType, String> {
    if value.is_null() {
        return Err("data.schema.type_ref_payload_null".into());
    }
    match unsafe { reml_get_type_tag(value) } {
        REML_TAG_RECORD => {
            let record = unsafe { &*(value as *const RemlRecord) };
            if record.field_count != 1 || record.values.is_null() {
                return Err("data.schema.type_ref_payload_shape".into());
            }
            let encoded = unsafe { config_string_from_value(*record.values) }?
                .ok_or_else(|| "data.schema.type_ref_payload_null_json".to_string())?;
            let payload: RuntimeTypeRefPayload = serde_json::from_str(&encoded)
                .map_err(|error| format!("data.schema.invalid_type_ref_payload: {error}"))?;
            if payload.schema_version != RUNTIME_TYPE_REF_SCHEMA_VERSION {
                return Err(format!(
                    "data.schema.unsupported_type_ref_version: {}",
                    payload.schema_version
                ));
            }
            Ok(payload.data_type)
        }
        _ => Err("data.schema.type_ref_payload_type".into()),
    }
}

fn runtime_box_schema_field(field: &crate::data::Field) -> *mut c_void {
    let values = vec![
        runtime_box_schema_data_type(&field.data_type),
        runtime_box_option_string(field.description.as_deref()),
        unsafe { runtime_box_string(&field.name) },
        unsafe { reml_box_bool(if field.required { 1 } else { 0 }) },
    ];
    unsafe { runtime_owned_record(values) }
}

fn runtime_box_field_attribute(attribute: &crate::data::schema::FieldAttribute) -> *mut c_void {
    let label = match attribute {
        crate::data::schema::FieldAttribute::DataType => "data_type",
        crate::data::schema::FieldAttribute::Required => "required",
        crate::data::schema::FieldAttribute::Description => "description",
        crate::data::schema::FieldAttribute::DefaultValue => "default_value",
        crate::data::schema::FieldAttribute::Examples => "examples",
        crate::data::schema::FieldAttribute::Rules => "rules",
        crate::data::schema::FieldAttribute::Metadata => "metadata",
    };
    unsafe { runtime_box_string(label) }
}

#[cfg(test)]
pub(super) fn runtime_field_attribute_from_descriptor(
    descriptor: &str,
) -> Result<crate::data::schema::FieldAttribute, String> {
    match descriptor.trim().to_ascii_lowercase().as_str() {
        "data_type" => Ok(crate::data::schema::FieldAttribute::DataType),
        "required" => Ok(crate::data::schema::FieldAttribute::Required),
        "description" => Ok(crate::data::schema::FieldAttribute::Description),
        "default_value" => Ok(crate::data::schema::FieldAttribute::DefaultValue),
        "examples" => Ok(crate::data::schema::FieldAttribute::Examples),
        "rules" => Ok(crate::data::schema::FieldAttribute::Rules),
        "metadata" => Ok(crate::data::schema::FieldAttribute::Metadata),
        _ => Err(format!("data.schema.invalid_field_attribute: {descriptor}")),
    }
}

#[cfg(test)]
unsafe fn runtime_decode_schema_field_payload(
    value: *mut c_void,
) -> Result<crate::data::Field, String> {
    if value.is_null() {
        return Err("schema field payload is null".into());
    }
    if unsafe { reml_get_type_tag(value) } == REML_TAG_RECORD {
        let data_type =
            unsafe { runtime_decode_schema_data_type_payload(net_field_ptr(value, 0)) }?;
        let description = unsafe { config_string_from_value(net_field_ptr(value, 1)) }?;
        let name = unsafe { config_string_from_value(net_field_ptr(value, 2)) }?
            .ok_or_else(|| "schema field name is null".to_string())?;
        let required = unsafe { config_bool_from_value(net_field_ptr(value, 3)) }?;
        let mut builder = crate::data::Field::builder(name, data_type).required(required);
        if let Some(description) = description {
            builder = builder.description(description);
        }
        return Ok(builder.finish());
    }
    let item = unsafe { config_string_from_value(value) }?
        .ok_or_else(|| "schema diff field payload is null".to_string())?;
    serde_json::from_str::<crate::data::Field>(&item)
        .map_err(|err| format!("schema diff field payload is not valid json: {err}"))
}

#[cfg(test)]
unsafe fn runtime_decode_field_change_payload(
    value: *mut c_void,
) -> Result<crate::data::schema::FieldChange, String> {
    if value.is_null() {
        return Err("schema diff changed payload is null".into());
    }
    if unsafe { reml_get_type_tag(value) } == REML_TAG_RECORD {
        let name = unsafe { config_string_from_value(net_field_ptr(value, 0)) }?
            .ok_or_else(|| "schema diff changed name is null".to_string())?;
        let previous = unsafe { runtime_decode_schema_field_payload(net_field_ptr(value, 1)) }?;
        let current = unsafe { runtime_decode_schema_field_payload(net_field_ptr(value, 2)) }?;
        let attrs_value = net_field_ptr(value, 3);
        let mut attributes = BTreeSet::new();
        for item in unsafe { decode_diff_list(attrs_value) }? {
            let item = unsafe { config_string_from_value(item) }?
                .ok_or_else(|| "schema diff changed attribute is null".to_string())?;
            attributes.insert(runtime_field_attribute_from_descriptor(&item)?);
        }
        return Ok(crate::data::schema::FieldChange {
            name,
            previous,
            current,
            attributes,
        });
    }
    let item = unsafe { config_string_from_value(value) }?
        .ok_or_else(|| "schema diff changed payload is null".to_string())?;
    serde_json::from_str::<crate::data::schema::FieldChange>(&item)
        .map_err(|err| format!("schema diff changed payload is not valid json: {err}"))
}

pub(super) fn runtime_change_set_from_schema_pair(
    old: &crate::data::Schema,
    new: &crate::data::Schema,
) -> crate::data::ChangeSet {
    let diff = crate::data::Schema::diff(old, new);
    let mut entries = Vec::new();
    for field in diff.added {
        entries.push(added_field_entry(&field));
    }
    for field in diff.removed {
        entries.push(removed_field_entry(&field));
    }
    for changed in diff.changed {
        entries.push(changed_field_entry(&changed));
    }
    crate::data::ChangeSet::from_entries(entries)
}

fn added_field_entry(field: &crate::data::Field) -> crate::data::ChangeEntry {
    let current = serde_json::to_value(field).expect("schema added field should serialize to json");
    crate::data::ChangeEntry::added(vec!["fields".into(), field.name.clone()], current)
}

fn removed_field_entry(field: &crate::data::Field) -> crate::data::ChangeEntry {
    let previous =
        serde_json::to_value(field).expect("schema removed field should serialize to json");
    crate::data::ChangeEntry::removed(vec!["fields".into(), field.name.clone()], previous)
}

fn changed_field_entry(changed: &crate::data::schema::FieldChange) -> crate::data::ChangeEntry {
    let previous = serde_json::to_value(&changed.previous)
        .expect("schema changed field previous value should serialize to json");
    let current = serde_json::to_value(&changed.current)
        .expect("schema changed field current value should serialize to json");
    crate::data::ChangeEntry::updated(
        vec!["fields".into(), changed.name.clone()],
        previous,
        current,
    )
}

pub(super) unsafe fn runtime_build_schema_diff_payload(
    diff: &crate::data::SchemaDiff,
) -> *mut c_void {
    unsafe {
        let added = runtime_owned_list(diff.added.iter().map(runtime_box_schema_field).collect());
        let removed =
            runtime_owned_list(diff.removed.iter().map(runtime_box_schema_field).collect());
        let modified = runtime_owned_list(diff.changed.iter().map(boxed_field_change).collect());
        // Use the declaration order from the encode catalog at the native ABI boundary.
        runtime_owned_record(vec![added, removed, modified])
    }
}

fn boxed_field_change(change: &crate::data::schema::FieldChange) -> *mut c_void {
    unsafe {
        let attributes = runtime_owned_list(
            change
                .attributes
                .iter()
                .map(runtime_box_field_attribute)
                .collect(),
        );
        runtime_owned_record(vec![
            runtime_box_string(&change.name),
            runtime_box_schema_field(&change.previous),
            runtime_box_schema_field(&change.current),
            attributes,
        ])
    }
}

#[cfg(test)]
pub(super) unsafe fn runtime_decode_schema_diff_payload(
    value: *mut c_void,
) -> Result<crate::data::SchemaDiff, String> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return Err("schema diff payload is not a record".into());
    }

    Ok(crate::data::SchemaDiff {
        added: unsafe { decode_diff_fields(net_field_ptr(value, 0)) }?,
        removed: unsafe { decode_diff_fields(net_field_ptr(value, 1)) }?,
        changed: unsafe { decode_diff_changes(net_field_ptr(value, 2)) }?,
    })
}

#[cfg(test)]
unsafe fn decode_diff_fields(field_value: *mut c_void) -> Result<Vec<crate::data::Field>, String> {
    unsafe { decode_diff_list(field_value) }?
        .into_iter()
        .map(|item| unsafe { runtime_decode_schema_field_payload(item) })
        .collect()
}

#[cfg(test)]
unsafe fn decode_diff_changes(
    field_value: *mut c_void,
) -> Result<Vec<crate::data::schema::FieldChange>, String> {
    unsafe { decode_diff_list(field_value) }?
        .into_iter()
        .map(|item| unsafe { runtime_decode_field_change_payload(item) })
        .collect()
}

#[cfg(test)]
unsafe fn decode_diff_list(value: *mut c_void) -> Result<Vec<*mut c_void>, String> {
    if !value.is_null() && unsafe { reml_get_type_tag(value) } != REML_TAG_LIST {
        return Err("schema diff payload is not a list".into());
    }
    Ok(unsafe { runtime_collect_ptr_list(value) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Field, Schema, SchemaDataType};
    use crate::{dec_ref, inc_ref, reml_record_from};

    #[test]
    fn schema_payload_preserves_three_diff_kinds_and_recursive_types_and_rejects_errors() {
        let nested = SchemaDataType::map(
            SchemaDataType::String,
            SchemaDataType::list(SchemaDataType::reference("User")),
        );
        let old = Schema::builder("Old")
            .field(Field::builder("removed", SchemaDataType::String).finish())
            .field(
                Field::builder("changed", nested)
                    .required(false)
                    .description("old")
                    .finish(),
            )
            .finish();
        let new = Schema::builder("New")
            .field(Field::builder("added", SchemaDataType::Boolean).finish())
            .field(
                Field::builder("changed", SchemaDataType::Integer)
                    .required(true)
                    .description("new")
                    .finish(),
            )
            .finish();
        let diff = Schema::diff(&old, &new);
        assert_eq!(
            (diff.added.len(), diff.removed.len(), diff.changed.len()),
            (1, 1, 1)
        );
        let payload = unsafe { runtime_build_schema_diff_payload(&diff) };
        unsafe {
            inc_ref(payload);
            dec_ref(payload);
            for index in 0..3 {
                assert_eq!(
                    reml_get_type_tag(net_field_ptr(payload, index)),
                    REML_TAG_LIST
                );
            }
            let modified = runtime_collect_ptr_list(net_field_ptr(payload, 2));
            assert_eq!(
                reml_get_type_tag(net_field_ptr(modified[0], 3)),
                REML_TAG_LIST
            );
            assert_eq!(runtime_decode_schema_diff_payload(payload).unwrap(), diff);
            dec_ref(payload);
        }
        let null = std::ptr::null_mut();
        assert_eq!(
            unsafe { runtime_decode_schema_data_type_payload(null) }.unwrap_err(),
            "data.schema.type_ref_payload_null"
        );
        assert_eq!(
            unsafe { runtime_decode_schema_diff_payload(null) }.unwrap_err(),
            "schema diff payload is not a record"
        );
        let malformed = unsafe { reml_record_from(0, std::ptr::null_mut()) };
        assert_eq!(
            unsafe { runtime_decode_schema_data_type_payload(malformed) }.unwrap_err(),
            "data.schema.type_ref_payload_shape"
        );
        unsafe { dec_ref(malformed) };
        let legacy = unsafe { runtime_box_string("legacy") };
        assert_eq!(
            unsafe { runtime_decode_schema_data_type_payload(legacy) }.unwrap_err(),
            "data.schema.type_ref_payload_type"
        );
        unsafe { dec_ref(legacy) };
    }
}
