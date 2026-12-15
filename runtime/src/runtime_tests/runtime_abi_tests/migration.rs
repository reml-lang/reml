//! Tests migration results, rejection behavior, and ownership.
use super::*;

fn decode_validation_error(result: *mut c_void) -> (String, String) {
    let payload = decode_err_payload(result);
    let fields = unsafe { super::super::p50_errors_record_fields(payload, 2) }
        .expect("ValidationError must store its code and message in a record");
    (unbox_string_value(fields[0]), unbox_string_value(fields[1]))
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_validate_bridge_surfaces_added_field_step() {
    let old = build_schema_value("AuditEnvelope");
    let new = build_schema_value("AuditEnvelope#field=trace_id");

    let result = unsafe { Migration_u002Evalidate_migration(old, new) };
    let payload = decode_ok_payload(result);
    let handle = unsafe {
        &*(super::super::reml_foreign_owner_payload(payload)
            as *const super::super::RuntimeMigrationPlanHandle)
    };
    assert_eq!(
        handle.value.steps.len(),
        1,
        "descriptor-backed schema bridge should yield one added-field step"
    );
    assert!(
        matches!(
            handle.value.steps.first(),
            Some(crate::config::MigrationStep::AddField { name, .. }) if name == "trace_id"
        ),
        "descriptor-backed schema bridge should add trace_id"
    );
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_validate_bridge_surfaces_removed_field_step() {
    let old = build_schema_value("AuditEnvelope#field=trace_id");
    let new = build_schema_value("AuditEnvelope");

    let result = unsafe { Migration_u002Evalidate_migration(old, new) };
    let payload = decode_ok_payload(result);
    let handle = unsafe {
        &*(super::super::reml_foreign_owner_payload(payload)
            as *const super::super::RuntimeMigrationPlanHandle)
    };
    assert_eq!(
        handle.value.steps.len(),
        1,
        "descriptor-backed schema bridge should yield one removed-field step"
    );
    assert!(
        matches!(
            handle.value.steps.first(),
            Some(crate::config::MigrationStep::RemoveField { name, .. }) if name == "trace_id"
        ),
        "descriptor-backed schema bridge should remove trace_id"
    );
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_validate_bridge_surfaces_changed_field_step() {
    let old = build_schema_value("AuditEnvelope#field=trace_id:int");
    let new = build_schema_value("AuditEnvelope#field=trace_id:string");

    let result = unsafe { Migration_u002Evalidate_migration(old, new) };
    let payload = decode_ok_payload(result);
    let handle = unsafe {
        &*(super::super::reml_foreign_owner_payload(payload)
            as *const super::super::RuntimeMigrationPlanHandle)
    };
    assert_eq!(
        handle.value.steps.len(),
        1,
        "descriptor-backed schema bridge should yield one changed-field step"
    );
    assert!(
        matches!(
            handle.value.steps.first(),
            Some(crate::config::MigrationStep::ChangeType {
                name,
                old_type: crate::data::SchemaDataType::Integer,
                new_type: crate::data::SchemaDataType::String,
                breaking: true,
                ..
            }) if name == "trace_id"
        ),
        "descriptor-backed schema bridge should surface trace_id type change"
    );
    assert!(
        handle.value.requires_downtime,
        "type-change migration should require downtime in the current bridge"
    );
    assert_eq!(
        handle.value.data_loss_risk,
        crate::config::MigrationRiskLevel::High,
        "type-change migration should raise risk_level to High"
    );
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_validate_bridge_surfaces_required_changed_step() {
    let old = build_schema_value("AuditEnvelope#field=trace_id:string:required=false");
    let new = build_schema_value("AuditEnvelope#field=trace_id:string:required");

    let result = unsafe { Migration_u002Evalidate_migration(old, new) };
    let payload = decode_ok_payload(result);
    let handle = unsafe {
        &*(super::super::reml_foreign_owner_payload(payload)
            as *const super::super::RuntimeMigrationPlanHandle)
    };
    assert_eq!(
        handle.value.steps.len(),
        1,
        "descriptor-backed schema bridge should yield one required-changed step"
    );
    assert!(
        matches!(
            handle.value.steps.first(),
            Some(crate::config::MigrationStep::ReorganizeData {
                strategy,
                breaking: true,
            }) if strategy.name == "update_field:trace_id"
                && strategy.description.as_deref() == Some("field metadata changed")
                && strategy.affected_entities == vec!["trace_id".to_string()]
        ),
        "descriptor-backed schema bridge should surface trace_id metadata reorganization"
    );
    assert!(
        handle.value.requires_downtime,
        "required-change migration should require downtime in the current bridge"
    );
    assert_eq!(
        handle.value.data_loss_risk,
        crate::config::MigrationRiskLevel::High,
        "required-change migration should raise risk_level to High"
    );
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_validate_bridge_surfaces_name_mismatch() {
    let old = build_schema_value("AuditEnvelope");
    let new = build_schema_value("AuditEnvelopeV2");

    let result = unsafe { Migration_u002Evalidate_migration(old, new) };
    let (code, message) = decode_migration_error(result);
    assert!(
        code == "migration.schema.name_mismatch",
        "migration name mismatch should surface its canonical error code: {code}: {message}"
    );
}

#[cfg(not(feature = "experimental_migration"))]
pub(super) fn migration_validate_bridge_requires_feature_flag() {
    let old = build_schema_value("AuditEnvelope");
    let new = build_schema_value("AuditEnvelope");

    let result = unsafe { Migration_u002Evalidate_migration(old, new) };
    let (code, message) = decode_migration_error(result);
    assert!(
        code == "migration.experimental.disabled",
        "migration bridge should explain missing feature flag: {code}: {message}"
    );
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_estimate_bridge_consumes_validate_plan_handle() {
    let old = build_schema_value("AuditEnvelope");
    let new = build_schema_value("AuditEnvelope");

    let plan = unsafe { Migration_u002Evalidate_migration(old, new) };
    let plan = decode_ok_payload(plan);
    let result = unsafe { Migration_u002Eestimate_migration_cost(plan) };
    let payload = decode_ok_payload(result);
    assert!(
        !payload.is_null(),
        "migration estimate ok payload should remain opaque but non-null"
    );

    let handle = unsafe {
        &*(super::super::reml_foreign_owner_payload(payload)
            as *const super::super::RuntimeMigrationCostHandle)
    };
    assert_eq!(
        handle.value.step_count, 0,
        "identical schema names should keep step_count = 0 in the current bridge"
    );
    assert_eq!(
        handle.value.risk_level,
        crate::config::MigrationRiskLevel::None,
        "identical schema names should keep risk_level = None in the current bridge"
    );
    assert!(
        !handle.value.requires_downtime,
        "identical schema names should not require downtime in the current bridge"
    );
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_unique_payloads_follow_outer_result_last_drop() {
    let plan_releases_before =
        super::super::MIGRATION_PLAN_RELEASES.load(super::super::Ordering::SeqCst);
    let cost_releases_before =
        super::super::MIGRATION_COST_RELEASES.load(super::super::Ordering::SeqCst);
    let backup_releases_before =
        super::super::MIGRATION_BACKUP_RELEASES.load(super::super::Ordering::SeqCst);
    let error_releases_before =
        super::super::MIGRATION_ERROR_RELEASES.load(super::super::Ordering::SeqCst);

    let old = boxed_string_value("LifecycleEnvelope");
    let new = boxed_string_value("LifecycleEnvelope");
    let plan_result = unsafe { Migration_u002Evalidate_migration(old, new) };
    unsafe {
        super::super::dec_ref(old);
        super::super::dec_ref(new);
    }
    let plan = decode_ok_payload(plan_result);
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(plan) },
        super::super::REML_TAG_FOREIGN_OWNER
    );

    let cost_result = unsafe { Migration_u002Eestimate_migration_cost(plan) };
    let cost = decode_ok_payload(cost_result);
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(cost) },
        super::super::REML_TAG_FOREIGN_OWNER
    );
    unsafe {
        super::super::dec_ref(cost_result);
        super::super::dec_ref(plan_result);
    }

    let schema = boxed_string_value("LifecycleEnvelope");
    let backup_path = boxed_path_value("/tmp/reml-lifecycle-envelope.backup");
    let backup_result = unsafe {
        Migration_u002Ebackup_before_migration(
            schema,
            crate::parse::ffi::reml_string_t {
                data: "payload".as_ptr(),
                length: "payload".len() as i64,
            },
            backup_path,
        )
    };
    unsafe {
        super::super::dec_ref(schema);
        super::super::dec_ref(backup_path);
    }
    let backup = decode_ok_payload(backup_result);
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(backup) },
        super::super::REML_TAG_FOREIGN_OWNER
    );
    let restored = unsafe { Migration_u002Erollback_migration(backup) };
    assert_eq!(unbox_string_value(decode_ok_payload(restored)), "payload");
    unsafe {
        super::super::dec_ref(restored);
        super::super::dec_ref(backup_result);
    }

    let invalid_old = boxed_string_value("LifecycleEnvelope");
    let invalid_new = boxed_string_value("LifecycleEnvelopeV2");
    let invalid = unsafe { Migration_u002Evalidate_migration(invalid_old, invalid_new) };
    assert!(unsafe { reml_is_ctor_Err(invalid) });
    let (code, message) = decode_migration_error(invalid);
    assert_eq!(code, "migration.schema.name_mismatch");
    assert!(message.contains("schema name mismatch"));
    unsafe {
        super::super::dec_ref(invalid_old);
        super::super::dec_ref(invalid_new);
        super::super::dec_ref(invalid);
    }

    assert!(
        super::super::MIGRATION_PLAN_RELEASES.load(super::super::Ordering::SeqCst)
            > plan_releases_before
    );
    assert!(
        super::super::MIGRATION_COST_RELEASES.load(super::super::Ordering::SeqCst)
            > cost_releases_before
    );
    assert!(
        super::super::MIGRATION_BACKUP_RELEASES.load(super::super::Ordering::SeqCst)
            > backup_releases_before
    );
    assert!(
        super::super::MIGRATION_ERROR_RELEASES.load(super::super::Ordering::SeqCst)
            > error_releases_before
    );
}

pub(super) fn migration_render_summary_bridge_renders_markdown_from_change_set() {
    let old = build_schema_value("AuditEnvelope#field=trace_id:int");
    let new = build_schema_value("AuditEnvelope#field=trace_id:string");
    let diff = super::super::reml_runtime_data_plan(old, new);
    let summary = unsafe { Migration_u002Erender_summary(diff, build_output_format_markdown()) };
    let rendered = unsafe { super::super::runtime_string_from_abi(summary) };
    assert!(
        rendered.contains("# Migration Summary"),
        "render_summary should expose markdown heading"
    );
    assert!(
        rendered.contains("fields.trace_id"),
        "render_summary should mention changed field path"
    );
    assert!(
        rendered.contains("updated"),
        "render_summary should surface change operation"
    );
}

pub(super) fn migration_diff_to_table_bridge_exposes_changed_field_key_via_map() {
    let old = boxed_string_value("AuditEnvelope#field=trace_id:int");
    let new = boxed_string_value("AuditEnvelope#field=trace_id:string");
    let diff = super::super::reml_runtime_data_plan(old, new);
    unsafe {
        super::super::dec_ref(old);
        super::super::dec_ref(new);
    }
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(diff) },
        super::super::REML_TAG_RECORD
    );
    unsafe { super::super::inc_ref(diff) };
    let table = unsafe { reml_std_db_migration_diff_to_table_v2(diff) };
    unsafe { super::super::dec_ref(diff) };
    assert!(
        !table.is_null(),
        "diff_to_table should return a non-null table handle"
    );
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(table) },
        super::super::REML_TAG_FOREIGN_OWNER
    );
    let map = unsafe { crate::collections_table_abi::reml_table_freeze_checked_v2(table) };
    unsafe { super::super::dec_ref(table) };
    assert!(
        super::super::Map_u002Econtains(
            map,
            crate::parse::ffi::reml_string_t {
                data: "fields.trace_id".as_ptr(),
                length: "fields.trace_id".len() as i64,
            },
        ),
        "diff_to_table should expose changed field path through Table.freeze + Map.contains"
    );
    unsafe {
        let key = boxed_string_value("fields.trace_id");
        let found = crate::collections_map_abi::reml_std_collections_map_get_export(map, key);
        assert!(!found.is_null());
        let value = crate::data_value_abi::runtime_json_from_value(found)
            .expect("差分の値を Json として読める");
        assert_eq!(value.as_serde()["name"], serde_json::json!("trace_id"));
        assert_eq!(
            value.as_serde()["data_type"]["kind"],
            serde_json::json!("string")
        );
        super::super::dec_ref(found);
        super::super::dec_ref(key);
        super::super::dec_ref(map);
        super::super::dec_ref(diff);
    }

    let empty = unsafe { reml_std_db_migration_diff_to_table_v2(std::ptr::null_mut()) };
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(empty) },
        super::super::REML_TAG_FOREIGN_OWNER
    );
    unsafe { super::super::dec_ref(empty) };
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_verify_bridge_accepts_equal_string_payloads() {
    let schema = boxed_string_value("AuditEnvelope");
    let result = unsafe {
        Migration_u002Everify_migration(
            crate::parse::ffi::reml_string_t {
                data: "trace-1".as_ptr(),
                length: "trace-1".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "trace-1".as_ptr(),
                length: "trace-1".len() as i64,
            },
            schema,
        )
    };
    let payload = decode_ok_payload(result);
    assert!(
        !payload.is_null(),
        "verify success should carry unit-like payload in the current bridge"
    );
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(payload) },
        super::super::REML_TAG_STRING
    );
    unsafe {
        super::super::dec_ref(schema);
        super::super::inc_ref(result);
        super::super::dec_ref(result);
    }
    assert!(unsafe { reml_is_ctor_Ok(result) });
    unsafe { super::super::dec_ref(result) };
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_verify_bridge_surfaces_mismatch_error() {
    let schema = boxed_string_value("AuditEnvelope");
    let result = unsafe {
        Migration_u002Everify_migration(
            crate::parse::ffi::reml_string_t {
                data: "trace-1".as_ptr(),
                length: "trace-1".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "trace-2".as_ptr(),
                length: "trace-2".len() as i64,
            },
            schema,
        )
    };
    let (code, message) = decode_validation_error(result);
    assert_eq!(code, "migration.verify.data_mismatch");
    assert_eq!(message, "verification mismatch for schema AuditEnvelope");
    unsafe {
        super::super::dec_ref(schema);
        super::super::dec_ref(result);
    }

    let invalid = unsafe {
        Migration_u002Everify_migration(
            crate::parse::ffi::reml_string_t {
                data: "trace-1".as_ptr(),
                length: "trace-1".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "trace-1".as_ptr(),
                length: "trace-1".len() as i64,
            },
            std::ptr::null_mut(),
        )
    };
    let (code, _) = decode_validation_error(invalid);
    assert_eq!(code, "migration.decode.invalid");
    unsafe { super::super::dec_ref(invalid) };
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_backup_bridge_round_trips_string_payload() {
    let schema = boxed_string_value("AuditEnvelope");
    let path = boxed_path_value("/tmp/audit-envelope.backup");
    let backup = unsafe {
        Migration_u002Ebackup_before_migration(
            schema,
            crate::parse::ffi::reml_string_t {
                data: "trace-1".as_ptr(),
                length: "trace-1".len() as i64,
            },
            path,
        )
    };
    unsafe {
        super::super::dec_ref(schema);
        super::super::dec_ref(path);
    }
    let payload = decode_ok_payload(backup);
    let handle = unsafe {
        &*(super::super::reml_foreign_owner_payload(payload)
            as *const super::super::RuntimeBackupHandle)
    };
    assert_eq!(
        handle.value.path,
        std::path::PathBuf::from("/tmp/audit-envelope.backup"),
        "backup handle should retain path in the current bridge"
    );

    unsafe { super::super::inc_ref(payload) };
    unsafe { super::super::dec_ref(backup) };
    let restored_result = unsafe { Migration_u002Erollback_migration(payload) };
    unsafe { super::super::dec_ref(payload) };
    let restored = decode_ok_payload(restored_result);
    assert_eq!(
        unbox_string_value(restored),
        "trace-1",
        "rollback should restore the backed-up string payload"
    );
    unsafe { super::super::dec_ref(restored_result) };
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_backup_bridge_requires_non_empty_path() {
    let schema = boxed_string_value("AuditEnvelope");
    let path = boxed_path_value("");
    let result = unsafe {
        Migration_u002Ebackup_before_migration(
            schema,
            crate::parse::ffi::reml_string_t {
                data: "trace-1".as_ptr(),
                length: "trace-1".len() as i64,
            },
            path,
        )
    };
    let (code, message) = decode_migration_error(result);
    assert!(
        code == "migration.backup.empty_path",
        "backup empty-path failure should surface canonical error code: {code}: {message}"
    );
    unsafe {
        super::super::dec_ref(schema);
        super::super::dec_ref(path);
        super::super::dec_ref(result);
    }
}

#[cfg(feature = "experimental_migration")]
pub(super) fn migration_rollback_bridge_rejects_null_handle() {
    let result = unsafe { Migration_u002Erollback_migration(std::ptr::null_mut()) };
    let (code, message) = decode_migration_error(result);
    assert!(
        code == "migration.decode.invalid",
        "rollback should reject null backup handle: {code}: {message}"
    );
    unsafe { super::super::dec_ref(result) };
}

#[cfg(not(feature = "experimental_migration"))]
pub(super) fn migration_estimate_bridge_requires_feature_flag() {
    let result = unsafe { Migration_u002Eestimate_migration_cost(std::ptr::null_mut()) };
    let (code, message) = decode_migration_error(result);
    assert!(
        code == "migration.experimental.disabled",
        "migration estimate bridge should explain missing feature flag: {code}: {message}"
    );
}

#[cfg(not(feature = "experimental_migration"))]
pub(super) fn migration_verify_bridge_requires_feature_flag() {
    let schema = build_schema_value("AuditEnvelope");
    let result = unsafe {
        Migration_u002Everify_migration(
            crate::parse::ffi::reml_string_t {
                data: "trace-1".as_ptr(),
                length: "trace-1".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "trace-1".as_ptr(),
                length: "trace-1".len() as i64,
            },
            schema,
        )
    };
    let (code, message) = decode_validation_error(result);
    assert_eq!(code, "migration.experimental.disabled");
    assert_eq!(message, "enable experimental_migration");
    crate::schema_abi::reml_runtime_data_schema_release(schema);
    unsafe { super::super::dec_ref(result) };
}

#[cfg(not(feature = "experimental_migration"))]
pub(super) fn migration_backup_bridge_requires_feature_flag() {
    let result = unsafe {
        Migration_u002Ebackup_before_migration(
            build_schema_value("AuditEnvelope"),
            crate::parse::ffi::reml_string_t {
                data: "trace-1".as_ptr(),
                length: "trace-1".len() as i64,
            },
            boxed_path_value("/tmp/audit-envelope.backup"),
        )
    };
    let (code, message) = decode_migration_error(result);
    assert!(
        code == "migration.experimental.disabled",
        "migration backup bridge should explain missing feature flag: {code}: {message}"
    );
}

#[cfg(not(feature = "experimental_migration"))]
pub(super) fn migration_rollback_bridge_requires_feature_flag() {
    let result = unsafe { Migration_u002Erollback_migration(std::ptr::null_mut()) };
    let (code, message) = decode_migration_error(result);
    assert!(
        code == "migration.experimental.disabled",
        "migration rollback bridge should explain missing feature flag: {code}: {message}"
    );
}
