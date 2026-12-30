//! Schema composition, conversion, and builder callback ABI.
use super::change_set_abi::runtime_build_change_set_payload;
use super::schema_abi::{
    migration_schema_from_value, runtime_compatibility_result_into_ptr, runtime_schema_arc_clone,
    runtime_schema_into_ptr, runtime_schema_result_owner, runtime_schema_version_arc_clone,
    runtime_schema_version_box, runtime_schema_version_from_box, runtime_schema_version_into_ptr,
    RuntimeSchemaBuilderHandle, RuntimeSchemaHandle, RUNTIME_SCHEMA_BUILDER_MAGIC,
};
use super::schema_patch_abi::runtime_schema_from_descriptor;
use super::schema_payload_abi::{
    runtime_build_schema_diff_payload, runtime_change_set_from_schema_pair,
};
use super::{
    dec_ref, inc_ref, net_string_from_value, reml_get_type_tag, reml_record_from,
    reml_result_err_payload, reml_result_ok_payload, runtime_box_string, runtime_collect_ptr_list,
    REML_TAG_CLOSURE,
};
use std::ffi::c_void;

#[export_name = "Schema_u002Ediff"]
pub extern "C" fn reml_runtime_data_diff(old: *mut c_void, new: *mut c_void) -> *mut c_void {
    let old = match unsafe { migration_schema_from_value(old) } {
        Ok(schema) => schema,
        Err(_) => {
            return unsafe {
                runtime_build_schema_diff_payload(&crate::data::SchemaDiff::between(
                    &crate::data::Schema::default(),
                    &crate::data::Schema::default(),
                ))
            }
        }
    };
    let new = match unsafe { migration_schema_from_value(new) } {
        Ok(schema) => schema,
        Err(_) => {
            return unsafe {
                runtime_build_schema_diff_payload(&crate::data::SchemaDiff::between(
                    &crate::data::Schema::default(),
                    &crate::data::Schema::default(),
                ))
            }
        }
    };
    let diff = crate::data::Schema::diff(&old, &new);
    unsafe { runtime_build_schema_diff_payload(&diff) }
}

#[export_name = "Schema_u002Eplan"]
pub extern "C" fn reml_runtime_data_plan(old: *mut c_void, new: *mut c_void) -> *mut c_void {
    let old = match unsafe { migration_schema_from_value(old) } {
        Ok(schema) => schema,
        Err(_) => {
            return unsafe { runtime_build_change_set_payload(&crate::data::ChangeSet::new()) }
        }
    };
    let new = match unsafe { migration_schema_from_value(new) } {
        Ok(schema) => schema,
        Err(_) => {
            return unsafe { runtime_build_change_set_payload(&crate::data::ChangeSet::new()) }
        }
    };
    let change_set = runtime_change_set_from_schema_pair(&old, &new);
    unsafe { runtime_build_change_set_payload(&change_set) }
}

#[export_name = "reml_std_encode_schema_auto_version_schema_v1"]
pub extern "C" fn reml_std_encode_schema_auto_version_schema_v1(
    old_schema: *mut c_void,
    new_schema: *mut c_void,
) -> *mut c_void {
    let Some(old_schema) = (unsafe { runtime_schema_arc_clone(old_schema) }) else {
        return std::ptr::null_mut();
    };
    let Some(new_schema) = (unsafe { runtime_schema_arc_clone(new_schema) }) else {
        return std::ptr::null_mut();
    };
    use crate::data::{FieldAttribute, SchemaDiff, SchemaVersion};
    let base = old_schema
        .value
        .version
        .clone()
        .unwrap_or_else(|| SchemaVersion::new(0, 1, 0));
    let diff = SchemaDiff::between(&old_schema.value, &new_schema.value);
    let version = if !diff.removed.is_empty()
        || diff.changed.iter().any(|change| {
            change.attributes.contains(&FieldAttribute::DataType)
                || change.attributes.contains(&FieldAttribute::Required)
        }) {
        SchemaVersion::new(base.major.saturating_add(1), 0, 0)
    } else if !diff.added.is_empty() {
        SchemaVersion::new(base.major, base.minor.saturating_add(1), 0)
    } else {
        SchemaVersion::new(base.major, base.minor, base.patch.saturating_add(1))
    };
    runtime_schema_version_into_ptr(version)
}

