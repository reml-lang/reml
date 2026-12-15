//! ホストとプラットフォームで共有する公開の権限状態。

use std::ffi::c_void;
use std::ptr::null_mut;

use crate::availability::{AvailabilityError, CapabilityInfo};
use crate::{reml_adt_new, runtime_box_option_string, runtime_box_string, runtime_owned_record};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CapabilityStatus {
    Granted = 0,
    Denied = 1,
    Unsupported = 2,
    Unavailable = 3,
}

impl CapabilityStatus {
    pub(crate) fn into_source_value(self) -> *mut c_void {
        unsafe { reml_adt_new(self as i32, null_mut()) }
    }
}

pub(crate) fn availability_status<T>(result: &Result<T, AvailabilityError>) -> CapabilityStatus {
    match result {
        Ok(_) => CapabilityStatus::Granted,
        Err(error) if error.denial_reason.is_some() => CapabilityStatus::Denied,
        Err(error) if error.code == "availability.unsupported" => CapabilityStatus::Unsupported,
        Err(_) => CapabilityStatus::Unavailable,
    }
}

pub(crate) fn capability_detail_value<T>(
    id: &str,
    target: &str,
    result: Result<T, AvailabilityError>,
) -> *mut c_void {
    let status = availability_status(&result);
    let error = result.err().map_or(null_mut(), availability_error_value);
    unsafe {
        runtime_owned_record(vec![
            error,
            runtime_box_string(id),
            status.into_source_value(),
            runtime_box_string(target),
        ])
    }
}

pub(crate) fn availability_error_value(error: AvailabilityError) -> *mut c_void {
    let reason =
        |tag: Option<i32>| tag.map_or(null_mut(), |tag| unsafe { reml_adt_new(tag, null_mut()) });
    unsafe {
        runtime_owned_record(vec![
            runtime_box_string(&error.capability),
            runtime_box_string(&error.code),
            reason(error.denial_reason.map(|value| value as i32)),
            runtime_box_string(&error.message),
            runtime_box_option_string(error.profile.as_deref()),
            reason(error.unavailable_reason.map(|value| value as i32)),
        ])
    }
}

pub(crate) fn capability_info_value(info: CapabilityInfo) -> *mut c_void {
    unsafe {
        runtime_owned_record(vec![
            runtime_box_string(&info.id),
            runtime_box_string(&info.profile),
            runtime_box_string(&info.provider),
        ])
    }
}
