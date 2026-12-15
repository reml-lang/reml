//! Tests schema results, rejection behavior, and ownership.
use super::*;

pub(super) fn schema_and_patch_typed_arc_enforces_lifetimes_and_handle_types() {
    let schema = build_schema_value("OwnerChecked");
    let patch = unsafe { Schema_u002Eidentity_patch() };
    assert!(super::super::RUNTIME_SCHEMA_HANDLES
        .lock()
        .unwrap()
        .contains(&(schema as usize)));
    assert!(super::super::RUNTIME_SCHEMA_PATCH_HANDLES
        .lock()
        .unwrap()
        .contains(&(patch as usize)));

    assert!(unsafe { super::super::migration_schema_from_value(patch) }.is_err());
    assert!(unsafe { super::super::runtime_schema_patch_from_value(schema) }.is_err());

    super::super::reml_runtime_data_schema_retain(schema);
    super::super::reml_runtime_data_schema_release(schema);
    assert!(unsafe { super::super::migration_schema_from_value(schema) }.is_ok());
    super::super::reml_runtime_data_schema_release(schema);
    assert!(unsafe { super::super::migration_schema_from_value(schema) }.is_err());
    super::super::reml_runtime_data_schema_release(schema);

    super::super::reml_runtime_data_patch_retain(patch);
    super::super::reml_runtime_data_patch_release(patch);
    assert!(unsafe { super::super::runtime_schema_patch_from_value(patch) }.is_ok());
    super::super::reml_runtime_data_patch_release(patch);
    assert!(unsafe { super::super::runtime_schema_patch_from_value(patch) }.is_err());
    super::super::reml_runtime_data_patch_release(patch);
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_validate_bridge_accepts_schema_handles() {
    let old = build_schema_value("AuditEnvelope");
    let new = build_schema_value("AuditEnvelope");

    let result = unsafe { Migration_u002Evalidate_migration(old, new) };
    let payload = decode_ok_payload(result);
    assert!(
        !payload.is_null(),
        "migration validate ok payload should remain opaque but non-null"
    );

    let handle = unsafe {
        &*(super::super::reml_foreign_owner_payload(payload)
            as *const super::super::RuntimeMigrationPlanHandle)
    };
    assert!(
        handle.value.steps.is_empty(),
        "identical schema names should produce an empty migration plan in the current bridge"
    );
}

pub(super) fn schema_plan_bridge_surfaces_added_field_change_set() {
    let old = build_schema_value("AuditEnvelope");
    let new = build_schema_value("AuditEnvelope#field=trace_id");

    let result = unsafe { Schema_u002Eplan(old, new) };
    let change_set = unsafe { super::super::runtime_decode_change_set_payload(result) }
        .expect("plan should decode");
    assert_eq!(
        change_set.summary.added, 1,
        "schema plan bridge should surface one added field"
    );
    assert_eq!(
        change_set.summary.removed, 0,
        "schema plan bridge should not surface removed fields in the added-field case"
    );
    assert_eq!(
        change_set.entries.len(),
        1,
        "schema plan bridge should emit one change-set entry"
    );
    let entry = change_set
        .entries
        .first()
        .expect("change entry should exist");
    assert_eq!(
        entry.path,
        vec!["fields".to_string(), "trace_id".to_string()]
    );
    assert!(
        entry.previous.is_none(),
        "added field should not have previous payload"
    );
    assert!(
        entry.current.is_some(),
        "added field should have current payload"
    );
}

pub(super) fn schema_diff_bridge_surfaces_added_field_payload() {
    let old = build_schema_value("AuditEnvelope");
    let new = build_schema_value("AuditEnvelope#field=trace_id");

    let result = unsafe { Schema_u002Ediff(old, new) };
    let diff = unsafe { super::super::runtime_decode_schema_diff_payload(result) }
        .expect("diff should decode");
    assert_eq!(
        diff.added.len(),
        1,
        "schema diff should surface one added field"
    );
    assert!(
        diff.removed.is_empty(),
        "added-field diff should not surface removed fields"
    );
    assert!(
        diff.changed.is_empty(),
        "added-field diff should not surface changed fields"
    );
    assert_eq!(diff.added[0].name, "trace_id");
}

pub(super) fn schema_diff_bridge_surfaces_removed_field_payload() {
    let old = build_schema_value("AuditEnvelope#field=trace_id");
    let new = build_schema_value("AuditEnvelope");

    let result = unsafe { Schema_u002Ediff(old, new) };
    let diff = unsafe { super::super::runtime_decode_schema_diff_payload(result) }
        .expect("diff should decode");
    assert!(
        diff.added.is_empty(),
        "removed-field diff should not surface added fields"
    );
    assert_eq!(
        diff.removed.len(),
        1,
        "schema diff should surface one removed field"
    );
    assert!(
        diff.changed.is_empty(),
        "removed-field diff should not surface changed fields"
    );
    assert_eq!(diff.removed[0].name, "trace_id");
}

pub(super) fn schema_diff_bridge_surfaces_changed_field_payload() {
    let old = build_schema_value("AuditEnvelope#field=trace_id:string");
    let new = build_schema_value("AuditEnvelope#field=trace_id:int");

    let result = unsafe { Schema_u002Ediff(old, new) };
    let diff = unsafe { super::super::runtime_decode_schema_diff_payload(result) }
        .expect("diff should decode");
    assert!(
        diff.added.is_empty(),
        "changed-field diff should not surface added fields"
    );
    assert!(
        diff.removed.is_empty(),
        "changed-field diff should not surface removed fields"
    );
    assert_eq!(
        diff.changed.len(),
        1,
        "schema diff should surface one changed field"
    );
    assert_eq!(diff.changed[0].name, "trace_id");
    assert_eq!(
        diff.changed[0].attributes.len(),
        1,
        "changed field should currently report one changed attribute"
    );
    assert!(
        diff.changed[0]
            .attributes
            .contains(&crate::data::schema::FieldAttribute::DataType),
        "changed field should report data_type as changed attribute"
    );
    assert!(matches!(
        diff.changed[0].previous.data_type,
        crate::data::SchemaDataType::String
    ));
    assert!(matches!(
        diff.changed[0].current.data_type,
        crate::data::SchemaDataType::Integer
    ));
    assert!(diff.changed[0].previous.required);
    assert!(diff.changed[0].current.required);
    assert_eq!(diff.changed[0].previous.description, None);
    assert_eq!(diff.changed[0].current.description, None);
}

pub(super) fn type_ref_payload_preserves_recursive_schema_types_with_refcounts() {
    let data_type = crate::data::SchemaDataType::map(
        crate::data::SchemaDataType::String,
        crate::data::SchemaDataType::list(crate::data::SchemaDataType::reference("User")),
    );
    let payload = super::super::runtime_box_schema_data_type(&data_type);
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(payload) },
        super::super::REML_TAG_RECORD
    );
    let record = unsafe { &*(payload as *const super::super::RemlRecord) };
    assert_eq!(record.field_count, 1);
    let encoded = unsafe { super::super::config_string_from_value(*record.values) }
        .expect("TypeRef JSON field")
        .expect("TypeRef JSON must be non-null");
    assert!(encoded.contains(super::super::RUNTIME_TYPE_REF_SCHEMA_VERSION));
    assert!(encoded.contains("\"kind\":\"map\""));
    assert!(encoded.contains("\"kind\":\"reference\""));
    assert!(encoded.contains("\"schema\":\"User\""));

    unsafe {
        super::super::inc_ref(payload);
        super::super::dec_ref(payload);
    }
    let decoded = unsafe { super::super::runtime_decode_schema_data_type_payload(payload) }
        .expect("retained TypeRef must remain decodable");
    assert_eq!(decoded, data_type);
    unsafe { super::super::dec_ref(payload) };
}