#[export_name = "reml_std_encode_schema_auto_version_schema_v2"]
pub extern "C" fn reml_std_encode_schema_auto_version_schema_v2(
    old_schema: *mut c_void,
    new_schema: *mut c_void,
) -> *mut c_void {
    let Some(old_schema) = (unsafe { runtime_schema_arc_clone(old_schema) }) else {
        return std::ptr::null_mut();
    };
    let Some(new_schema) = (unsafe { runtime_schema_arc_clone(new_schema) }) else {
        return std::ptr::null_mut();
    };
    match crate::data::schema::auto_version_schema(&old_schema.value, &new_schema.value) {
        Ok(version) => unsafe { reml_result_ok_payload(runtime_schema_version_box(version)) },
        Err(error) => unsafe {
            let mut fields = [
                runtime_box_string(error.component.as_str()),
                runtime_box_string(&error.version.as_string()),
            ];
            let record = reml_record_from(2, fields.as_mut_ptr());
            for field in fields {
                dec_ref(field);
            }
            reml_result_err_payload(record)
        },
    }
}

#[export_name = "reml_std_encode_schema_check_compatibility_v1"]
pub extern "C" fn reml_std_encode_schema_check_compatibility_v1(
    old_version: *mut c_void,
    new_version: *mut c_void,
) -> *mut c_void {
    let Some(old_version) = (unsafe { runtime_schema_version_arc_clone(old_version) }) else {
        return std::ptr::null_mut();
    };
    let Some(new_version) = (unsafe { runtime_schema_version_arc_clone(new_version) }) else {
        return std::ptr::null_mut();
    };
    runtime_compatibility_result_into_ptr(crate::data::schema::check_compatibility(
        &old_version.value,
        &new_version.value,
    ))
}

#[export_name = "reml_std_encode_schema_check_compatibility_v2"]
pub extern "C" fn reml_std_encode_schema_check_compatibility_v2(
    old_version: *mut c_void,
    new_version: *mut c_void,
) -> *mut c_void {
    let Some(old_version) = (unsafe { runtime_schema_version_from_box(old_version) }) else {
        return std::ptr::null_mut();
    };
    let Some(new_version) = (unsafe { runtime_schema_version_from_box(new_version) }) else {
        return std::ptr::null_mut();
    };
    runtime_compatibility_result_into_ptr(crate::data::schema::check_compatibility(
        &old_version,
        &new_version,
    ))
}

#[export_name = "reml_std_encode_schema_diff_v1"]
pub extern "C" fn reml_std_encode_schema_diff_v1(
    old_schema: *mut c_void,
    new_schema: *mut c_void,
) -> *mut c_void {
    let Some(old_schema) = (unsafe { runtime_schema_arc_clone(old_schema) }) else {
        return std::ptr::null_mut();
    };
    let Some(new_schema) = (unsafe { runtime_schema_arc_clone(new_schema) }) else {
        return std::ptr::null_mut();
    };
    unsafe {
        runtime_build_schema_diff_payload(&crate::data::Schema::diff(
            &old_schema.value,
            &new_schema.value,
        ))
    }
}

#[export_name = "reml_std_encode_schema_plan_v1"]
pub extern "C" fn reml_std_encode_schema_plan_v1(
    old_schema: *mut c_void,
    new_schema: *mut c_void,
) -> *mut c_void {
    let Some(old_schema) = (unsafe { runtime_schema_arc_clone(old_schema) }) else {
        return std::ptr::null_mut();
    };
    let Some(new_schema) = (unsafe { runtime_schema_arc_clone(new_schema) }) else {
        return std::ptr::null_mut();
    };
    unsafe {
        runtime_build_change_set_payload(&runtime_change_set_from_schema_pair(
            &old_schema.value,
            &new_schema.value,
        ))
    }
}

#[export_name = "reml_std_encode_schema_schema_v1"]
pub extern "C" fn reml_std_encode_schema_schema_v1(
    name: *mut c_void,
    build: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let Some(name) = (unsafe { net_string_from_value(name) }) else {
            return std::ptr::null_mut();
        };
        if build.is_null() || unsafe { reml_get_type_tag(build) } != REML_TAG_CLOSURE {
            return std::ptr::null_mut();
        }
        let builder = boxed_schema_builder(name);
        unsafe { invoke_schema_builder(build, builder) };
        let mut builder = unsafe { Box::from_raw(builder) };
        if crate::callback::panicked() {
            return std::ptr::null_mut();
        }
        let Some(value) = take_builder_schema(&mut builder) else {
            return std::ptr::null_mut();
        };
        runtime_schema_into_ptr(RuntimeSchemaHandle::new(value))
    })
}

