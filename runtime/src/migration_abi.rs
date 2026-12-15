//! Migration feature boundary, owned handles, and summary projection.
use super::change_set_abi::runtime_decode_change_set_payload;
use super::collections_table_abi::runtime_table_insert_owned_local;
use super::data_value_abi::runtime_json_value;
use super::schema_abi::migration_schema_from_value;
use super::{
    config_string_from_value, reml_foreign_owner_new, reml_is_ctor_tag, reml_private_table_new,
    reml_result_err_payload, runtime_box_string, runtime_owned_record, runtime_string_from_abi,
    runtime_string_to_abi,
};
#[cfg(feature = "experimental_migration")]
use super::{
    ok_result, reml_foreign_owner_payload, reml_get_type_tag, runtime_config_unit_payload,
    REML_TAG_FOREIGN_OWNER,
};
use std::ffi::c_void;
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(feature = "experimental_migration")]
#[repr(C)]
#[derive(Debug)]
pub(super) struct RuntimeMigrationPlanHandle {
    pub(super) value: crate::config::MigrationPlan,
}

#[cfg(feature = "experimental_migration")]
#[repr(C)]
#[derive(Debug)]
pub(super) struct RuntimeMigrationCostHandle {
    pub(super) value: crate::config::MigrationCost,
}

#[cfg(feature = "experimental_migration")]
#[repr(C)]
#[derive(Debug)]
pub(super) struct RuntimeBackupHandle {
    pub(super) value: crate::config::BackupHandle,
    pub(super) payload: String,
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct RuntimeMigrationErrorHandle {
    pub(super) code: String,
    pub(super) message: String,
}

#[cfg(all(test, feature = "experimental_migration"))]
pub(super) static MIGRATION_PLAN_RELEASES: AtomicUsize = AtomicUsize::new(0);
#[cfg(all(test, feature = "experimental_migration"))]
pub(super) static MIGRATION_COST_RELEASES: AtomicUsize = AtomicUsize::new(0);
#[cfg(all(test, feature = "experimental_migration"))]
pub(super) static MIGRATION_BACKUP_RELEASES: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
pub(super) static MIGRATION_ERROR_RELEASES: AtomicUsize = AtomicUsize::new(0);

extern "C" fn release_migration_error_owner(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeMigrationErrorHandle) });
        #[cfg(test)]
        MIGRATION_ERROR_RELEASES.fetch_add(1, Ordering::SeqCst);
    }
}

fn migration_error_result(code: impl Into<String>, message: impl Into<String>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeMigrationErrorHandle {
        code: code.into(),
        message: message.into(),
    })) as *mut c_void;
    let owner =
        unsafe { reml_foreign_owner_new(payload, release_migration_error_owner as *mut c_void) };
    unsafe { reml_result_err_payload(owner) }
}

fn validation_result_err(code: &str, message: &str) -> *mut c_void {
    unsafe {
        let error =
            runtime_owned_record(vec![runtime_box_string(code), runtime_box_string(message)]);
        reml_result_err_payload(error)
    }
}

#[derive(Clone, Copy)]
enum RuntimeMigrationSummaryOutputFormat {
    Json,
    Markdown,
    Human,
}

fn migration_summary_output_format_from_value(
    value: *mut c_void,
) -> RuntimeMigrationSummaryOutputFormat {
    let is_tag = |tag| unsafe { reml_is_ctor_tag(value, tag) };
    if is_tag(0) {
        RuntimeMigrationSummaryOutputFormat::Json
    } else if is_tag(2) {
        RuntimeMigrationSummaryOutputFormat::Human
    } else {
        RuntimeMigrationSummaryOutputFormat::Markdown
    }
}

fn runtime_render_migration_summary(
    diff: &crate::data::ChangeSet,
    format: RuntimeMigrationSummaryOutputFormat,
) -> String {
    match format {
        RuntimeMigrationSummaryOutputFormat::Json => migration_summary_json(diff),
        RuntimeMigrationSummaryOutputFormat::Markdown => migration_summary_markdown(diff),
        RuntimeMigrationSummaryOutputFormat::Human => migration_summary_human(diff),
    }
}

fn migration_summary_json(diff: &crate::data::ChangeSet) -> String {
    serde_json::json!({
        "summary": {
            "added": diff.summary.added,
            "removed": diff.summary.removed,
            "updated": diff.summary.updated,
            "total": diff.summary.total(),
        },
        "entries": diff.entries.iter().map(|entry| {
            serde_json::json!({
                "op": migration_operation_name(entry.op),
                "path": entry.path.join("."),
            })
        }).collect::<Vec<_>>(),
    })
    .to_string()
}

