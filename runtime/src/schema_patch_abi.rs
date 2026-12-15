//! Pure schema descriptor and patch conversions and ABI entry points.
use super::schema_abi::{
    migration_schema_from_value, runtime_schema_arc_clone, runtime_schema_into_ptr,
    runtime_schema_patch_arc_clone, runtime_schema_patch_from_value, runtime_schema_patch_into_ptr,
    runtime_schema_patch_result_owner, PatchFieldType, RuntimeSchemaHandle,
    RuntimeSchemaPatchHandle, RuntimeSchemaPatchOperation,
};
use super::{
    config_bool_from_value, config_string_from_value, dec_ref, net_string_from_value, reml_adt_new,
    reml_box_bool, reml_result_err_payload, reml_result_ok_payload, reml_tuple_from,
    runtime_box_option_string, runtime_box_string, runtime_string_from_abi,
};
use crate::data::FieldAttribute;
use std::collections::BTreeMap;
use std::ffi::c_void;

fn runtime_schema_data_type_from_descriptor(descriptor: &str) -> crate::data::SchemaDataType {
    let descriptor = descriptor.trim().to_ascii_lowercase();
    match descriptor.as_str() {
        "bool" | "boolean" => crate::data::SchemaDataType::Boolean,
        "int" | "integer" => crate::data::SchemaDataType::Integer,
        "number" | "float" => crate::data::SchemaDataType::Number,
        "bytes" => crate::data::SchemaDataType::Bytes,
        "timestamp" => crate::data::SchemaDataType::Timestamp,
        "date" => crate::data::SchemaDataType::Date,
        _ => crate::data::SchemaDataType::String,
    }
}

pub(super) fn runtime_schema_from_descriptor(descriptor: &str) -> crate::data::Schema {
    let (name, encoded_fields) = descriptor
        .split_once('#')
        .map_or((descriptor, ""), |(name, rest)| (name, rest));
    let mut builder = crate::data::Schema::builder(name);
    for encoded in encoded_fields.split(',').filter(|value| !value.is_empty()) {
        if let Some(field_descriptor) = encoded.strip_prefix("field=") {
            builder = builder.field(field_from_descriptor(field_descriptor));
        }
    }
    builder.finish()
}

fn field_from_descriptor(field_descriptor: &str) -> crate::data::Field {
    let mut tokens = field_descriptor.split(':');
    let field_name = tokens.next().unwrap_or(field_descriptor);
    let data_type = runtime_schema_data_type_from_descriptor(tokens.next().unwrap_or(""));
    let mut field_builder = crate::data::Field::builder(field_name, data_type);
    let (required, description) = field_attributes(tokens);
    field_builder = field_builder.required(required);
    if let Some(description) = description {
        field_builder = field_builder.description(description);
    }
    field_builder.finish()
}

fn field_attributes(tokens: std::str::Split<'_, char>) -> (bool, Option<String>) {
    let mut required = true;
    let mut description = None;
    for token in tokens {
        let normalized = token.trim();
        if normalized.eq_ignore_ascii_case("required")
            || normalized.eq_ignore_ascii_case("required=true")
        {
            required = true;
            continue;
        }
        if normalized.eq_ignore_ascii_case("optional")
            || normalized.eq_ignore_ascii_case("required=false")
        {
            required = false;
            continue;
        }
        if let Some(value) = normalized.strip_prefix("desc=") {
            description = Some(value.to_string());
        }
    }
    (required, description)
}

fn runtime_apply_schema_patch(
    schema: &crate::data::Schema,
    patch: &RuntimeSchemaPatchHandle,
) -> crate::data::Schema {
    match &patch.operation {
        RuntimeSchemaPatchOperation::Identity => schema.clone(),
        RuntimeSchemaPatchOperation::Combine { left, right } => {
            let left_applied = runtime_apply_schema_patch(schema, left);
            runtime_apply_schema_patch(&left_applied, right)
        }
        RuntimeSchemaPatchOperation::SetRequired {
            field_name,
            required,
        } => patch_required(schema, field_name, *required),
        RuntimeSchemaPatchOperation::ReplaceFieldType {
            field_name,
            next_type,
        } => patch_field_type(schema, field_name, next_type.schema_type()),
        RuntimeSchemaPatchOperation::SetDescription {
            field_name,
            description,
        } => patch_description(schema, field_name, description),
    }
}

