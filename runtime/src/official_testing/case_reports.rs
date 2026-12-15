//! ケース別レポートの選択規則とABI上の値の構築。

use std::collections::HashSet;
use std::ffi::c_void;
use std::ptr::null_mut;

use reml_contracts::testing::value_runner::{
    valid_explicit_id, CaseStatus, RunPolicy, MAX_NAME_BYTES,
};

use super::{failure_value, record_usize, string, track, Failure, FailureCode, MAX_CASES};
use crate::parse::ffi::reml_list_node_t;

unsafe extern "C" {
    fn reml_option_payload(option: *mut c_void) -> *mut c_void;
    fn reml_callback_call_isolated_v1(
        closure: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
        result: *mut *mut c_void,
    ) -> bool;
}

pub(super) type CaseRun = Result<(Vec<OwnedValue>, Option<Failure>), Failure>;

pub(super) struct OwnedValue(pub(super) *mut c_void);

impl OwnedValue {
    pub(super) unsafe fn retain(value: *mut c_void) -> Self {
        unsafe { crate::inc_ref(value) };
        Self(value)
    }

    pub(super) fn into_raw(mut self) -> *mut c_void {
        std::mem::replace(&mut self.0, null_mut())
    }
}

impl Drop for OwnedValue {
    fn drop(&mut self) {
        unsafe { crate::dec_ref(self.0) }
    }
}

pub(super) unsafe fn read_policy(
    value: *mut c_void,
    message: &'static str,
) -> Result<(String, RunPolicy, usize), Failure> {
    let invalid = || Failure::new(FailureCode::InvalidInput, message);
    let prefix = crate::p50_record_field(value, 0, 4)
        .and_then(|prefix| unsafe { string(prefix) })
        .filter(|prefix| {
            valid_explicit_id(prefix) && prefix.len() + "#case-99999".len() <= MAX_NAME_BYTES
        })
        .ok_or_else(invalid)?;
    let ids = crate::p50_record_field(value, 1, 4).ok_or_else(invalid)?;
    let selected = if ids.is_null() {
        None
    } else {
        let mut items = unsafe { list_items(reml_option_payload(ids)) }.ok_or_else(invalid)?;
        let selected = items
            .by_ref()
            .take(MAX_CASES)
            .map(|id| unsafe { string(id) }.filter(|id| valid_explicit_id(id)))
            .collect::<Option<HashSet<_>>>()
            .ok_or_else(invalid)?;
        if items.next().is_some() {
            return Err(invalid());
        }
        Some(selected)
    };
    let remaining = unsafe { record_usize(value, 2, 4) }
        .filter(|limit| *limit <= MAX_CASES)
        .ok_or_else(invalid)?;
    let policy = unsafe { record_usize(value, 3, 4) }
        .and_then(|retries| RunPolicy::new(selected, retries as u64))
        .ok_or_else(invalid)?;
    Ok((prefix, policy, remaining))
}

pub(super) unsafe fn list_items(value: *mut c_void) -> Option<impl Iterator<Item = *mut c_void>> {
    if !value.is_null() && unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_LIST {
        return None;
    }
    let mut node = value.cast::<reml_list_node_t>();
    Some(std::iter::from_fn(move || {
        let entry = unsafe { node.as_ref() }?;
        node = entry.tail;
        Some(entry.head)
    }))
}

pub(super) unsafe fn call(callback: *mut c_void, input: *mut c_void) -> Option<OwnedValue> {
    let mut result = null_mut();
    let mut args = [input];
    unsafe { reml_callback_call_isolated_v1(callback, 1, args.as_mut_ptr(), &mut result) }
        .then_some(OwnedValue(result))
}

pub(super) fn failure_code(failure: *mut c_void) -> Option<String> {
    crate::p50_record_field(failure, 0, 3).and_then(|code| unsafe { string(code) })
}

pub(super) unsafe fn box_count(value: usize) -> *mut c_void {
    unsafe { crate::reml_box_i64(value as i64) }
}

unsafe fn status_value(status: CaseStatus) -> *mut c_void {
    unsafe { crate::reml_adt_new(status as i32, null_mut()) }
}

unsafe fn optional_string(value: Option<&str>) -> *mut c_void {
    value.map_or(null_mut(), |value| unsafe {
        crate::runtime_box_string(value)
    })
}

pub(super) unsafe fn case_report(seed: usize, result: CaseRun) -> *mut c_void {
    let (cases, error) = result.unwrap_or_else(|error| (Vec::new(), Some(error)));
    track(unsafe {
        crate::runtime_owned_record(vec![
            box_count(seed),
            crate::runtime_owned_list(cases.into_iter().map(OwnedValue::into_raw).collect()),
            error.map_or(null_mut(), |error| failure_value(error)),
        ])
    })
}

pub(super) unsafe fn case_result(
    id: &str,
    name: &str,
    status: CaseStatus,
    reason: Option<&str>,
    attempts: Vec<*mut c_void>,
) -> OwnedValue {
    OwnedValue(unsafe {
        crate::runtime_owned_record(vec![
            crate::runtime_box_string(id),
            crate::runtime_box_string(name),
            status_value(status),
            optional_string(reason),
            crate::runtime_owned_list(attempts),
        ])
    })
}

pub(super) unsafe fn case_attempt(
    attempt: usize,
    seed: usize,
    failure: Option<OwnedValue>,
    counterexample: *mut c_void,
) -> *mut c_void {
    let status = if failure.is_some() {
        CaseStatus::Failed
    } else {
        CaseStatus::Passed
    };
    unsafe {
        crate::runtime_owned_record(vec![
            box_count(attempt),
            status_value(status),
            box_count(seed),
            failure.map_or(null_mut(), OwnedValue::into_raw),
            counterexample,
        ])
    }
}

pub(super) unsafe fn counterexample_value(
    original: Option<&str>,
    shrunk: Option<&str>,
    attempts: usize,
    error: Option<&str>,
) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            optional_string(original),
            optional_string(shrunk),
            box_count(attempts),
            optional_string(error),
        ])
    }
}
