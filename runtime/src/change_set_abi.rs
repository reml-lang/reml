//! Fixed-layout `ChangeSet` ABI construction and borrowed entry decoding.
use super::{
    config_string_array_from_value, config_string_from_value, dec_ref, net_field_ptr,
    reml_array_from, reml_box_i64, reml_get_type_tag, reml_record_from, runtime_box_string,
    RemlArray, REML_TAG_ARRAY, REML_TAG_RECORD,
};
use serde_json::Value;
use std::ffi::c_void;

pub(super) unsafe fn runtime_build_change_set_payload(
    change_set: &crate::data::ChangeSet,
) -> *mut c_void {
    let summary = unsafe { change_set_summary_payload(change_set) };
    let mut entry_values = change_set
        .entries
        .iter()
        .map(|entry| unsafe { change_entry_payload(entry) })
        .collect::<Vec<_>>();
    let entries = unsafe { reml_array_from(entry_values.len() as i64, entry_values.as_mut_ptr()) };
    for entry in entry_values {
        unsafe { dec_ref(entry) };
    }
    let mut fields = [summary, entries];
    let payload = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    payload
}

pub(super) unsafe fn runtime_decode_change_set_payload(
    value: *mut c_void,
) -> Result<crate::data::ChangeSet, String> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return Err("change set payload is not a record".into());
    }
    let entries = net_field_ptr(value, 1);
    if entries.is_null() || unsafe { reml_get_type_tag(entries) } != REML_TAG_ARRAY {
        return Err("change set entries are not an array".into());
    }
    let entries = unsafe { &*(entries as *const RemlArray) };
    let mut decoded = Vec::with_capacity(entries.len.max(0) as usize);
    for index in 0..entries.len.max(0) as usize {
        let entry = unsafe { *entries.items.add(index) };
        let change_entry = unsafe { decode_change_entry(entry) }?;
        decoded.push(change_entry);
    }
    Ok(crate::data::ChangeSet::from_entries(decoded))
}
unsafe fn change_set_summary_payload(change_set: &crate::data::ChangeSet) -> *mut c_void {
    let added = unsafe { reml_box_i64(change_set.summary.added as i64) };
    let removed = unsafe { reml_box_i64(change_set.summary.removed as i64) };
    let updated = unsafe { reml_box_i64(change_set.summary.updated as i64) };
    let total = unsafe { reml_box_i64(change_set.summary.total() as i64) };
    let mut summary_fields = [added, removed, updated, total];
    let summary =
        unsafe { reml_record_from(summary_fields.len() as i64, summary_fields.as_mut_ptr()) };
    for field in summary_fields {
        unsafe { dec_ref(field) };
    }

    summary
}

unsafe fn change_entry_payload(entry: &crate::data::ChangeEntry) -> *mut c_void {
    let mut path_values = entry
        .path
        .iter()
        .map(|segment| unsafe { runtime_box_string(segment) })
        .collect::<Vec<_>>();
    let path = unsafe { reml_array_from(path_values.len() as i64, path_values.as_mut_ptr()) };
    for value in path_values {
        unsafe { dec_ref(value) };
    }
    let previous = entry
        .previous
        .as_ref()
        .map_or(std::ptr::null_mut(), |value| unsafe {
            runtime_box_string(&value.to_string())
        });
    let current = entry
        .current
        .as_ref()
        .map_or(std::ptr::null_mut(), |value| unsafe {
            runtime_box_string(&value.to_string())
        });
    let mut fields = [path, previous, current];
    let entry = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        if !field.is_null() {
            unsafe { dec_ref(field) };
        }
    }
    entry
}

unsafe fn decode_change_entry(entry: *mut c_void) -> Result<crate::data::ChangeEntry, String> {
    let path = unsafe { config_string_array_from_value(net_field_ptr(entry, 0)) }?;
    let previous = unsafe { decode_change_entry_value(net_field_ptr(entry, 1)) }?;
    let current = unsafe { decode_change_entry_value(net_field_ptr(entry, 2)) }?;
    let change_entry = match (previous, current) {
        (None, Some(current)) => crate::data::ChangeEntry::added(path, current),
        (Some(previous), None) => crate::data::ChangeEntry::removed(path, previous),
        (Some(previous), Some(current)) => {
            crate::data::ChangeEntry::updated(path, previous, current)
        }
        (None, None) => return Err("change set entry has no payload".into()),
    };
    Ok(change_entry)
}

unsafe fn decode_change_entry_value(value: *mut c_void) -> Result<Option<Value>, String> {
    match unsafe { config_string_from_value(value) }? {
        Some(value) => Ok(Some(
            serde_json::from_str::<Value>(&value).map_err(|err| err.to_string())?,
        )),
        None => Ok(None),
    }
}

#[cfg(test)]
mod change_set_boundary_tests {
    use super::*;
    use crate::runtime_owned_record;

    unsafe fn envelope(
        path: *mut c_void,
        previous: *mut c_void,
        current: *mut c_void,
    ) -> *mut c_void {
        let entry = unsafe { runtime_owned_record(vec![path, previous, current]) };
        let mut entries = [entry];
        let array = unsafe { reml_array_from(1, entries.as_mut_ptr()) };
        unsafe { dec_ref(entry) };
        unsafe { runtime_owned_record(vec![std::ptr::null_mut(), array]) }
    }

    #[test]
    fn change_set_retains_three_diff_kinds_json_null_and_independent_decode_owners() {
        let changes = crate::data::ChangeSet::from_entries(vec![
            crate::data::ChangeEntry::added(vec!["新規".into()], Value::Null),
            crate::data::ChangeEntry::removed(vec!["removed".into()], Value::String("旧値".into())),
            crate::data::ChangeEntry::updated(
                Vec::new(),
                serde_json::json!({"x":[1,true]}),
                serde_json::json!({"x":[2,false]}),
            ),
        ]);
        for changes in [crate::data::ChangeSet::new(), changes] {
            let value = unsafe { runtime_build_change_set_payload(&changes) };
            let decoded = unsafe { runtime_decode_change_set_payload(value) }.unwrap();
            assert_eq!(decoded, changes);
            assert_eq!(
                unsafe { runtime_decode_change_set_payload(value) }.unwrap(),
                changes
            );
            unsafe { dec_ref(value) };
            assert_eq!(decoded, changes);
        }
    }

    #[test]
    fn change_set_checks_record_arrays_before_rejecting_invalid_entries() {
        assert_eq!(
            unsafe { runtime_decode_change_set_payload(std::ptr::null_mut()) }.unwrap_err(),
            "change set payload is not a record"
        );
        let value =
            unsafe { runtime_owned_record(vec![std::ptr::null_mut(), std::ptr::null_mut()]) };
        assert_eq!(
            unsafe { runtime_decode_change_set_payload(value) }.unwrap_err(),
            "change set entries are not an array"
        );
        unsafe { dec_ref(value) };
        let value = unsafe {
            envelope(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(
            unsafe { runtime_decode_change_set_payload(value) }.unwrap_err(),
            "change set entry has no payload"
        );
        unsafe { dec_ref(value) };
        let previous = unsafe { runtime_box_string("invalid!") };
        let current = unsafe { reml_box_i64(9) };
        let value = unsafe { envelope(std::ptr::null_mut(), previous, current) };
        let expected = serde_json::from_str::<Value>("invalid!")
            .unwrap_err()
            .to_string();
        assert_eq!(
            unsafe { runtime_decode_change_set_payload(value) }.unwrap_err(),
            expected
        );
        unsafe { dec_ref(value) };
    }
}