fn patch_required(
    schema: &crate::data::Schema,
    field_name: &str,
    required: bool,
) -> crate::data::Schema {
    let mut patched = schema.clone();
    if let Some(field) = patched.fields.get_mut(field_name) {
        field.required = required;
    }
    patched
}

fn patch_field_type(
    schema: &crate::data::Schema,
    field_name: &str,
    next_type: crate::data::SchemaDataType,
) -> crate::data::Schema {
    let mut patched = schema.clone();
    if let Some(field) = patched.fields.get_mut(field_name) {
        field.data_type = next_type;
    }
    patched
}

fn patch_description(
    schema: &crate::data::Schema,
    field_name: &str,
    description: &Option<String>,
) -> crate::data::Schema {
    let mut patched = schema.clone();
    if let Some(field) = patched.fields.get_mut(field_name) {
        field.description = description.clone();
    }
    patched
}

fn runtime_patch_schema_data_type_from_token(token: &str) -> PatchFieldType {
    let normalized = token.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "int" | "integer" => PatchFieldType::Int,
        _ => PatchFieldType::String,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PatchAssignment<'a> {
    Required(bool),
    FieldType(PatchFieldType),
    Description(Option<&'a str>),
}

fn effective_assignments(
    patch: &RuntimeSchemaPatchHandle,
) -> BTreeMap<(&str, FieldAttribute), PatchAssignment<'_>> {
    use RuntimeSchemaPatchOperation::{
        Combine, Identity, ReplaceFieldType, SetDescription, SetRequired,
    };

    let mut effective = BTreeMap::new();
    let mut pending = vec![patch];
    while let Some(patch) = pending.pop() {
        let (field, attribute, value) = match &patch.operation {
            Identity => continue,
            Combine { left, right } => {
                // 右側から調べ、途中で上書きされた指定を除く。
                pending.extend([left.as_ref(), right.as_ref()]);
                continue;
            }
            SetRequired {
                field_name,
                required,
            } => (
                field_name,
                FieldAttribute::Required,
                PatchAssignment::Required(*required),
            ),
            ReplaceFieldType {
                field_name,
                next_type,
            } => (
                field_name,
                FieldAttribute::DataType,
                PatchAssignment::FieldType(*next_type),
            ),
            SetDescription {
                field_name,
                description,
            } => (
                field_name,
                FieldAttribute::Description,
                PatchAssignment::Description(description.as_deref()),
            ),
        };
        effective
            .entry((field.as_str(), attribute))
            .or_insert(value);
    }
    effective
}

fn patch_conflict(
    field: &str,
    left: PatchAssignment<'_>,
    right: PatchAssignment<'_>,
) -> *mut c_void {
    use PatchAssignment::{Description, FieldType, Required};

    unsafe {
        let (tag, left, right) = match (left, right) {
            (Required(left), Required(right)) => {
                (0, reml_box_bool(left.into()), reml_box_bool(right.into()))
            }
            (FieldType(left), FieldType(right)) => (
                1,
                runtime_box_string(left.name()),
                runtime_box_string(right.name()),
            ),
            (Description(left), Description(right)) => (
                2,
                runtime_box_option_string(left),
                runtime_box_option_string(right),
            ),
            _ => unreachable!("競合する指定は同じ属性を持つ"),
        };
        let mut fields = [runtime_box_string(field), left, right];
        let payload = reml_tuple_from(fields.len() as i64, fields.as_mut_ptr());
        for field in fields {
            dec_ref(field);
        }
        let error = reml_adt_new(tag, payload);
        dec_ref(payload);
        reml_result_err_payload(error)
    }
}

fn combine_patches(
    left: RuntimeSchemaPatchHandle,
    right: RuntimeSchemaPatchHandle,
) -> RuntimeSchemaPatchHandle {
    RuntimeSchemaPatchHandle {
        operation: RuntimeSchemaPatchOperation::Combine {
            left: Box::new(left),
            right: Box::new(right),
        },
    }
}