pub(super) fn type_ref_payload_rejects_corrupt_versions_and_legacy_strings() {
    let invalid_json =
        r#"{"schemaVersion":"reml.std.encode.type-ref/2","dataType":{"kind":"string"}}"#;
    let mut fields = [unsafe { super::super::runtime_box_string(invalid_json) }];
    let invalid = unsafe { reml_record_from(1, fields.as_mut_ptr()) };
    let error = unsafe { super::super::runtime_decode_schema_data_type_payload(invalid) }
        .expect_err("future TypeRef version must fail closed");
    assert!(error.starts_with("data.schema.unsupported_type_ref_version:"));
    unsafe { super::super::dec_ref(invalid) };

    let legacy = unsafe { super::super::runtime_box_string("arbitrary-user-string") };
    let error = unsafe { super::super::runtime_decode_schema_data_type_payload(legacy) }
        .expect_err("unknown legacy label must fail closed");
    assert_eq!(error, "data.schema.type_ref_payload_type");
    unsafe { super::super::dec_ref(legacy) };
}

pub(super) fn field_attribute_descriptor_accepts_only_seven_canonical_labels() {
    use crate::data::schema::FieldAttribute;

    for (label, expected) in [
        ("data_type", FieldAttribute::DataType),
        ("required", FieldAttribute::Required),
        ("description", FieldAttribute::Description),
        ("default_value", FieldAttribute::DefaultValue),
        ("examples", FieldAttribute::Examples),
        ("rules", FieldAttribute::Rules),
        ("metadata", FieldAttribute::Metadata),
    ] {
        assert_eq!(
            super::super::runtime_field_attribute_from_descriptor(label),
            Ok(expected)
        );
    }
    for invalid in ["", "unknown", "defaultvalue", "data-type"] {
        let error = super::super::runtime_field_attribute_from_descriptor(invalid)
            .expect_err("unknown label must fail closed");
        assert!(error.starts_with("data.schema.invalid_field_attribute:"));
    }
}

pub(super) fn schema_diff_bridge_surfaces_changed_required_payload() {
    let old = build_schema_value("AuditEnvelope#field=trace_id:string:required=false");
    let new = build_schema_value("AuditEnvelope#field=trace_id:string:required");

    let result = unsafe { Schema_u002Ediff(old, new) };
    let diff = unsafe { super::super::runtime_decode_schema_diff_payload(result) }
        .expect("diff should decode");
    assert_eq!(diff.changed.len(), 1);
    assert_eq!(diff.changed[0].name, "trace_id");
    assert!(
        diff.changed[0]
            .attributes
            .contains(&crate::data::schema::FieldAttribute::Required),
        "changed field should report required as changed attribute"
    );
    assert!(!diff.changed[0].previous.required);
    assert!(diff.changed[0].current.required);
}

pub(super) fn schema_diff_bridge_surfaces_changed_description_payload() {
    let old = build_schema_value("AuditEnvelope#field=trace_id:string:desc=TraceId");
    let new = build_schema_value("AuditEnvelope#field=trace_id:string:desc=AuditTraceId");

    let result = unsafe { Schema_u002Ediff(old, new) };
    let diff = unsafe { super::super::runtime_decode_schema_diff_payload(result) }
        .expect("diff should decode");
    assert_eq!(diff.changed.len(), 1);
    assert_eq!(diff.changed[0].name, "trace_id");
    assert!(
        diff.changed[0]
            .attributes
            .contains(&crate::data::schema::FieldAttribute::Description),
        "changed field should report description as changed attribute"
    );
    assert_eq!(
        diff.changed[0].previous.description.as_deref(),
        Some("TraceId")
    );
    assert_eq!(
        diff.changed[0].current.description.as_deref(),
        Some("AuditTraceId")
    );
}

pub(super) fn schema_apply_patch_identity_returns_schema_handle() {
    let schema = build_schema_value("AuditEnvelope#field=trace_id:int");
    let patch = unsafe { Schema_u002Eidentity_patch() };

    let result = unsafe { Schema_u002Eapply_patch(schema, patch) };
    let patched = decode_schema_value(result);
    assert_eq!(patched.name, "AuditEnvelope");
    assert!(patched.field("trace_id").is_some());
    assert!(matches!(
        patched.field("trace_id").map(|field| &field.data_type),
        Some(crate::data::SchemaDataType::Integer)
    ));
}

pub(super) fn schema_apply_patch_set_required_updates_field() {
    let schema = build_schema_value("AuditEnvelope#field=trace_id:int:required");
    let patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            false,
        )
    };

    let result = unsafe { Schema_u002Eapply_patch(schema, patch) };
    let patched = decode_schema_value(result);
    let field = patched
        .field("trace_id")
        .expect("trace_id should remain after set_required patch");
    assert!(
        !field.required,
        "set_required patch should flip required to false"
    );
    assert!(matches!(
        field.data_type,
        crate::data::SchemaDataType::Integer
    ));
}

pub(super) fn schema_apply_patch_set_required_is_visible_via_diff_bridge() {
    let original = build_schema_value("AuditEnvelope#field=trace_id:int:required");
    let patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            false,
        )
    };
    let patched = unsafe { Schema_u002Eapply_patch(original, patch) };
    let baseline = build_schema_value("AuditEnvelope#field=trace_id:int:required");
    let diff = unsafe { Schema_u002Ediff(baseline, patched) };
    let decoded = unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
        .expect("patched schema diff should decode");
    assert_eq!(decoded.changed.len(), 1);
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::Required));
    assert!(decoded.changed[0].previous.required);
    assert!(!decoded.changed[0].current.required);
}

pub(super) fn schema_apply_patch_replace_field_type_updates_field() {
    let schema = build_schema_value("AuditEnvelope#field=trace_id:int");
    let patch = unsafe {
        Schema_u002Ereplace_field_type(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "String".as_ptr(),
                length: "String".len() as i64,
            },
        )
    };

    let result = unsafe { Schema_u002Eapply_patch(schema, patch) };
    let patched = decode_schema_value(result);
    let field = patched
        .field("trace_id")
        .expect("trace_id should remain after replace_field_type patch");
    assert!(matches!(
        field.data_type,
        crate::data::SchemaDataType::String
    ));
}

pub(super) fn schema_apply_patch_replace_field_type_is_visible_via_diff_bridge() {
    let original = build_schema_value("AuditEnvelope#field=trace_id:int");
    let patch = unsafe {
        Schema_u002Ereplace_field_type(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "String".as_ptr(),
                length: "String".len() as i64,
            },
        )
    };
    let patched = unsafe { Schema_u002Eapply_patch(original, patch) };
    let baseline = build_schema_value("AuditEnvelope#field=trace_id:int");
    let diff = unsafe { Schema_u002Ediff(baseline, patched) };
    let decoded = unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
        .expect("patched schema diff should decode");
    assert_eq!(decoded.changed.len(), 1);
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::DataType));
    assert!(matches!(
        decoded.changed[0].previous.data_type,
        crate::data::SchemaDataType::Integer
    ));
    assert!(matches!(
        decoded.changed[0].current.data_type,
        crate::data::SchemaDataType::String
    ));
}