fn migration_summary_markdown(diff: &crate::data::ChangeSet) -> String {
    let mut lines = vec![format!(
        "# Migration Summary\n\n- added: {}\n- removed: {}\n- updated: {}\n- total: {}",
        diff.summary.added,
        diff.summary.removed,
        diff.summary.updated,
        diff.summary.total()
    )];
    if !diff.entries.is_empty() {
        lines.push("\n| op | path |".into());
        lines.push("| --- | --- |".into());
        for entry in &diff.entries {
            let op = migration_operation_name(entry.op);
            lines.push(format!("| {op} | {} |", entry.path.join(".")));
        }
    }
    lines.join("\n")
}

fn migration_summary_human(diff: &crate::data::ChangeSet) -> String {
    let mut lines = vec![format!(
        "migration summary: total={} added={} removed={} updated={}",
        diff.summary.total(),
        diff.summary.added,
        diff.summary.removed,
        diff.summary.updated
    )];
    for entry in &diff.entries {
        let op = migration_operation_name(entry.op);
        lines.push(format!("{op}: {}", entry.path.join(".")));
    }
    lines.join("\n")
}

fn migration_operation_name(op: crate::data::ChangeOperation) -> &'static str {
    match op {
        crate::data::ChangeOperation::Added => "added",
        crate::data::ChangeOperation::Removed => "removed",
        crate::data::ChangeOperation::Updated => "updated",
    }
}

#[cfg(feature = "experimental_migration")]
unsafe fn migration_plan_from_value(
    value: *mut c_void,
) -> Result<crate::config::MigrationPlan, String> {
    if value.is_null() {
        return Err("migration plan handle is null".into());
    }
    if unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return Err("migration plan handle is not a foreign owner".into());
    }
    let payload = unsafe { reml_foreign_owner_payload(value) };
    if payload.is_null() {
        return Err("migration plan payload is null".into());
    }
    let handle = unsafe { &*(payload as *const RuntimeMigrationPlanHandle) };
    Ok(handle.value.clone())
}

#[cfg(feature = "experimental_migration")]
unsafe fn migration_backup_from_value(
    value: *mut c_void,
) -> Result<*const RuntimeBackupHandle, String> {
    if value.is_null() {
        return Err("backup handle is null".into());
    }
    if unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return Err("backup handle is not a foreign owner".into());
    }
    let payload = unsafe { reml_foreign_owner_payload(value) };
    if payload.is_null() {
        return Err("backup payload is null".into());
    }
    Ok(payload as *const RuntimeBackupHandle)
}

#[cfg(feature = "experimental_migration")]
extern "C" fn release_migration_plan_owner(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeMigrationPlanHandle) });
        #[cfg(test)]
        MIGRATION_PLAN_RELEASES.fetch_add(1, Ordering::SeqCst);
    }
}

#[cfg(feature = "experimental_migration")]
fn make_migration_plan_owner(value: crate::config::MigrationPlan) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeMigrationPlanHandle { value })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_migration_plan_owner as *mut c_void) }
}

#[cfg(feature = "experimental_migration")]
extern "C" fn release_migration_cost_owner(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeMigrationCostHandle) });
        #[cfg(test)]
        MIGRATION_COST_RELEASES.fetch_add(1, Ordering::SeqCst);
    }
}

#[cfg(feature = "experimental_migration")]
fn make_migration_cost_owner(value: crate::config::MigrationCost) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeMigrationCostHandle { value })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_migration_cost_owner as *mut c_void) }
}

#[cfg(feature = "experimental_migration")]
extern "C" fn release_backup_owner(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeBackupHandle) });
        #[cfg(test)]
        MIGRATION_BACKUP_RELEASES.fetch_add(1, Ordering::SeqCst);
    }
}

#[cfg(feature = "experimental_migration")]
fn make_backup_owner(value: crate::config::BackupHandle, payload: String) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeBackupHandle { value, payload })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_backup_owner as *mut c_void) }
}

#[export_name = "Migration_u002Evalidate_migration"]
pub extern "C" fn reml_runtime_migration_validate_migration(
    old: *mut c_void,
    new: *mut c_void,
) -> *mut c_void {
    let old = match unsafe { migration_schema_from_value(old) } {
        Ok(schema) => schema,
        Err(message) => return migration_error_result("migration.decode.invalid", message),
    };
    let new = match unsafe { migration_schema_from_value(new) } {
        Ok(schema) => schema,
        Err(message) => return migration_error_result("migration.decode.invalid", message),
    };

    #[cfg(feature = "experimental_migration")]
    {
        match crate::config::validate_migration(&old, &new) {
            Ok(plan) => ok_result(make_migration_plan_owner(plan)),
            Err(error) => migration_error_result(error.code, error.message),
        }
    }

    #[cfg(not(feature = "experimental_migration"))]
    {
        let _ = (old, new);
        migration_error_result(
            "migration.experimental.disabled",
            "enable experimental_migration",
        )
    }
}