#[no_mangle]
pub extern "C" fn reml_runtime_data_schema(
    name: crate::parse::ffi::reml_string_t,
    _builder: *mut c_void,
) -> *mut c_void {
    let name = unsafe { runtime_string_from_abi(name) };
    runtime_schema_into_ptr(RuntimeSchemaHandle::new(runtime_schema_from_descriptor(
        &name,
    )))
}

#[export_name = "Schema_u002Eidentity_patch"]
pub extern "C" fn reml_runtime_data_identity_patch() -> *mut c_void {
    runtime_schema_patch_into_ptr(RuntimeSchemaPatchHandle {
        operation: RuntimeSchemaPatchOperation::Identity,
    })
}

#[export_name = "Schema_u002Ecombine_patches"]
pub extern "C" fn reml_runtime_data_combine_patches(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    let left = unsafe { runtime_schema_patch_from_value(left) }
        .map(|patch| (*patch).clone())
        .unwrap_or(RuntimeSchemaPatchHandle {
            operation: RuntimeSchemaPatchOperation::Identity,
        });
    let right = unsafe { runtime_schema_patch_from_value(right) }
        .map(|patch| (*patch).clone())
        .unwrap_or(RuntimeSchemaPatchHandle {
            operation: RuntimeSchemaPatchOperation::Identity,
        });
    runtime_schema_patch_into_ptr(combine_patches(left, right))
}

#[export_name = "Schema_u002Eset_required"]
pub extern "C" fn reml_runtime_data_set_required_patch(
    field_name: crate::parse::ffi::reml_string_t,
    required: bool,
) -> *mut c_void {
    let field_name = unsafe { runtime_string_from_abi(field_name) };
    runtime_schema_patch_into_ptr(RuntimeSchemaPatchHandle {
        operation: RuntimeSchemaPatchOperation::SetRequired {
            field_name,
            required,
        },
    })
}

#[export_name = "Schema_u002Ereplace_field_type"]
pub extern "C" fn reml_runtime_data_replace_field_type_patch(
    field_name: crate::parse::ffi::reml_string_t,
    next_type: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let field_name = unsafe { runtime_string_from_abi(field_name) };
    let next_type = unsafe { runtime_string_from_abi(next_type) };
    runtime_schema_patch_into_ptr(RuntimeSchemaPatchHandle {
        operation: RuntimeSchemaPatchOperation::ReplaceFieldType {
            field_name,
            next_type: runtime_patch_schema_data_type_from_token(&next_type),
        },
    })
}

#[export_name = "Schema_u002Eset_description"]
pub extern "C" fn reml_runtime_data_set_description_patch(
    field_name: crate::parse::ffi::reml_string_t,
    description: *mut c_void,
) -> *mut c_void {
    let field_name = unsafe { runtime_string_from_abi(field_name) };
    let description = unsafe { config_string_from_value(description) }.unwrap_or_default();
    runtime_schema_patch_into_ptr(RuntimeSchemaPatchHandle {
        operation: RuntimeSchemaPatchOperation::SetDescription {
            field_name,
            description,
        },
    })
}

#[export_name = "Schema_u002Eapply_patch"]
pub extern "C" fn reml_runtime_data_apply_patch(
    schema: *mut c_void,
    patch: *mut c_void,
) -> *mut c_void {
    let schema: crate::data::Schema =
        unsafe { migration_schema_from_value(schema) }.unwrap_or_default();
    let patched = match unsafe { runtime_schema_patch_from_value(patch) } {
        Ok(patch) => runtime_apply_schema_patch(&schema, &patch),
        Err(_) => schema,
    };
    runtime_schema_into_ptr(RuntimeSchemaHandle::new(patched))
}

#[export_name = "reml_std_encode_schema_apply_patch_v1"]
pub extern "C" fn reml_std_encode_schema_apply_patch_v1(
    schema: *mut c_void,
    patch: *mut c_void,
) -> *mut c_void {
    let Some(schema) = (unsafe { runtime_schema_arc_clone(schema) }) else {
        return std::ptr::null_mut();
    };
    let Ok(patch) = (unsafe { runtime_schema_patch_from_value(patch) }) else {
        return std::ptr::null_mut();
    };
    runtime_schema_into_ptr(RuntimeSchemaHandle::new(runtime_apply_schema_patch(
        &schema.value,
        &patch,
    )))
}