pub(super) fn schema_apply_patch_replace_field_type_conflict_right_wins() {
    let schema = build_schema_value("AuditEnvelope#field=trace_id:int");
    let left_patch = unsafe {
        Schema_u002Ereplace_field_type(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "String".as_ptr(),
                length: "String".len() as i64,
            },
        )
    };
    let right_patch = unsafe {
        Schema_u002Ereplace_field_type(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "Int".as_ptr(),
                length: "Int".len() as i64,
            },
        )
    };
    let patch = unsafe { Schema_u002Ecombine_patches(left_patch, right_patch) };

    let result = unsafe { Schema_u002Eapply_patch(schema, patch) };
    let patched = decode_schema_value(result);
    let field = patched
        .field("trace_id")
        .expect("trace_id should remain after replace_field_type conflict patch");
    assert!(matches!(
        field.data_type,
        crate::data::SchemaDataType::Integer
    ));
}

pub(super) fn schema_apply_patch_replace_field_type_conflict_is_visible_via_diff_bridge() {
    let original = build_schema_value("AuditEnvelope#field=trace_id:int");
    let left_patch = unsafe {
        Schema_u002Ereplace_field_type(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "String".as_ptr(),
                length: "String".len() as i64,
            },
        )
    };
    let right_patch = unsafe {
        Schema_u002Ereplace_field_type(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "Int".as_ptr(),
                length: "Int".len() as i64,
            },
        )
    };
    let left_only = unsafe { Schema_u002Eapply_patch(original, left_patch) };
    let patch = unsafe { Schema_u002Ecombine_patches(left_patch, right_patch) };
    let patched = unsafe {
        Schema_u002Eapply_patch(
            build_schema_value("AuditEnvelope#field=trace_id:int"),
            patch,
        )
    };
    let diff = unsafe { Schema_u002Ediff(left_only, patched) };
    let decoded = unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
        .expect("patched schema diff should decode");
    assert_eq!(decoded.changed.len(), 1);
    assert_eq!(decoded.changed[0].attributes.len(), 1);
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::DataType));
    assert!(matches!(
        decoded.changed[0].previous.data_type,
        crate::data::SchemaDataType::String
    ));
    assert!(matches!(
        decoded.changed[0].current.data_type,
        crate::data::SchemaDataType::Integer
    ));
}

pub(super) fn schema_apply_patch_set_description_updates_field() {
    let schema = build_schema_value("AuditEnvelope#field=trace_id:int");
    let patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            boxed_string_value("TraceId"),
        )
    };

    let result = unsafe { Schema_u002Eapply_patch(schema, patch) };
    let patched = decode_schema_value(result);
    let field = patched
        .field("trace_id")
        .expect("trace_id should remain after set_description patch");
    assert_eq!(field.description.as_deref(), Some("TraceId"));
}

pub(super) fn schema_apply_patch_set_description_is_visible_via_diff_bridge() {
    let original = build_schema_value("AuditEnvelope#field=trace_id:int:desc=TraceId");
    let patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            std::ptr::null_mut(),
        )
    };
    let patched = unsafe { Schema_u002Eapply_patch(original, patch) };
    let baseline = build_schema_value("AuditEnvelope#field=trace_id:int:desc=TraceId");
    let diff = unsafe { Schema_u002Ediff(baseline, patched) };
    let decoded = unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
        .expect("patched schema diff should decode");
    assert_eq!(decoded.changed.len(), 1);
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::Description));
    assert_eq!(
        decoded.changed[0].previous.description.as_deref(),
        Some("TraceId")
    );
    assert_eq!(decoded.changed[0].current.description, None);
}

pub(super) fn schema_apply_patch_set_description_conflict_right_wins() {
    let schema = build_schema_value("AuditEnvelope#field=trace_id:int:desc=TraceId");
    let left_patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            std::ptr::null_mut(),
        )
    };
    let right_patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            boxed_string_value("CurrentTraceId"),
        )
    };
    let patch = unsafe { Schema_u002Ecombine_patches(left_patch, right_patch) };

    let result = unsafe { Schema_u002Eapply_patch(schema, patch) };
    let patched = decode_schema_value(result);
    let field = patched
        .field("trace_id")
        .expect("trace_id should remain after set_description conflict patch");
    assert_eq!(field.description.as_deref(), Some("CurrentTraceId"));
}

pub(super) fn schema_apply_patch_set_description_conflict_is_visible_via_diff_bridge() {
    let original = build_schema_value("AuditEnvelope#field=trace_id:int:desc=TraceId");
    let left_patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            std::ptr::null_mut(),
        )
    };
    let right_patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            boxed_string_value("CurrentTraceId"),
        )
    };
    let left_only = unsafe { Schema_u002Eapply_patch(original, left_patch) };
    let patch = unsafe { Schema_u002Ecombine_patches(left_patch, right_patch) };
    let patched = unsafe {
        Schema_u002Eapply_patch(
            build_schema_value("AuditEnvelope#field=trace_id:int:desc=TraceId"),
            patch,
        )
    };
    let diff = unsafe { Schema_u002Ediff(left_only, patched) };
    let decoded = unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
        .expect("patched schema diff should decode");
    assert_eq!(decoded.changed.len(), 1);
    assert_eq!(decoded.changed[0].attributes.len(), 1);
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::Description));
    assert_eq!(decoded.changed[0].previous.description, None);
    assert_eq!(
        decoded.changed[0].current.description.as_deref(),
        Some("CurrentTraceId")
    );
}

pub(super) fn schema_apply_patch_combine_patches_applies_left_then_right() {
    let schema = build_schema_value("AuditEnvelope#field=trace_id:int:required:desc=TraceId");
    let required_patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            false,
        )
    };
    let description_patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            std::ptr::null_mut(),
        )
    };
    let patch = unsafe { Schema_u002Ecombine_patches(required_patch, description_patch) };

    let result = unsafe { Schema_u002Eapply_patch(schema, patch) };
    let patched = decode_schema_value(result);
    let field = patched
        .field("trace_id")
        .expect("trace_id should remain after combined patch");
    assert!(!field.required);
    assert_eq!(field.description, None);
}

pub(super) fn schema_apply_patch_combine_patches_is_visible_via_diff_bridge() {
    let original = build_schema_value("AuditEnvelope#field=trace_id:int:required:desc=TraceId");
    let required_patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            false,
        )
    };
    let description_patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            std::ptr::null_mut(),
        )
    };
    let patch = unsafe { Schema_u002Ecombine_patches(required_patch, description_patch) };
    let patched = unsafe { Schema_u002Eapply_patch(original, patch) };
    let baseline = build_schema_value("AuditEnvelope#field=trace_id:int:required:desc=TraceId");
    let diff = unsafe { Schema_u002Ediff(baseline, patched) };
    let decoded = unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
        .expect("patched schema diff should decode");
    assert_eq!(decoded.changed.len(), 1);
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::Required));
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::Description));
    assert!(decoded.changed[0].previous.required);
    assert!(!decoded.changed[0].current.required);
    assert_eq!(
        decoded.changed[0].previous.description.as_deref(),
        Some("TraceId")
    );
    assert_eq!(decoded.changed[0].current.description, None);
}

pub(super) fn schema_apply_patch_combine_patches_right_wins_on_required_conflict() {
    let schema = build_schema_value("AuditEnvelope#field=trace_id:int:required");
    let left_patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            true,
        )
    };
    let right_patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            false,
        )
    };
    let patch = unsafe { Schema_u002Ecombine_patches(left_patch, right_patch) };

    let result = unsafe { Schema_u002Eapply_patch(schema, patch) };
    let patched = decode_schema_value(result);
    let field = patched
        .field("trace_id")
        .expect("trace_id should remain after conflicting required patch");
    assert!(!field.required);
}