#[export_name = "Migration_u002Eestimate_migration_cost"]
pub extern "C" fn reml_runtime_migration_estimate_migration_cost(plan: *mut c_void) -> *mut c_void {
    #[cfg(feature = "experimental_migration")]
    {
        let plan = match unsafe { migration_plan_from_value(plan) } {
            Ok(plan) => plan,
            Err(message) => return migration_error_result("migration.decode.invalid", message),
        };
        let cost = crate::config::estimate_migration_cost(&plan);
        ok_result(make_migration_cost_owner(cost))
    }

    #[cfg(not(feature = "experimental_migration"))]
    {
        let _ = plan;
        migration_error_result(
            "migration.experimental.disabled",
            "enable experimental_migration",
        )
    }
}

#[export_name = "Migration_u002Erender_summary"]
pub extern "C" fn reml_runtime_migration_render_summary(
    diff: *mut c_void,
    format: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    let diff = match unsafe { runtime_decode_change_set_payload(diff) } {
        Ok(diff) => diff,
        Err(_) => return unsafe { runtime_string_to_abi("") },
    };
    let format = migration_summary_output_format_from_value(format);
    let rendered = runtime_render_migration_summary(&diff, format);
    unsafe { runtime_string_to_abi(&rendered) }
}

#[export_name = "reml_std_db_migration_diff_to_table_v2"]
pub extern "C" fn reml_runtime_migration_diff_to_table(diff: *mut c_void) -> *mut c_void {
    let diff = match unsafe { runtime_decode_change_set_payload(diff) } {
        Ok(diff) => diff,
        Err(_) => return crate::buffer_abi::wrap_table_owned(unsafe { reml_private_table_new() }),
    };
    let mut table = unsafe { reml_private_table_new() };
    for entry in &diff.entries {
        if table.is_null() {
            break;
        }
        let key = unsafe { runtime_box_string(&entry.path.join(".")) };
        let value = entry.current.as_ref().or(entry.previous.as_ref());
        let value = runtime_json_value(crate::data::json::Json::from_serde(
            value.cloned().unwrap_or_default(),
        ));
        table = unsafe { runtime_table_insert_owned_local(table, key, value) };
    }
    crate::buffer_abi::wrap_table_owned(table)
}

#[export_name = "Migration_u002Everify_migration"]
pub extern "C" fn reml_runtime_migration_verify_migration(
    old_data: crate::parse::ffi::reml_string_t,
    new_data: crate::parse::ffi::reml_string_t,
    schema: *mut c_void,
) -> *mut c_void {
    let old_data = unsafe { runtime_string_from_abi(old_data) };
    let new_data = unsafe { runtime_string_from_abi(new_data) };
    let schema = match unsafe { migration_schema_from_value(schema) } {
        Ok(schema) => schema,
        Err(message) => return validation_result_err("migration.decode.invalid", &message),
    };

    #[cfg(feature = "experimental_migration")]
    {
        match crate::config::migration::verify_migration(&old_data, &new_data, &schema) {
            Ok(()) => ok_result(unsafe { runtime_config_unit_payload() }),
            Err(error) => validation_result_err(&error.code, &error.message),
        }
    }

    #[cfg(not(feature = "experimental_migration"))]
    {
        let _ = (old_data, new_data, schema);
        validation_result_err(
            "migration.experimental.disabled",
            "enable experimental_migration",
        )
    }
}

#[export_name = "Migration_u002Ebackup_before_migration"]
pub extern "C" fn reml_runtime_migration_backup_before_migration(
    schema: *mut c_void,
    data: crate::parse::ffi::reml_string_t,
    backup_path: *mut c_void,
) -> *mut c_void {
    let data = unsafe { runtime_string_from_abi(data) };
    let schema = match unsafe { migration_schema_from_value(schema) } {
        Ok(schema) => schema,
        Err(message) => return migration_error_result("migration.decode.invalid", message),
    };
    let backup_path = match unsafe { config_string_from_value(backup_path) } {
        Ok(Some(path)) => path,
        Ok(None) => String::new(),
        Err(message) => return migration_error_result("migration.decode.invalid", message),
    };

    #[cfg(feature = "experimental_migration")]
    {
        match crate::config::migration::backup_before_migration(
            &schema,
            &data,
            std::path::Path::new(&backup_path),
        ) {
            Ok(handle) => ok_result(make_backup_owner(handle, data)),
            Err(error) => migration_error_result(error.code, error.message),
        }
    }

    #[cfg(not(feature = "experimental_migration"))]
    {
        let _ = (schema, data, backup_path);
        migration_error_result(
            "migration.experimental.disabled",
            "enable experimental_migration",
        )
    }
}