#[export_name = "reml_std_encode_schema_identity_patch_v1"]
pub extern "C" fn reml_std_encode_schema_identity_patch_v1() -> *mut c_void {
    runtime_schema_patch_into_ptr(RuntimeSchemaPatchHandle {
        operation: RuntimeSchemaPatchOperation::Identity,
    })
}

#[export_name = "reml_std_encode_schema_combine_patches_v1"]
pub extern "C" fn reml_std_encode_schema_combine_patches_v1(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    let Some(left) = (unsafe { runtime_schema_patch_arc_clone(left) }) else {
        return std::ptr::null_mut();
    };
    let Some(right) = (unsafe { runtime_schema_patch_arc_clone(right) }) else {
        return std::ptr::null_mut();
    };
    runtime_schema_patch_into_ptr(combine_patches((*left).clone(), (*right).clone()))
}

#[export_name = "reml_std_encode_schema_merge_patches_v1"]
pub extern "C" fn reml_std_encode_schema_merge_patches_v1(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    let Some(left) = (unsafe { runtime_schema_patch_arc_clone(left) }) else {
        return std::ptr::null_mut();
    };
    let Some(right) = (unsafe { runtime_schema_patch_arc_clone(right) }) else {
        return std::ptr::null_mut();
    };
    let right_effective = effective_assignments(&right);
    for ((field, attribute), left_value) in effective_assignments(&left) {
        if let Some(&right_value) = right_effective.get(&(field, attribute)) {
            if left_value != right_value {
                return patch_conflict(field, left_value, right_value);
            }
        }
    }
    let combined = combine_patches((*left).clone(), (*right).clone());
    unsafe { reml_result_ok_payload(runtime_schema_patch_result_owner(combined)) }
}

#[export_name = "reml_std_encode_schema_set_required_v1"]
pub extern "C" fn reml_std_encode_schema_set_required_v1(
    field_name: *mut c_void,
    required: *mut c_void,
) -> *mut c_void {
    let Some(field_name) = (unsafe { net_string_from_value(field_name) }) else {
        return std::ptr::null_mut();
    };
    let Ok(required) = (unsafe { config_bool_from_value(required) }) else {
        return std::ptr::null_mut();
    };
    runtime_schema_patch_into_ptr(RuntimeSchemaPatchHandle {
        operation: RuntimeSchemaPatchOperation::SetRequired {
            field_name,
            required,
        },
    })
}

#[export_name = "reml_std_encode_schema_replace_field_type_v1"]
pub extern "C" fn reml_std_encode_schema_replace_field_type_v1(
    field_name: *mut c_void,
    next_type: *mut c_void,
) -> *mut c_void {
    let Some(field_name) = (unsafe { net_string_from_value(field_name) }) else {
        return std::ptr::null_mut();
    };
    let Some(next_type) = (unsafe { net_string_from_value(next_type) }) else {
        return std::ptr::null_mut();
    };
    runtime_schema_patch_into_ptr(RuntimeSchemaPatchHandle {
        operation: RuntimeSchemaPatchOperation::ReplaceFieldType {
            field_name,
            next_type: runtime_patch_schema_data_type_from_token(&next_type),
        },
    })
}