fn boxed_schema_builder(name: String) -> *mut RuntimeSchemaBuilderHandle {
    // Preserve the field descriptors used by the existing migration and patch fixtures.
    let value = if name
        .split_once('#')
        .is_some_and(|(_, fields)| fields.split(',').any(|field| field.starts_with("field=")))
    {
        runtime_schema_from_descriptor(&name)
    } else {
        crate::data::Schema::builder(name).finish()
    };
    Box::into_raw(Box::new(RuntimeSchemaBuilderHandle {
        magic: RUNTIME_SCHEMA_BUILDER_MAGIC,
        value: Some(value),
    }))
}

unsafe fn invoke_schema_builder(build: *mut c_void, builder: *mut RuntimeSchemaBuilderHandle) {
    let mut args = [builder.cast::<c_void>()];
    let callback_result = unsafe { crate::callback::call(build, &mut args) };
    if !callback_result.is_null() {
        unsafe { dec_ref(callback_result) };
    }
}

fn take_builder_schema(builder: &mut RuntimeSchemaBuilderHandle) -> Option<crate::data::Schema> {
    if builder.magic != RUNTIME_SCHEMA_BUILDER_MAGIC {
        return None;
    }
    builder.value.take()
}

#[export_name = "reml_std_encode_schema_project_schema_v1"]
pub extern "C" fn reml_std_encode_schema_project_schema_v1(
    schema: *mut c_void,
    fields: *mut c_void,
) -> *mut c_void {
    let Some(schema) = (unsafe { runtime_schema_arc_clone(schema) }) else {
        return std::ptr::null_mut();
    };
    let mut projected = schema.value.clone();
    projected.fields.clear();
    for field in unsafe { runtime_collect_ptr_list(fields) } {
        let Some(name) = (unsafe { net_string_from_value(field) }) else {
            return std::ptr::null_mut();
        };
        if let Some(value) = schema.value.fields.get(&name) {
            projected.fields.insert(name, value.clone());
        }
    }
    runtime_schema_into_ptr(RuntimeSchemaHandle::new(projected))
}

#[export_name = "reml_std_encode_schema_union_schemas_v1"]
pub extern "C" fn reml_std_encode_schema_union_schemas_v1(schemas: *mut c_void) -> *mut c_void {
    let pointers = unsafe { runtime_collect_ptr_list(schemas) };
    let Some(inputs) = (unsafe { decoded_schemas(pointers) }) else {
        return std::ptr::null_mut();
    };
    runtime_schema_into_ptr(RuntimeSchemaHandle::new(union_of_schemas(&inputs)))
}

unsafe fn decoded_schemas(pointers: Vec<*mut c_void>) -> Option<Vec<crate::data::Schema>> {
    let mut inputs = Vec::with_capacity(pointers.len());
    for pointer in pointers {
        let schema = (unsafe { runtime_schema_arc_clone(pointer) })?;
        inputs.push(schema.value.clone());
    }
    Some(inputs)
}

fn union_of_schemas(inputs: &[crate::data::Schema]) -> crate::data::Schema {
    let mut union = crate::data::Schema::builder("Union").finish();
    merge_union_fields(&mut union, inputs);
    set_union_required(&mut union, inputs);
    union
}

fn merge_union_fields(union: &mut crate::data::Schema, inputs: &[crate::data::Schema]) {
    for schema in inputs {
        for (name, field) in &schema.fields {
            match union.fields.get_mut(name) {
                None => {
                    union.fields.insert(name.clone(), field.clone());
                }
                Some(existing) if existing.data_type != field.data_type => {
                    existing.data_type = crate::data::SchemaDataType::Any;
                    existing.required &= field.required;
                }
                Some(existing) => {
                    existing.required &= field.required;
                }
            }
        }
    }
}

fn set_union_required(union: &mut crate::data::Schema, inputs: &[crate::data::Schema]) {
    for (name, field) in &mut union.fields {
        field.required = field.required
            && inputs
                .iter()
                .all(|schema| schema.fields.get(name).is_some_and(|item| item.required));
    }
}

#[export_name = "reml_std_encode_schema_transform_data_v1"]
pub extern "C" fn reml_std_encode_schema_transform_data_v1(
    data: *mut c_void,
    from_schema: *mut c_void,
    to_schema: *mut c_void,
) -> *mut c_void {
    transform_data(data, from_schema, to_schema, runtime_transform_error)
}