pub(super) fn schema_apply_patch_combine_patches_required_conflict_is_visible_via_diff_bridge() {
    let original = build_schema_value("AuditEnvelope#field=trace_id:int:required");
    let left_patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            true,
        )
    };
    let right_patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            false,
        )
    };
    let patch = unsafe { Schema_u002Ecombine_patches(left_patch, right_patch) };
    let patched = unsafe { Schema_u002Eapply_patch(original, patch) };
    let baseline = build_schema_value("AuditEnvelope#field=trace_id:int:required");
    let diff = unsafe { Schema_u002Ediff(baseline, patched) };
    let decoded = unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
        .expect("patched schema diff should decode");
    assert_eq!(decoded.changed.len(), 1);
    assert_eq!(decoded.changed[0].attributes.len(), 1);
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::Required));
    assert!(decoded.changed[0].previous.required);
    assert!(!decoded.changed[0].current.required);
}

pub(super) fn schema_apply_patch_left_nested_combine_applies_three_operations_in_order() {
    let schema = build_schema_value("AuditEnvelope#field=trace_id:int:required:desc=TraceId");
    let required_patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            false,
        )
    };
    let description_patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            std::ptr::null_mut(),
        )
    };
    let field_type_patch = unsafe {
        Schema_u002Ereplace_field_type(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "String".as_ptr(),
                length: "String".len() as i64,
            },
        )
    };
    let nested_left = unsafe { Schema_u002Ecombine_patches(required_patch, description_patch) };
    let patch = unsafe { Schema_u002Ecombine_patches(nested_left, field_type_patch) };

    let result = unsafe { Schema_u002Eapply_patch(schema, patch) };
    let patched = decode_schema_value(result);
    let field = patched
        .field("trace_id")
        .expect("trace_id should remain after left-nested combined patch");
    assert!(!field.required);
    assert_eq!(field.description, None);
    assert!(matches!(
        field.data_type,
        crate::data::SchemaDataType::String
    ));
}

pub(super) fn schema_apply_patch_left_nested_combine_is_visible_via_diff_bridge() {
    let original = build_schema_value("AuditEnvelope#field=trace_id:int:required:desc=TraceId");
    let required_patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            false,
        )
    };
    let description_patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            std::ptr::null_mut(),
        )
    };
    let field_type_patch = unsafe {
        Schema_u002Ereplace_field_type(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "String".as_ptr(),
                length: "String".len() as i64,
            },
        )
    };
    let nested_left = unsafe { Schema_u002Ecombine_patches(required_patch, description_patch) };
    let patch = unsafe { Schema_u002Ecombine_patches(nested_left, field_type_patch) };
    let patched = unsafe { Schema_u002Eapply_patch(original, patch) };
    let baseline = build_schema_value("AuditEnvelope#field=trace_id:int:required:desc=TraceId");
    let diff = unsafe { Schema_u002Ediff(baseline, patched) };
    let decoded = unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
        .expect("patched schema diff should decode");
    assert_eq!(decoded.changed.len(), 1);
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::Required));
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::Description));
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::DataType));
    assert!(decoded.changed[0].previous.required);
    assert!(!decoded.changed[0].current.required);
    assert_eq!(
        decoded.changed[0].previous.description.as_deref(),
        Some("TraceId")
    );
    assert_eq!(decoded.changed[0].current.description, None);
    assert!(matches!(
        decoded.changed[0].previous.data_type,
        crate::data::SchemaDataType::Integer
    ));
    assert!(matches!(
        decoded.changed[0].current.data_type,
        crate::data::SchemaDataType::String
    ));
}

pub(super) fn schema_apply_patch_left_nested_four_item_combine_preserves_identity() {
    let schema = build_schema_value("AuditEnvelope#field=trace_id:int:required:desc=TraceId");
    let required_patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            false,
        )
    };
    let identity_patch = unsafe { Schema_u002Eidentity_patch() };
    let description_patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            std::ptr::null_mut(),
        )
    };
    let field_type_patch = unsafe {
        Schema_u002Ereplace_field_type(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "String".as_ptr(),
                length: "String".len() as i64,
            },
        )
    };
    let nested01 = unsafe { Schema_u002Ecombine_patches(required_patch, identity_patch) };
    let nested012 = unsafe { Schema_u002Ecombine_patches(nested01, description_patch) };
    let patch = unsafe { Schema_u002Ecombine_patches(nested012, field_type_patch) };

    let result = unsafe { Schema_u002Eapply_patch(schema, patch) };
    let patched = decode_schema_value(result);
    let field = patched
        .field("trace_id")
        .expect("trace_id should remain after four-item left-nested combined patch");
    assert!(!field.required);
    assert_eq!(field.description, None);
    assert!(matches!(
        field.data_type,
        crate::data::SchemaDataType::String
    ));
}

pub(super) fn schema_apply_patch_left_nested_four_item_combine_is_visible_via_diff_bridge() {
    let original = build_schema_value("AuditEnvelope#field=trace_id:int:required:desc=TraceId");
    let required_patch = unsafe {
        Schema_u002Eset_required(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            false,
        )
    };
    let identity_patch = unsafe { Schema_u002Eidentity_patch() };
    let description_patch = unsafe {
        Schema_u002Eset_description(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            std::ptr::null_mut(),
        )
    };
    let field_type_patch = unsafe {
        Schema_u002Ereplace_field_type(
            crate::parse::ffi::reml_string_t {
                data: "trace_id".as_ptr(),
                length: "trace_id".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "String".as_ptr(),
                length: "String".len() as i64,
            },
        )
    };
    let nested01 = unsafe { Schema_u002Ecombine_patches(required_patch, identity_patch) };
    let nested012 = unsafe { Schema_u002Ecombine_patches(nested01, description_patch) };
    let patch = unsafe { Schema_u002Ecombine_patches(nested012, field_type_patch) };
    let patched = unsafe { Schema_u002Eapply_patch(original, patch) };
    let baseline = build_schema_value("AuditEnvelope#field=trace_id:int:required:desc=TraceId");
    let diff = unsafe { Schema_u002Ediff(baseline, patched) };
    let decoded = unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
        .expect("patched schema diff should decode");
    assert_eq!(decoded.changed.len(), 1);
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::Required));
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::Description));
    assert!(decoded.changed[0]
        .attributes
        .contains(&crate::data::schema::FieldAttribute::DataType));
    assert!(decoded.changed[0].previous.required);
    assert!(!decoded.changed[0].current.required);
    assert_eq!(
        decoded.changed[0].previous.description.as_deref(),
        Some("TraceId")
    );
    assert_eq!(decoded.changed[0].current.description, None);
    assert!(matches!(
        decoded.changed[0].previous.data_type,
        crate::data::SchemaDataType::Integer
    ));
    assert!(matches!(
        decoded.changed[0].current.data_type,
        crate::data::SchemaDataType::String
    ));
}