#[export_name = "reml_std_encode_schema_set_description_v1"]
pub extern "C" fn reml_std_encode_schema_set_description_v1(
    field_name: *mut c_void,
    description: *mut c_void,
) -> *mut c_void {
    let Some(field_name) = (unsafe { net_string_from_value(field_name) }) else {
        return std::ptr::null_mut();
    };
    let Ok(description) = (unsafe { config_string_from_value(description) }) else {
        return std::ptr::null_mut();
    };
    runtime_schema_patch_into_ptr(RuntimeSchemaPatchHandle {
        operation: RuntimeSchemaPatchOperation::SetDescription {
            field_name,
            description,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::SchemaDataType;

    #[test]
    fn schema_descriptor_preserves_token_precedence_and_unknown_type_fallback() {
        let schema = runtime_schema_from_descriptor(" Name #field= x : BOOL :optional:required:desc=old:desc=new,Field=skip:int,,field=n: FLOAT :required=false,field=n:bytes:optional,field=:unknown:desc=");
        assert_eq!(schema.name, " Name ");
        assert_eq!(schema.fields.len(), 3);
        let field = &schema.fields[" x "];
        assert_eq!(field.data_type, SchemaDataType::Boolean);
        assert!(field.required);
        assert_eq!(field.description.as_deref(), Some("new"));
        let field = &schema.fields["n"];
        assert_eq!(field.data_type, SchemaDataType::Bytes);
        assert!(!field.required);
        let field = &schema.fields[""];
        assert_eq!(field.data_type, SchemaDataType::String);
        assert_eq!(field.description.as_deref(), Some(""));
        for descriptor in ["", "#", "Plain", "Name#noise,,"] {
            let schema = runtime_schema_from_descriptor(descriptor);
            assert!(schema.fields.is_empty());
            assert_eq!(schema.name, descriptor.split('#').next().unwrap());
        }
        assert_eq!(
            runtime_schema_data_type_from_descriptor("float"),
            SchemaDataType::Number
        );
        assert_eq!(
            runtime_patch_schema_data_type_from_token("float").schema_type(),
            SchemaDataType::String
        );
    }

    #[test]
    fn schema_patch_preserves_legacy_fallback_and_v1_rejection() {
        let null = std::ptr::null_mut();
        assert!(reml_std_encode_schema_combine_patches_v1(null, null).is_null());
        assert!(reml_std_encode_schema_merge_patches_v1(null, null).is_null());
        assert!(reml_std_encode_schema_apply_patch_v1(null, null).is_null());
        let legacy = reml_runtime_data_apply_patch(null, null);
        let schema = unsafe { runtime_schema_arc_clone(legacy) }.unwrap();
        assert_eq!(schema.value, crate::data::Schema::default());
        drop(schema);
        crate::reml_runtime_data_schema_release(legacy);
        let combined = reml_runtime_data_combine_patches(null, null);
        let patch = unsafe { runtime_schema_patch_from_value(combined) }.unwrap();
        let original = runtime_schema_from_descriptor("Name#field=x:int");
        assert_eq!(runtime_apply_schema_patch(&original, &patch), original);
        drop(patch);
        crate::reml_runtime_data_patch_release(combined);
    }

    #[test]
    fn merged_patch_can_outlive_the_result_and_the_input_patches() {
        let left = runtime_schema_patch_into_ptr(RuntimeSchemaPatchHandle {
            operation: RuntimeSchemaPatchOperation::SetRequired {
                field_name: "x".into(),
                required: false,
            },
        });
        let right = runtime_schema_patch_into_ptr(RuntimeSchemaPatchHandle {
            operation: RuntimeSchemaPatchOperation::SetDescription {
                field_name: "x".into(),
                description: Some("説明".into()),
            },
        });
        let result = reml_std_encode_schema_merge_patches_v1(left, right);
        assert!(unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) });
        let patch = unsafe { crate::reml_adt_payload(result) };
        crate::reml_runtime_data_patch_retain(patch);
        unsafe { dec_ref(result) };
        crate::reml_runtime_data_patch_release(left);
        crate::reml_runtime_data_patch_release(right);

        let old = runtime_schema_into_ptr(RuntimeSchemaHandle::new(
            runtime_schema_from_descriptor("Name#field=x:int"),
        ));
        let updated = reml_std_encode_schema_apply_patch_v1(old, patch);
        let schema = unsafe { runtime_schema_arc_clone(updated) }.unwrap();
        assert!(!schema.value.fields["x"].required);
        assert_eq!(
            schema.value.fields["x"].description.as_deref(),
            Some("説明")
        );
        drop(schema);
        crate::reml_runtime_data_schema_release(updated);
        crate::reml_runtime_data_schema_release(old);
        crate::reml_runtime_data_patch_release(patch);
        assert!(unsafe { runtime_schema_patch_arc_clone(patch) }.is_none());
    }
}
