//! `std.system.audit` context decoding, sidecar integration, and policy application.
use super::{
    config_string_from_value, dec_ref, reml_adt_payload, reml_get_type_tag, reml_is_ctor_tag,
    reml_private_audit_context_lookup, reml_private_audit_context_register, reml_unbox_bool,
    reml_unbox_i64, runtime_collect_ptr_list, runtime_json_from_value, RemlRecord, REML_TAG_ARRAY,
    REML_TAG_LIST, REML_TAG_RECORD,
};
use std::ffi::c_void;

pub(super) fn runtime_audit_event_label(event: *mut c_void) -> Option<String> {
    const LABELS: [&str; 14] = [
        "pipeline_started",
        "pipeline_completed",
        "pipeline_failed",
        "capability_mismatch",
        "async_supervisor_restarted",
        "async_supervisor_exhausted",
        "config_compat_changed",
        "env_mutation",
        "fiber_spawned",
        "fiber_yielded",
        "fiber_parked",
        "fiber_woken",
        "fiber_completed",
        "fiber_dropped",
    ];
    if event.is_null() {
        return None;
    }
    for (tag, label) in LABELS.iter().enumerate() {
        if unsafe { reml_is_ctor_tag(event, tag as i32) } {
            return Some((*label).into());
        }
    }
    if !unsafe { reml_is_ctor_tag(event, 14) } {
        return None;
    }
    unsafe { config_string_from_value(reml_adt_payload(event)) }
        .ok()
        .flatten()
}

use super::collections_map_abi::runtime_map_entries;

fn runtime_audit_context_snapshot(context: *mut c_void) -> Option<serde_json::Value> {
    let fields = unsafe { audit_record_fields(context, 4) }?;
    let domain = unsafe { config_string_from_value(fields[0]) }
        .ok()
        .flatten()?;
    let subject = unsafe { config_string_from_value(fields[1]) }
        .ok()
        .flatten()?;
    if domain.trim().is_empty() || subject.trim().is_empty() || fields[2].is_null() {
        return None;
    }
    let metadata = audit_context_metadata(fields[3])?;
    Some(serde_json::json!({
        "domain": domain,
        "subject": subject,
        "metadata": metadata,
    }))
}

pub(super) fn runtime_audit_context_sidecar(event: *mut c_void) -> Option<serde_json::Value> {
    let mut json = crate::parse::ffi::reml_string_t {
        data: std::ptr::null(),
        length: 0,
    };
    if !unsafe { reml_private_audit_context_lookup(event, &mut json) }
        || json.length < 0
        || (json.length > 0 && json.data.is_null())
    {
        return None;
    }
    let bytes = if json.length == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(json.data.cast::<u8>(), json.length as usize) }
    };
    serde_json::from_slice(bytes).ok()
}

pub(super) fn runtime_register_audit_context_sidecar(
    event: *mut c_void,
    snapshot: &serde_json::Value,
) {
    let Ok(encoded) = serde_json::to_vec(snapshot) else {
        return;
    };
    unsafe {
        reml_private_audit_context_register(event, encoded.as_ptr().cast(), encoded.len() as i64)
    };
}

pub(super) fn runtime_audit_policy(policy: *mut c_void) -> Option<crate::audit::AuditPolicy> {
    let fields = unsafe { audit_record_fields(policy, 5) }?;
    let level = audit_policy_level(fields[0])?;
    let retention_days = if fields[3].is_null() {
        None
    } else {
        let value = unsafe { reml_unbox_i64(fields[3]) };
        Some(u32::try_from(value).ok()?)
    };
    Some(crate::audit::AuditPolicy {
        level,
        include_patterns: audit_policy_patterns(fields[1])?,
        exclude_patterns: audit_policy_patterns(fields[2])?,
        retention_days,
        anonymize_pii: unsafe { reml_unbox_bool(fields[4]) },
    })
}

fn runtime_redact_audit_context(snapshot: &mut serde_json::Value) {
    if let Some(subject) = snapshot.get_mut("subject") {
        *subject = serde_json::Value::String("[redacted]".into());
    }
    if let Some(metadata) = snapshot.get_mut("metadata") {
        crate::audit::redact_audit_value(metadata);
    }
}

#[export_name = "reml_std_system_audit_with_context"]
pub extern "C" fn reml_runtime_system_audit_with_context(
    event: *mut c_void,
    context: *mut c_void,
) -> *mut c_void {
    if runtime_audit_event_label(event).is_none() {
        if !event.is_null() {
            unsafe { dec_ref(event) };
        }
        return std::ptr::null_mut();
    }
    let Some(snapshot) = runtime_audit_context_snapshot(context) else {
        unsafe { dec_ref(event) };
        return std::ptr::null_mut();
    };
    runtime_register_audit_context_sidecar(event, &snapshot);
    event
}