pub(super) fn encode_schema_second_direct_abi_preserves_opaque_owners() {
    let old = crate::data::Schema::builder("Config")
        .version(crate::data::SchemaVersion::new(1, 0, 0))
        .field(crate::data::Field::builder("host", crate::data::SchemaDataType::String).finish())
        .finish();
    let new = crate::data::Schema::builder("Config")
        .field(crate::data::Field::builder("host", crate::data::SchemaDataType::String).finish())
        .field(crate::data::Field::builder("port", crate::data::SchemaDataType::Integer).finish())
        .finish();
    let old_handle =
        super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(old));
    let new_handle =
        super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(new));
    let patch =
        super::super::runtime_schema_patch_into_ptr(super::super::RuntimeSchemaPatchHandle {
            operation: super::super::RuntimeSchemaPatchOperation::Identity,
        });
    let patched = super::super::reml_std_encode_schema_apply_patch_v1(old_handle, patch);
    assert!(!patched.is_null());

    let next = super::super::reml_std_encode_schema_auto_version_schema_v1(old_handle, new_handle);
    let next_value = unsafe {
        super::super::runtime_registered_arc_clone::<super::super::RuntimeSchemaVersionHandle>(
            next,
            &super::super::RUNTIME_SCHEMA_VERSION_HANDLES,
        )
    }
    .expect("auto_version_schema owner");
    assert_eq!(next_value.value, crate::data::SchemaVersion::new(1, 1, 0));
    let compatibility =
        super::super::reml_std_encode_schema_check_compatibility_v1(old_handle, next);
    assert!(
        compatibility.is_null(),
        "Schema handle must not decode as SchemaVersion"
    );

    let old_version =
        super::super::runtime_schema_version_into_ptr(crate::data::SchemaVersion::new(1, 0, 0));
    let compatibility =
        super::super::reml_std_encode_schema_check_compatibility_v1(old_version, next);
    let compatibility =
        unsafe {
            super::super::runtime_registered_arc_clone::<
                super::super::RuntimeCompatibilityResultHandle,
            >(
                compatibility,
                &super::super::RUNTIME_COMPATIBILITY_RESULT_HANDLES,
            )
        }
        .expect("compatibility owner");
    assert!(compatibility.value.compatible);
    assert_eq!(compatibility.value.required_bump, "minor");
}

pub(super) fn encode_schema_quality_and_metric_direct_abi_are_owned() {
    let data = unsafe { reml_box_i64(7) };
    let rules = unsafe { super::super::List_u002Eempty() };
    let fixed = super::super::reml_std_encode_schema_auto_fix_quality_issues_v1(data, rules);
    assert!(unsafe { reml_is_ctor_Ok(fixed) });
    assert_eq!(unsafe { reml_unbox_i64(decode_ok_payload(fixed)) }, 7);

    let stats = super::super::runtime_registered_arc_into_ptr(
        super::super::RuntimeColumnStatsHandle {
            value: crate::data::ColumnStats::zero(),
        },
        &super::super::RUNTIME_COLUMN_STATS_HANDLES,
    );
    let metrics = super::super::reml_std_encode_schema_as_metric_v1(stats);
    let metrics = unsafe { super::super::runtime_collect_ptr_list(metrics) };
    assert_eq!(
        metrics.len(),
        2,
        "zero stats expose count and distinct points"
    );
    let first = unsafe { &*(metrics[0] as *const super::super::RemlRecord) };
    assert_eq!(first.field_count, 5);
    assert_eq!(
        unbox_string_value(unsafe { *first.values }),
        "data.stats.count"
    );
}

pub(super) fn encode_schema_third_direct_abi_executes_all_eight_operations() {
    let old = crate::data::Schema::builder("Config")
        .field(crate::data::Field::builder("host", crate::data::SchemaDataType::String).finish())
        .finish();
    let new = crate::data::Schema::builder("Config")
        .field(crate::data::Field::builder("host", crate::data::SchemaDataType::String).finish())
        .field(crate::data::Field::builder("port", crate::data::SchemaDataType::Integer).finish())
        .finish();
    let old_handle =
        super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(old.clone()));
    let new_handle =
        super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(new.clone()));

    let identity = super::super::reml_std_encode_schema_identity_patch_v1();
    let combined = super::super::reml_std_encode_schema_combine_patches_v1(identity, identity);
    assert!(unsafe { super::super::runtime_schema_patch_from_value(combined).is_ok() });
    let diff = super::super::reml_std_encode_schema_diff_v1(old_handle, new_handle);
    assert_eq!(
        unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
            .expect("canonical diff")
            .added
            .len(),
        1
    );
    let plan = super::super::reml_std_encode_schema_plan_v1(old_handle, new_handle);
    assert_eq!(
        unsafe { super::super::runtime_decode_change_set_payload(plan) }
            .expect("canonical plan")
            .summary
            .added,
        1
    );

    let mut schema_items = [old_handle, new_handle];
    let schemas = unsafe { super::super::reml_array_from(2, schema_items.as_mut_ptr()) };
    let intersection = super::super::reml_std_encode_schema_intersect_schemas_v1(schemas);
    let intersection = unsafe { super::super::runtime_schema_arc_clone(intersection) }
        .expect("schema intersection owner");
    assert_eq!(intersection.value.fields.len(), 1);

    let mut mapping_fields = [unsafe { super::super::runtime_box_string("host -> host") }];
    let mapping = unsafe { super::super::reml_record_from(1, mapping_fields.as_mut_ptr()) };
    let mapped =
        super::super::reml_std_encode_schema_map_schema_v1(old_handle, new_handle, mapping);
    assert!(unsafe { reml_is_ctor_Ok(mapped) });
    let mapped = decode_ok_payload(mapped);
    assert!(unsafe { super::super::runtime_schema_arc_clone(mapped) }.is_some());

    let left_stats = super::super::runtime_registered_arc_into_ptr(
        super::super::RuntimeColumnStatsHandle {
            value: crate::data::ColumnStats::zero(),
        },
        &super::super::RUNTIME_COLUMN_STATS_HANDLES,
    );
    let right_stats = super::super::runtime_registered_arc_into_ptr(
        super::super::RuntimeColumnStatsHandle {
            value: crate::data::ColumnStats::zero(),
        },
        &super::super::RUNTIME_COLUMN_STATS_HANDLES,
    );
    let merged = super::super::reml_std_encode_schema_merge_stats_v1(left_stats, right_stats);
    assert!(unsafe {
        super::super::runtime_registered_arc_clone::<super::super::RuntimeColumnStatsHandle>(
            merged,
            &super::super::RUNTIME_COLUMN_STATS_HANDLES,
        )
    }
    .is_some());

    let json = super::super::runtime_json_value(crate::data::json::Json::from_serde(
        serde_json::json!({"host": "localhost"}),
    ));
    let list = unsafe { super::super::List_u002Epush_back(super::super::List_u002Eempty(), json) };
    let iter = unsafe { super::super::List_u002Eiter(list) };
    let inferred = super::super::reml_std_encode_schema_infer_schema_v1(iter);
    assert!(unsafe { reml_is_ctor_Ok(inferred) });
    let inferred = decode_ok_payload(inferred);
    assert!(unsafe { super::super::runtime_schema_arc_clone(inferred) }.is_some());
}