#[export_name = "reml_std_encode_schema_transform_data_v2"]
pub extern "C" fn reml_std_encode_schema_transform_data_v2(
    data: *mut c_void,
    from_schema: *mut c_void,
    to_schema: *mut c_void,
) -> *mut c_void {
    transform_data(data, from_schema, to_schema, |code| {
        let reason = match code {
            "data.schema.transform.invalid_from" => "変換元のスキーマが無効です",
            "data.schema.transform.invalid_to" => "変換先のスキーマが無効です",
            "data.schema.transform.invalid_data" => "変換元の値が無効です",
            _ => "変換元と変換先のフィールド名または型が一致しません",
        };
        crate::schema_mapping_abi::transform_error(code, None, reason)
    })
}

fn transform_data(
    data: *mut c_void,
    from_schema: *mut c_void,
    to_schema: *mut c_void,
    error: impl Fn(&str) -> *mut c_void,
) -> *mut c_void {
    let Some(from_schema) = (unsafe { runtime_schema_arc_clone(from_schema) }) else {
        return unsafe { reml_result_err_payload(error("data.schema.transform.invalid_from")) };
    };
    let Some(to_schema) = (unsafe { runtime_schema_arc_clone(to_schema) }) else {
        return unsafe { reml_result_err_payload(error("data.schema.transform.invalid_to")) };
    };
    if data.is_null() {
        return unsafe { reml_result_err_payload(error("data.schema.transform.invalid_data")) };
    }
    let compatible = compatible_transform_fields(&from_schema.value, &to_schema.value);
    if !compatible {
        return unsafe {
            reml_result_err_payload(error("data.schema.transform.incompatible_schema"))
        };
    }
    unsafe { inc_ref(data) };
    unsafe { reml_result_ok_payload(data) }
}

#[export_name = "reml_std_encode_schema_intersect_schemas_v1"]
pub extern "C" fn reml_std_encode_schema_intersect_schemas_v1(schemas: *mut c_void) -> *mut c_void {
    let pointers = unsafe { runtime_collect_ptr_list(schemas) };
    let Some((first, rest)) = pointers.split_first() else {
        return std::ptr::null_mut();
    };
    let Some(first) = (unsafe { runtime_schema_arc_clone(*first) }) else {
        return std::ptr::null_mut();
    };
    let mut intersection = first.value.clone();
    for pointer in rest {
        let Some(schema) = (unsafe { runtime_schema_arc_clone(*pointer) }) else {
            return std::ptr::null_mut();
        };
        intersection
            .fields
            .retain(|name, field| schema.value.fields.get(name) == Some(field));
    }
    if intersection.fields.is_empty() {
        std::ptr::null_mut()
    } else {
        let schema = runtime_schema_into_ptr(RuntimeSchemaHandle::new(intersection));
        runtime_schema_result_owner(schema)
    }
}

fn runtime_transform_error(code: &str) -> *mut c_void {
    let mut fields = [unsafe { runtime_box_string(code) }];
    unsafe { reml_record_from(1, fields.as_mut_ptr()) }
}