#[export_name = "Migration_u002Erollback_migration"]
pub extern "C" fn reml_runtime_migration_rollback_migration(backup: *mut c_void) -> *mut c_void {
    #[cfg(feature = "experimental_migration")]
    {
        let backup = match unsafe { migration_backup_from_value(backup) } {
            Ok(backup) => backup,
            Err(message) => return migration_error_result("migration.decode.invalid", message),
        };
        let backup = unsafe { &*backup };
        match crate::config::migration::rollback_migration(&backup.value, &backup.payload) {
            Ok(payload) => ok_result(unsafe { runtime_box_string(&payload) }),
            Err(error) => migration_error_result(error.code, error.message),
        }
    }

    #[cfg(not(feature = "experimental_migration"))]
    {
        let _ = backup;
        migration_error_result(
            "migration.experimental.disabled",
            "enable experimental_migration",
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dec_ref, inc_ref, reml_adt_new, reml_adt_payload, reml_foreign_owner_payload};

    #[test]
    fn migration_summary_preserves_output_bytes_and_entry_order_in_all_formats() {
        use crate::data::{ChangeEntry, ChangeSet};
        use serde_json::json;
        let diff = ChangeSet::from_entries(vec![
            ChangeEntry::added(vec!["a".into(), "b".into()], json!(1)),
            ChangeEntry::removed(vec!["r".into()], json!(2)),
            ChangeEntry::updated(Vec::new(), json!(0), json!(1)),
        ]);
        for (format, empty, changed) in [
            (RuntimeMigrationSummaryOutputFormat::Json, r#"{"entries":[],"summary":{"added":0,"removed":0,"total":0,"updated":0}}"#, r#"{"entries":[{"op":"added","path":"a.b"},{"op":"removed","path":"r"},{"op":"updated","path":""}],"summary":{"added":1,"removed":1,"total":3,"updated":1}}"#),
            (RuntimeMigrationSummaryOutputFormat::Markdown, "# Migration Summary\n\n- added: 0\n- removed: 0\n- updated: 0\n- total: 0", "# Migration Summary\n\n- added: 1\n- removed: 1\n- updated: 1\n- total: 3\n\n| op | path |\n| --- | --- |\n| added | a.b |\n| removed | r |\n| updated |  |"),
            (RuntimeMigrationSummaryOutputFormat::Human, "migration summary: total=0 added=0 removed=0 updated=0", "migration summary: total=3 added=1 removed=1 updated=1\nadded: a.b\nremoved: r\nupdated: "),
        ] {
            assert_eq!(runtime_render_migration_summary(&ChangeSet::new(), format), empty);
            assert_eq!(runtime_render_migration_summary(&diff, format), changed);
        }
    }

    #[test]
    fn migration_summary_format_preserves_legacy_tag_selection_and_fallback() {
        assert!(matches!(
            migration_summary_output_format_from_value(std::ptr::null_mut()),
            RuntimeMigrationSummaryOutputFormat::Markdown
        ));
        for tag in [0, 1, 2, 3] {
            let input = unsafe { reml_adt_new(tag, std::ptr::null_mut()) };
            let format = migration_summary_output_format_from_value(input);
            assert!(matches!(
                (tag, format),
                (0, RuntimeMigrationSummaryOutputFormat::Json)
                    | (2, RuntimeMigrationSummaryOutputFormat::Human)
                    | (1 | 3, RuntimeMigrationSummaryOutputFormat::Markdown)
            ));
            unsafe { dec_ref(input) };
        }
    }

    #[test]
    fn migration_error_payload_is_released_once_with_the_outer_result() {
        let before = MIGRATION_ERROR_RELEASES.load(Ordering::SeqCst);
        let result = migration_error_result("migration.test", "message");
        unsafe {
            inc_ref(result);
            dec_ref(result);
        }
        assert_eq!(MIGRATION_ERROR_RELEASES.load(Ordering::SeqCst), before);
        let owner = unsafe { reml_adt_payload(result) };
        let payload =
            unsafe { &*(reml_foreign_owner_payload(owner) as *const RuntimeMigrationErrorHandle) };
        assert_eq!(payload.code, "migration.test");
        assert_eq!(payload.message, "message");
        unsafe { dec_ref(result) };
        assert_eq!(MIGRATION_ERROR_RELEASES.load(Ordering::SeqCst), before + 1);
    }
}