pub(super) fn encode_schema_third_direct_abi_rejects_invalid_inputs_and_audits_inference() {
    let stale_patch = super::super::reml_std_encode_schema_identity_patch_v1();
    assert!(unsafe {
        super::super::runtime_registered_arc_release::<super::super::RuntimeSchemaPatchHandle>(
            stale_patch,
            &super::super::RUNTIME_SCHEMA_PATCH_HANDLES,
        )
    });
    assert!(super::super::reml_std_encode_schema_combine_patches_v1(
        stale_patch,
        std::ptr::null_mut(),
    )
    .is_null());

    let wrong = unsafe { super::super::runtime_box_string("not-a-schema") };
    assert!(super::super::reml_std_encode_schema_diff_v1(wrong, wrong).is_null());
    assert!(super::super::reml_std_encode_schema_plan_v1(wrong, wrong).is_null());
    assert!(super::super::reml_std_encode_schema_merge_stats_v1(wrong, wrong).is_null());
    let mut wrong_schemas = [wrong];
    let wrong_schemas = unsafe {
        super::super::reml_array_from(wrong_schemas.len() as i64, wrong_schemas.as_mut_ptr())
    };
    assert!(super::super::reml_std_encode_schema_intersect_schemas_v1(wrong_schemas).is_null());

    let from = crate::data::Schema::builder("From")
        .field(crate::data::Field::builder("source", crate::data::SchemaDataType::String).finish())
        .finish();
    let to = crate::data::Schema::builder("To")
        .field(crate::data::Field::builder("target", crate::data::SchemaDataType::String).finish())
        .finish();
    let from = super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(from));
    let to = super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(to));
    let mut invalid_mapping_fields = [unsafe { super::super::runtime_box_string("missing arrow") }];
    let invalid_mapping =
        unsafe { super::super::reml_record_from(1, invalid_mapping_fields.as_mut_ptr()) };
    let invalid_mapping =
        super::super::reml_std_encode_schema_map_schema_v1(from, to, invalid_mapping);
    let mapping_error = decode_err_payload(invalid_mapping) as *const super::super::RemlRecord;
    assert_eq!(unsafe { (*mapping_error).field_count }, 1);
    assert_eq!(
        unbox_string_value(unsafe { *(*mapping_error).values }),
        "data.schema.mapping.invalid_syntax"
    );

    let stats = super::super::runtime_registered_arc_into_ptr(
        super::super::RuntimeColumnStatsHandle {
            value: crate::data::ColumnStats::zero(),
        },
        &super::super::RUNTIME_COLUMN_STATS_HANDLES,
    );
    super::super::reml_runtime_column_stats_retain(stats);
    super::super::reml_runtime_column_stats_release(stats);
    assert!(unsafe {
        super::super::runtime_registered_arc_clone::<super::super::RuntimeColumnStatsHandle>(
            stats,
            &super::super::RUNTIME_COLUMN_STATS_HANDLES,
        )
    }
    .is_some());
    super::super::reml_runtime_column_stats_release(stats);
    assert!(unsafe {
        super::super::runtime_registered_arc_clone::<super::super::RuntimeColumnStatsHandle>(
            stats,
            &super::super::RUNTIME_COLUMN_STATS_HANDLES,
        )
    }
    .is_none());

    let audit_before = crate::capability::registry::CapabilityRegistry::registry()
        .capability_checks()
        .into_iter()
        .filter(|event| event.event_kind() == Some("data.schema.infer"))
        .count();
    let releases_before =
        super::super::RUNTIME_ITER_VALUE_RELEASES.load(std::sync::atomic::Ordering::SeqCst);
    let empty_iter = super::super::runtime_box_iter_values_owned(Vec::new());
    let inferred = super::super::reml_std_encode_schema_infer_schema_v1(empty_iter);
    assert!(unsafe { reml_is_ctor_Err(inferred) });
    let data_error = decode_err_payload(inferred);
    let data_error_payload = unsafe { super::super::reml_foreign_owner_payload(data_error) }
        as *const super::super::RuntimeDataErrorValue;
    assert_eq!(
        unbox_string_value(unsafe { (*data_error_payload).violation }),
        "data.infer.empty_samples"
    );
    assert!(
        super::super::RUNTIME_ITER_VALUE_RELEASES.load(std::sync::atomic::Ordering::SeqCst)
            > releases_before,
        "owned sample iterator must be released on typed failure"
    );
    let inference_events =
        crate::capability::registry::CapabilityRegistry::registry().capability_checks();
    let event = inference_events
        .iter()
        .rev()
        .find(|event| event.event_kind() == Some("data.schema.infer"))
        .expect("infer_schema audit event");
    assert_eq!(
        event.envelope.metadata.get("inference.status"),
        Some(&serde_json::Value::String("error".into()))
    );
    assert!(
        inference_events
            .iter()
            .filter(|event| event.event_kind() == Some("data.schema.infer"))
            .count()
            > audit_before
    );
}

pub(super) fn encode_schema_third_aggregates_are_independent_from_borrowed_inputs() {
    let old = crate::data::Schema::builder("Old")
        .field(crate::data::Field::builder("shared", crate::data::SchemaDataType::String).finish())
        .finish();
    let next = crate::data::Schema::builder("Next")
        .field(crate::data::Field::builder("shared", crate::data::SchemaDataType::String).finish())
        .field(crate::data::Field::builder("added", crate::data::SchemaDataType::Integer).finish())
        .finish();
    let old_handle =
        super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(old));
    let next_handle =
        super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(next));
    let diff = super::super::reml_std_encode_schema_diff_v1(old_handle, next_handle);
    let plan = super::super::reml_std_encode_schema_plan_v1(old_handle, next_handle);
    let mut schemas = [old_handle, next_handle];
    let schemas = unsafe { super::super::reml_array_from(2, schemas.as_mut_ptr()) };
    let intersection = super::super::reml_std_encode_schema_intersect_schemas_v1(schemas);
    let mut mapping_fields = [unsafe { super::super::runtime_box_string("shared -> shared") }];
    let mapping = unsafe { super::super::reml_record_from(1, mapping_fields.as_mut_ptr()) };
    let mapped =
        super::super::reml_std_encode_schema_map_schema_v1(old_handle, next_handle, mapping);

    super::super::reml_runtime_data_schema_release(old_handle);
    super::super::reml_runtime_data_schema_release(next_handle);
    assert_eq!(
        unsafe { super::super::runtime_decode_schema_diff_payload(diff) }
            .expect("independent diff")
            .added
            .len(),
        1
    );
    assert_eq!(
        unsafe { super::super::runtime_decode_change_set_payload(plan) }
            .expect("independent plan")
            .summary
            .added,
        1
    );
    assert!(unsafe { super::super::runtime_schema_arc_clone(intersection) }.is_some());
    assert!(unsafe { reml_is_ctor_Ok(mapped) });
    let mapped = decode_ok_payload(mapped);
    assert!(unsafe { super::super::runtime_schema_arc_clone(mapped) }.is_some());
}