fn compatible_transform_fields(
    from_schema: &crate::data::Schema,
    to_schema: &crate::data::Schema,
) -> bool {
    from_schema.fields.len() == to_schema.fields.len()
        && from_schema.fields.iter().zip(to_schema.fields.iter()).all(
            |((from_name, from), (to_name, to))| {
                from_name == to_name && from.data_type == to.data_type
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Field, Schema, SchemaDataType};

    #[test]
    fn schema_version_v2_boxes_the_version_and_reports_overflow() {
        use crate::data::SchemaVersion;
        let max = u32::MAX;
        let required = Schema::builder("Versioned")
            .field(Field::builder("port", SchemaDataType::Integer).finish())
            .finish();
        let optional = Schema::builder("Versioned")
            .field(
                Field::builder("port", SchemaDataType::Integer)
                    .required(false)
                    .finish(),
            )
            .finish();
        let described = Schema::builder("Versioned")
            .description("変更あり")
            .finish();
        for (component, version, next) in [
            ("major", SchemaVersion::new(max, 2, 3), required),
            ("minor", SchemaVersion::new(1, max, 3), optional),
            ("patch", SchemaVersion::new(1, 2, max), described),
        ] {
            let old = Schema::builder("Versioned")
                .version(version.clone())
                .finish();
            let old = runtime_schema_into_ptr(RuntimeSchemaHandle::new(old));
            let next = runtime_schema_into_ptr(RuntimeSchemaHandle::new(next));
            unsafe {
                let same = reml_std_encode_schema_auto_version_schema_v2(old, old);
                assert!(crate::reml_is_ctor_tag(same, crate::RESULT_TAG_OK));
                let boxed = crate::reml_adt_payload(same);
                assert_eq!(
                    runtime_schema_version_from_box(boxed),
                    Some(version.clone())
                );
                let compatibility = reml_std_encode_schema_check_compatibility_v2(boxed, boxed);
                assert!(!compatibility.is_null());
                crate::reml_runtime_compatibility_result_release(compatibility);
                dec_ref(same);

                let changed = reml_std_encode_schema_auto_version_schema_v2(old, next);
                assert!(crate::reml_is_ctor_tag(changed, crate::RESULT_TAG_ERR));
                let record = crate::reml_adt_payload(changed).cast::<crate::RemlRecord>();
                assert_eq!((*record).field_count, 2);
                let fields = std::slice::from_raw_parts((*record).values, 2);
                assert_eq!(net_string_from_value(fields[0]).as_deref(), Some(component));
                assert_eq!(net_string_from_value(fields[1]), Some(version.as_string()));
                dec_ref(changed);
            }
            crate::reml_runtime_data_schema_release(old);
            crate::reml_runtime_data_schema_release(next);
        }
    }

    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }

    unsafe extern "C" fn invalid_magic(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        let builder = unsafe { &mut *(*argv).cast::<RuntimeSchemaBuilderHandle>() };
        builder.magic = 0;
        unsafe { crate::reml_box_i64(9) }
    }

    unsafe extern "C" fn empty_builder(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        let builder = unsafe { &mut *(*argv).cast::<RuntimeSchemaBuilderHandle>() };
        builder.value.take();
        std::ptr::null_mut()
    }

    unsafe extern "C" fn successful_builder(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        let builder = unsafe { &mut *(*argv).cast::<RuntimeSchemaBuilderHandle>() };
        builder.value.as_mut().unwrap().fields.insert(
            "x".into(),
            Field::builder("x", SchemaDataType::Integer).finish(),
        );
        unsafe { crate::reml_box_i64(9) }
    }

    #[test]
    fn schema_builder_rejects_bad_magic_and_missing_values_after_callbacks() {
        let name = unsafe { runtime_box_string("Builder") };
        for (callback, accepted) in [
            (invalid_magic as *mut c_void, false),
            (empty_builder as *mut c_void, false),
            (successful_builder as *mut c_void, true),
        ] {
            let callback = unsafe { reml_closure_new(std::ptr::null_mut(), callback) };
            let result = reml_std_encode_schema_schema_v1(name, callback);
            assert_eq!(!result.is_null(), accepted);
            if accepted {
                let handle = unsafe { runtime_schema_arc_clone(result) }.unwrap();
                assert_eq!(handle.value.name, "Builder");
                assert_eq!(handle.value.fields["x"].data_type, SchemaDataType::Integer);
                drop(handle);
                crate::reml_runtime_data_schema_release(result);
            }
            unsafe { dec_ref(callback) };
        }
        unsafe { dec_ref(name) };
    }

    #[test]
    fn schema_union_preserves_shared_owners_type_conflicts_and_required_fields() {
        let left = Schema::builder("Left")
            .field(Field::builder("x", SchemaDataType::Integer).finish())
            .field(Field::builder("left", SchemaDataType::String).finish())
            .finish();
        let right = Schema::builder("Right")
            .field(Field::builder("x", SchemaDataType::String).finish())
            .field(
                Field::builder("right", SchemaDataType::Boolean)
                    .required(false)
                    .finish(),
            )
            .finish();
        let pointers = [left, right].map(|schema| {
            runtime_schema_result_owner(runtime_schema_into_ptr(RuntimeSchemaHandle::new(schema)))
        });
        let inputs = unsafe { crate::runtime_owned_list(pointers.into()) };
        let output = reml_std_encode_schema_union_schemas_v1(inputs);
        let handle = unsafe { runtime_schema_arc_clone(output) }.unwrap();
        assert_eq!(handle.value.fields["x"].data_type, SchemaDataType::Any);
        assert!(handle.value.fields["x"].required);
        assert!(!handle.value.fields["left"].required);
        assert!(!handle.value.fields["right"].required);
        drop(handle);
        crate::reml_runtime_data_schema_release(output);
        unsafe { dec_ref(inputs) };
    }
}