#[export_name = "reml_std_system_audit_apply_policy"]
pub extern "C" fn reml_runtime_system_audit_apply_policy(
    event: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    let Some(label) = runtime_audit_event_label(event) else {
        if !event.is_null() {
            unsafe { dec_ref(event) };
        }
        return std::ptr::null_mut();
    };
    let Some(policy) = runtime_audit_policy(policy) else {
        unsafe { dec_ref(event) };
        return std::ptr::null_mut();
    };
    let allowed = crate::audit::policy_allows(&label, crate::audit::AuditLevel::Info, &policy);
    if !allowed {
        unsafe { dec_ref(event) };
        return std::ptr::null_mut();
    }
    let kind = crate::audit::AuditEventKind::parse_label(&label);
    if kind.registered_classification().is_none() {
        runtime_register_audit_context_sidecar(event, &serde_json::json!({}));
    } else if policy.anonymize_pii {
        if let Some(mut snapshot) = runtime_audit_context_sidecar(event) {
            runtime_redact_audit_context(&mut snapshot);
            runtime_register_audit_context_sidecar(event, &snapshot);
        }
    }
    event
}

unsafe fn audit_record_fields<'a>(value: *mut c_void, count: usize) -> Option<&'a [*mut c_void]> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*(value as *const RemlRecord) };
    if record.field_count != count as i64 || record.values.is_null() {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(record.values, count) })
}

pub(super) fn audit_context_metadata(
    value: *mut c_void,
) -> Option<serde_json::Map<String, serde_json::Value>> {
    let entries = unsafe { runtime_map_entries(value) }?;
    let mut metadata = serde_json::Map::new();
    for (key, value) in entries {
        let key = unsafe { config_string_from_value(key) }.ok().flatten()?;
        let value = unsafe { runtime_json_from_value(value) }?;
        metadata.insert(key, value.as_serde().clone());
    }
    Some(metadata)
}

fn audit_policy_level(value: *mut c_void) -> Option<crate::audit::AuditLevel> {
    [
        crate::audit::AuditLevel::Off,
        crate::audit::AuditLevel::Error,
        crate::audit::AuditLevel::Warning,
        crate::audit::AuditLevel::Info,
        crate::audit::AuditLevel::Debug,
        crate::audit::AuditLevel::Trace,
    ]
    .into_iter()
    .enumerate()
    .find_map(|(tag, level)| unsafe { reml_is_ctor_tag(value, tag as i32) }.then_some(level))
}

fn audit_policy_patterns(value: *mut c_void) -> Option<Vec<String>> {
    if value.is_null() {
        return Some(Vec::new());
    }
    if !matches!(
        unsafe { reml_get_type_tag(value) },
        REML_TAG_LIST | REML_TAG_ARRAY
    ) {
        return None;
    }
    unsafe { runtime_collect_ptr_list(value) }
        .into_iter()
        .map(|value| unsafe { config_string_from_value(value) }.ok().flatten())
        .collect()
}

#[cfg(test)]
mod audit_context_boundary_tests {
    use super::*;

    #[test]
    fn audit_validates_event_tags_and_rejects_invalid_records_and_negative_retention() {
        for (tag, label) in [
            "pipeline_started",
            "pipeline_completed",
            "pipeline_failed",
            "capability_mismatch",
            "async_supervisor_restarted",
            "async_supervisor_exhausted",
            "config_compat_changed",
            "env_mutation",
            "fiber_spawned",
            "fiber_yielded",
            "fiber_parked",
            "fiber_woken",
            "fiber_completed",
            "fiber_dropped",
        ]
        .into_iter()
        .enumerate()
        {
            let event = unsafe { crate::reml_adt_new(tag as i32, std::ptr::null_mut()) };
            assert_eq!(runtime_audit_event_label(event).as_deref(), Some(label));
            unsafe { dec_ref(event) };
        }
        unsafe {
            assert!(runtime_audit_event_label(std::ptr::null_mut()).is_none());
            let unknown = crate::reml_adt_new(99, std::ptr::null_mut());
            assert!(runtime_audit_event_label(unknown).is_none());
            dec_ref(unknown);
            let wrong = crate::reml_box_i64(1);
            assert!(runtime_audit_context_snapshot(wrong).is_none());
            assert!(runtime_audit_policy(wrong).is_none());
            dec_ref(wrong);
            let policy = crate::runtime_owned_record(vec![
                crate::reml_adt_new(3, std::ptr::null_mut()),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                crate::reml_box_i64(-1),
                crate::reml_box_bool(0),
            ]);
            assert!(runtime_audit_policy(policy).is_none());
            let event = crate::reml_adt_new(0, std::ptr::null_mut());
            crate::inc_ref(event);
            assert!(reml_runtime_system_audit_apply_policy(event, policy).is_null());
            assert!(reml_is_ctor_tag(event, 0));
            dec_ref(event);
            assert!(runtime_audit_policy(policy).is_none());
            dec_ref(policy);
        }
    }

    #[test]
    fn audit_anonymization_recursively_transforms_only_subject_and_metadata() {
        let mut snapshot = serde_json::json!({"domain":"USER_domain", "subject":"alice", "metadata":{"nested":[{"UserID":7,"visible":"keep"}],"plain":true,"SecretToken":"hidden"},"outside":{"user":"unchanged"}});
        runtime_redact_audit_context(&mut snapshot);
        assert_eq!(
            snapshot,
            serde_json::json!({"domain":"USER_domain", "subject":"[redacted]", "metadata":{"nested":[{"UserID":"[redacted]","visible":"keep"}],"plain":true,"SecretToken":"[redacted]"},"outside":{"user":"unchanged"}})
        );
    }
}