pub(super) fn encode_schema_fourth_direct_abi_executes_all_eight_operations() {
    let source = crate::data::Schema::builder("Source")
        .field(crate::data::Field::builder("id", crate::data::SchemaDataType::Integer).finish())
        .field(crate::data::Field::builder("name", crate::data::SchemaDataType::String).finish())
        .finish();
    let source_handle =
        super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(source));

    let mut projected_names = [boxed_string_value("name")];
    let projected_names = unsafe {
        super::super::reml_array_from(projected_names.len() as i64, projected_names.as_mut_ptr())
    };
    let projected_handle =
        super::super::reml_std_encode_schema_project_schema_v1(source_handle, projected_names);
    let projected = unsafe { super::super::runtime_schema_arc_clone(projected_handle) }
        .expect("project_schema should return a typed Schema owner");
    assert_eq!(
        projected.value.fields.keys().collect::<Vec<_>>(),
        vec!["name"]
    );

    let required = unsafe { super::super::reml_box_bool(0) };
    let required_patch =
        super::super::reml_std_encode_schema_set_required_v1(boxed_string_value("id"), required);
    let type_patch = super::super::reml_std_encode_schema_replace_field_type_v1(
        boxed_string_value("id"),
        boxed_string_value("Number"),
    );
    let description_patch = super::super::reml_std_encode_schema_set_description_v1(
        boxed_string_value("id"),
        boxed_string_value("identifier"),
    );
    for patch in [required_patch, type_patch, description_patch] {
        assert!(unsafe { super::super::runtime_schema_patch_from_value(patch) }.is_ok());
    }

    P50_ENCODE_SCHEMA_BUILD_CALL_COUNT.store(0, std::sync::atomic::Ordering::SeqCst);
    let build = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            p50_encode_schema_build_callback as *mut c_void,
        )
    };
    let built_handle =
        super::super::reml_std_encode_schema_schema_v1(boxed_string_value("Built"), build);
    let built = unsafe { super::super::runtime_schema_arc_clone(built_handle) }
        .expect("schema should return a typed Schema owner");
    assert_eq!(built.value.name, "Built");
    assert_eq!(
        P50_ENCODE_SCHEMA_BUILD_CALL_COUNT.load(std::sync::atomic::Ordering::SeqCst),
        1
    );

    let mut union_items = [source_handle, projected_handle];
    let union_items = unsafe {
        super::super::reml_array_from(union_items.len() as i64, union_items.as_mut_ptr())
    };
    let union = super::super::reml_std_encode_schema_union_schemas_v1(union_items);
    let union = unsafe { super::super::runtime_schema_arc_clone(union) }
        .expect("union_schemas should return a typed Schema owner");
    assert_eq!(union.value.fields.len(), 2);

    let data = boxed_string_value("payload");
    let transformed =
        super::super::reml_std_encode_schema_transform_data_v1(data, source_handle, source_handle);
    assert!(unsafe { reml_is_ctor_Ok(transformed) });
    assert_eq!(
        unbox_string_value(decode_ok_payload(transformed)),
        "payload"
    );

    let stats = super::super::runtime_registered_arc_into_ptr(
        super::super::RuntimeColumnStatsHandle {
            value: crate::data::ColumnStats::zero(),
        },
        &super::super::RUNTIME_COLUMN_STATS_HANDLES,
    );
    let json = super::super::runtime_json_value(crate::data::json::Json::from_serde(
        serde_json::json!(42),
    ));
    let values = super::super::runtime_box_iter_values_owned(vec![json]);
    let updated = super::super::reml_std_encode_schema_update_stats_v1(stats, values);
    assert!(unsafe { reml_is_ctor_Ok(updated) });
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(decode_ok_payload(updated)) },
        super::super::REML_TAG_FOREIGN_OWNER
    );
}

pub(super) fn encode_schema_fourth_direct_abi_rejects_invalid_inputs_and_preserves_typed_failures()
{
    let wrong = boxed_string_value("not-a-schema");
    let mut invalid_fields = [unsafe { super::super::reml_box_i64(1) }];
    let invalid_fields = unsafe {
        super::super::reml_array_from(invalid_fields.len() as i64, invalid_fields.as_mut_ptr())
    };
    assert!(
        super::super::reml_std_encode_schema_project_schema_v1(wrong, invalid_fields).is_null()
    );
    assert!(super::super::reml_std_encode_schema_replace_field_type_v1(
        boxed_string_value("id"),
        unsafe { super::super::reml_box_i64(1) },
    )
    .is_null());
    assert!(super::super::reml_std_encode_schema_set_required_v1(
        boxed_string_value("id"),
        boxed_string_value("true"),
    )
    .is_null());
    assert!(super::super::reml_std_encode_schema_set_description_v1(
        boxed_string_value("id"),
        unsafe { super::super::reml_box_i64(1) },
    )
    .is_null());
    assert!(super::super::reml_std_encode_schema_schema_v1(
        boxed_string_value("Invalid"),
        boxed_string_value("not-a-closure"),
    )
    .is_null());

    let from = crate::data::Schema::builder("From")
        .field(crate::data::Field::builder("source", crate::data::SchemaDataType::String).finish())
        .finish();
    let to = crate::data::Schema::builder("To")
        .field(crate::data::Field::builder("target", crate::data::SchemaDataType::String).finish())
        .finish();
    let from = super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(from));
    let to = super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(to));
    let incompatible = super::super::reml_std_encode_schema_transform_data_v1(
        boxed_string_value("payload"),
        from,
        to,
    );
    let transform_error = decode_err_payload(incompatible) as *const super::super::RemlRecord;
    assert_eq!(unsafe { (*transform_error).field_count }, 1);
    assert_eq!(
        unbox_string_value(unsafe { *(*transform_error).values }),
        "data.schema.transform.incompatible_schema"
    );
    for (from, to, expected) in [
        (wrong, to, "data.schema.transform.invalid_from"),
        (from, wrong, "data.schema.transform.invalid_to"),
        (from, to, "data.schema.transform.invalid_data"),
    ] {
        let data = if expected.ends_with("invalid_data") {
            std::ptr::null_mut()
        } else {
            boxed_string_value("payload")
        };
        let result = super::super::reml_std_encode_schema_transform_data_v1(data, from, to);
        let error = decode_err_payload(result) as *const super::super::RemlRecord;
        assert_eq!(unbox_string_value(unsafe { *(*error).values }), expected);
    }

    let duplicate = crate::data::quality_stats::HistogramBucket {
        label: "same".into(),
        min: 0.0,
        max: 1.0,
        count: 1,
    };
    let mut invalid_stats = crate::data::ColumnStats::zero();
    invalid_stats.histogram = vec![duplicate.clone(), duplicate];
    let stats = super::super::runtime_registered_arc_into_ptr(
        super::super::RuntimeColumnStatsHandle {
            value: invalid_stats,
        },
        &super::super::RUNTIME_COLUMN_STATS_HANDLES,
    );
    let releases_before =
        super::super::RUNTIME_ITER_VALUE_RELEASES.load(std::sync::atomic::Ordering::SeqCst);
    let values = super::super::runtime_box_iter_values_owned(Vec::new());
    let failed = super::super::reml_std_encode_schema_update_stats_v1(stats, values);
    assert!(unsafe { reml_is_ctor_Err(failed) });
    let diagnostic = decode_err_payload(failed) as *const super::super::RemlRecord;
    assert_eq!(unsafe { (*diagnostic).field_count }, 23);
    assert_eq!(
        unbox_string_value(unsafe { *(*diagnostic).values.add(7) }),
        "data.stats.invalid_bucket"
    );
    assert!(
        super::super::RUNTIME_ITER_VALUE_RELEASES.load(std::sync::atomic::Ordering::SeqCst)
            > releases_before,
        "owned values iterator must be released on typed stats failure"
    );
}

pub(super) fn encode_schema_fourth_outputs_own_their_state_and_release_nested_stats() {
    let source = crate::data::Schema::builder("Source")
        .field(
            crate::data::Field::builder("value", crate::data::SchemaDataType::Integer)
                .required(true)
                .finish(),
        )
        .finish();
    let source =
        super::super::runtime_schema_into_ptr(super::super::RuntimeSchemaHandle::new(source));
    let mut names = [boxed_string_value("value"), boxed_string_value("value")];
    let names = unsafe { super::super::reml_array_from(2, names.as_mut_ptr()) };
    let projected = super::super::reml_std_encode_schema_project_schema_v1(source, names);
    let mut schemas = [source, projected];
    let schemas = unsafe { super::super::reml_array_from(2, schemas.as_mut_ptr()) };
    let union = super::super::reml_std_encode_schema_union_schemas_v1(schemas);
    super::super::reml_runtime_data_schema_release(source);
    super::super::reml_runtime_data_schema_release(projected);
    let union = unsafe { super::super::runtime_schema_arc_clone(union) }
        .expect("union must own fields independently from borrowed schemas");
    assert_eq!(union.value.fields.len(), 1);
    assert!(union.value.fields["value"].required);

    let empty = super::super::reml_std_encode_schema_union_schemas_v1(std::ptr::null_mut());
    let empty = unsafe { super::super::runtime_schema_arc_clone(empty) }
        .expect("empty union must be a valid schema");
    assert_eq!(empty.value.name, "Union");
    assert!(empty.value.fields.is_empty());

    let stats = super::super::runtime_registered_arc_into_ptr(
        super::super::RuntimeColumnStatsHandle {
            value: crate::data::ColumnStats::zero(),
        },
        &super::super::RUNTIME_COLUMN_STATS_HANDLES,
    );
    let json =
        super::super::runtime_json_value(crate::data::json::Json::from_serde(serde_json::json!(7)));
    let releases_before =
        super::super::RUNTIME_ITER_VALUE_RELEASES.load(std::sync::atomic::Ordering::SeqCst);
    let values = super::super::runtime_box_iter_values_owned(vec![json]);
    let updated = super::super::reml_std_encode_schema_update_stats_v1(stats, values);
    let owner = decode_ok_payload(updated);
    let payload = unsafe { super::super::reml_foreign_owner_payload(owner) }
        as *const super::super::RuntimeColumnStatsResultOwner;
    assert_eq!(
        unsafe { (*payload).magic },
        super::super::RUNTIME_COLUMN_STATS_RESULT_OWNER_MAGIC
    );
    let inner = unsafe { (*payload).inner };
    let updated_stats = unsafe {
        super::super::runtime_registered_arc_clone::<super::super::RuntimeColumnStatsHandle>(
            inner,
            &super::super::RUNTIME_COLUMN_STATS_HANDLES,
        )
    }
    .expect("result owner must retain the nested ColumnStats handle");
    assert_eq!(updated_stats.value.count, 1);
    drop(updated_stats);
    assert!(
        super::super::RUNTIME_ITER_VALUE_RELEASES.load(std::sync::atomic::Ordering::SeqCst)
            > releases_before,
        "owned values iterator must be released on success"
    );
    unsafe { super::super::dec_ref(updated) };
    assert!(unsafe {
        super::super::runtime_registered_arc_clone::<super::super::RuntimeColumnStatsHandle>(
            inner,
            &super::super::RUNTIME_COLUMN_STATS_HANDLES,
        )
    }
    .is_none());
}

pub(super) fn encode_schema_fifth_validate_data_quality_preserves_order_and_diagnostics() {
    fn rule(
        name: &str,
        severity_tag: i32,
        callback: unsafe extern "C" fn(*mut c_void, i64, *mut *mut c_void) -> *mut c_void,
    ) -> *mut c_void {
        unsafe {
            super::super::runtime_owned_record(vec![
                super::super::runtime_box_string(name),
                super::super::runtime_box_string("fixture rule"),
                reml_closure_new(std::ptr::null_mut(), callback as *mut c_void),
                super::super::reml_adt_new(severity_tag, std::ptr::null_mut()),
            ])
        }
    }

    P50_ENCODE_QUALITY_CALLBACK_ORDER.lock().unwrap().clear();
    let warning = rule("warning", 1, p50_encode_quality_warning_callback);
    let critical = rule("critical", 3, p50_encode_quality_critical_callback);
    let rules = unsafe { super::super::runtime_owned_list(vec![warning, critical]) };
    let data = super::super::runtime_box_iter_values_owned(vec![
        unsafe { super::super::reml_box_i64(1) },
        unsafe { super::super::reml_box_i64(-1) },
    ]);
    let releases_before =
        super::super::RUNTIME_ITER_VALUE_RELEASES.load(std::sync::atomic::Ordering::SeqCst);

    let report = super::super::reml_std_encode_schema_validate_data_quality_v1(data, rules);
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(report) },
        super::super::REML_TAG_RECORD
    );
    let report_value = unsafe { &*(report as *const super::super::RemlRecord) };
    assert_eq!(report_value.field_count, 4);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(*report_value.values) },
        4
    );
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(*report_value.values.add(1)) },
        2
    );
    assert!(unsafe { super::super::reml_is_ctor_tag(*report_value.values.add(2), 3) });
    assert_eq!(
        *P50_ENCODE_QUALITY_CALLBACK_ORDER.lock().unwrap(),
        vec![11, 12, -9, -8]
    );
    assert!(
        super::super::RUNTIME_ITER_VALUE_RELEASES.load(std::sync::atomic::Ordering::SeqCst)
            > releases_before,
        "owned data iterator must be released after all callbacks"
    );

    let findings = unsafe { super::super::runtime_collect_ptr_list(*report_value.values.add(3)) };
    assert_eq!(findings.len(), 2);
    for (finding, expected_rule, expected_code) in [
        (findings[0], "warning", "data.quality.warning"),
        (findings[1], "critical", "data.quality.critical"),
    ] {
        let finding = unsafe { &*(finding as *const super::super::RemlRecord) };
        assert_eq!(finding.field_count, 3);
        assert_eq!(
            unbox_string_value(unsafe { *finding.values }),
            expected_rule
        );
        let violation = unsafe { &*(*finding.values.add(2) as *const super::super::RemlRecord) };
        assert_eq!(violation.field_count, 1);
        let diagnostic = unsafe { &*(*violation.values as *const super::super::RemlRecord) };
        assert_eq!(diagnostic.field_count, 23);
        assert_eq!(
            unbox_string_value(unsafe { *diagnostic.values.add(7) }),
            expected_code
        );
    }

    unsafe {
        super::super::inc_ref(report);
        super::super::dec_ref(report);
        super::super::dec_ref(report);
        super::super::dec_ref(rules);
    }
}

pub(super) fn encode_schema_fifth_validate_data_quality_handles_empty_and_invalid_rules() {
    let empty = super::super::reml_std_encode_schema_validate_data_quality_v1(
        super::super::runtime_box_iter_values_owned(Vec::new()),
        std::ptr::null_mut(),
    );
    let empty_report = unsafe { &*(empty as *const super::super::RemlRecord) };
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(*empty_report.values) },
        0
    );
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(*empty_report.values.add(1)) },
        0
    );
    assert!(unsafe { super::super::reml_is_ctor_tag(*empty_report.values.add(2), 0) });
    assert!(unsafe {
        super::super::runtime_collect_ptr_list(*empty_report.values.add(3)).is_empty()
    });

    let releases_before =
        super::super::RUNTIME_ITER_VALUE_RELEASES.load(std::sync::atomic::Ordering::SeqCst);
    let invalid_rule =
        unsafe { super::super::runtime_owned_record(vec![boxed_string_value("bad")]) };
    let invalid_rules = unsafe { super::super::runtime_owned_list(vec![invalid_rule]) };
    let rejected = super::super::reml_std_encode_schema_validate_data_quality_v1(
        super::super::runtime_box_iter_values_owned(vec![unsafe { super::super::reml_box_i64(1) }]),
        invalid_rules,
    );
    assert!(rejected.is_null());
    assert!(
        super::super::RUNTIME_ITER_VALUE_RELEASES.load(std::sync::atomic::Ordering::SeqCst)
            > releases_before,
        "owned iterator must be released when rule decoding fails"
    );
    unsafe {
        super::super::dec_ref(invalid_rules);
        super::super::dec_ref(empty);
    }
}
