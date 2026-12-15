//! Public availability ABI, registry lookups, and owned record construction.
use super::{
    dec_ref, reml_adt_new, reml_is_ctor_tag, reml_record_from, reml_result_err_payload,
    reml_result_ok_payload, runtime_box_string, runtime_string_from_abi,
};
use std::ffi::c_void;

fn denied_reason_label(reason: *mut c_void) -> &'static str {
    if unsafe { reml_is_ctor_tag(reason, 0) } {
        "MissingGrant"
    } else if unsafe { reml_is_ctor_tag(reason, 1) } {
        "PolicyDenied"
    } else {
        "StageMismatch"
    }
}

fn unavailable_reason_label(reason: *mut c_void) -> &'static str {
    if unsafe { reml_is_ctor_tag(reason, 0) } {
        "ProviderMissing"
    } else if unsafe { reml_is_ctor_tag(reason, 1) } {
        "FeatureDisabled"
    } else if unsafe { reml_is_ctor_tag(reason, 3) } {
        "Indeterminate"
    } else {
        "TemporarilyUnavailable"
    }
}

pub(super) unsafe fn p50_errors_availability_error(
    code: &str,
    capability: *mut c_void,
    profile: *mut c_void,
    message: &str,
    denial_reason: *mut c_void,
    unavailable_reason: *mut c_void,
) -> *mut c_void {
    let code = unsafe { runtime_box_string(code) };
    let message = unsafe { runtime_box_string(message) };
    let mut fields = [
        code,
        capability,
        profile,
        message,
        denial_reason,
        unavailable_reason,
    ];
    let result = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(code);
        dec_ref(message);
    }
    result
}

#[export_name = "reml_std_errors_availability_denied_v1"]
pub extern "C" fn reml_std_errors_availability_denied_v1(
    capability: crate::parse::ffi::reml_string_t,
    reason: *mut c_void,
) -> *mut c_void {
    let capability_text = unsafe { runtime_string_from_abi(capability) };
    let capability = unsafe { runtime_box_string(&capability_text) };
    let reason_text = denied_reason_label(reason);
    let result = unsafe {
        p50_errors_availability_error(
            "availability.denied",
            capability,
            std::ptr::null_mut(),
            &format!("capability '{capability_text}' was denied: {reason_text}"),
            reason,
            std::ptr::null_mut(),
        )
    };
    unsafe { dec_ref(capability) };
    result
}

#[export_name = "reml_std_errors_availability_unavailable_v1"]
pub extern "C" fn reml_std_errors_availability_unavailable_v1(
    capability: crate::parse::ffi::reml_string_t,
    reason: *mut c_void,
) -> *mut c_void {
    let capability_text = unsafe { runtime_string_from_abi(capability) };
    let capability = unsafe { runtime_box_string(&capability_text) };
    let reason_text = unavailable_reason_label(reason);
    let result = unsafe {
        p50_errors_availability_error(
            "availability.unavailable",
            capability,
            std::ptr::null_mut(),
            &format!("capability '{capability_text}' is unavailable: {reason_text}"),
            std::ptr::null_mut(),
            reason,
        )
    };
    unsafe { dec_ref(capability) };
    result
}

#[export_name = "reml_std_errors_availability_unsupported_v1"]
pub extern "C" fn reml_std_errors_availability_unsupported_v1(
    capability: crate::parse::ffi::reml_string_t,
    profile: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let capability_text = unsafe { runtime_string_from_abi(capability) };
    let profile_text = unsafe { runtime_string_from_abi(profile) };
    let capability = unsafe { runtime_box_string(&capability_text) };
    let profile = unsafe { runtime_box_string(&profile_text) };
    let result = unsafe {
        p50_errors_availability_error(
            "availability.unsupported",
            capability,
            profile,
            &format!("capability '{capability_text}' is unsupported by profile '{profile_text}'"),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    unsafe {
        dec_ref(capability);
        dec_ref(profile);
    }
    result
}

#[export_name = "reml_std_errors_availability_require_v1"]
pub extern "C" fn reml_std_errors_availability_require_v1(
    capability: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let capability_text = unsafe { runtime_string_from_abi(capability) };
    match crate::availability::require(&capability_text) {
        Ok(info) => unsafe {
            reml_result_ok_payload(crate::profile_capability::capability_info_value(info))
        },
        Err(_) => unsafe { availability_missing_result(&capability_text) },
    }
}
unsafe fn availability_missing_result(capability_text: &str) -> *mut c_void {
    let capability = unsafe { runtime_box_string(capability_text) };
    let reason = unsafe { reml_adt_new(0, std::ptr::null_mut()) };
    let error = unsafe {
        p50_errors_availability_error(
            "availability.unavailable",
            capability,
            std::ptr::null_mut(),
            &format!("capability '{capability_text}' is unavailable: ProviderMissing"),
            std::ptr::null_mut(),
            reason,
        )
    };
    unsafe {
        dec_ref(capability);
        dec_ref(reason);
        reml_result_err_payload(error)
    }
}

#[cfg(test)]
mod availability_boundary_tests {
    use super::*;
    use crate::{config_string_from_value, p50_errors_record_fields};

    fn capability() -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: b"feature.x".as_ptr(),
            length: 9,
        }
    }

    #[test]
    fn availability_preserves_unknown_reason_fallback_borrowing_and_unsupported_profiles() {
        for (tag, denied_label, unavailable_label) in [
            (-1, "StageMismatch", "TemporarilyUnavailable"),
            (0, "MissingGrant", "ProviderMissing"),
            (1, "PolicyDenied", "FeatureDisabled"),
            (3, "StageMismatch", "Indeterminate"),
            (99, "StageMismatch", "TemporarilyUnavailable"),
        ] {
            let reason = unsafe { reml_adt_new(tag, std::ptr::null_mut()) };
            let denied = reml_std_errors_availability_denied_v1(capability(), reason);
            let fields = unsafe { p50_errors_record_fields(denied, 6) }.unwrap();
            assert_eq!(fields[4], reason);
            assert!(fields[2].is_null());
            assert!(fields[5].is_null());
            assert_eq!(
                unsafe { config_string_from_value(fields[3]) }.unwrap(),
                Some(format!("capability 'feature.x' was denied: {denied_label}"))
            );
            unsafe { dec_ref(denied) };
            assert!(unsafe { reml_is_ctor_tag(reason, tag) });
            let unavailable = reml_std_errors_availability_unavailable_v1(capability(), reason);
            let fields = unsafe { p50_errors_record_fields(unavailable, 6) }.unwrap();
            assert_eq!(fields[5], reason);
            assert!(fields[4].is_null());
            assert_eq!(
                unsafe { config_string_from_value(fields[3]) }.unwrap(),
                Some(format!(
                    "capability 'feature.x' is unavailable: {unavailable_label}"
                ))
            );
            unsafe {
                dec_ref(unavailable);
                dec_ref(reason);
            }
        }
        let value = reml_std_errors_availability_unsupported_v1(capability(), capability());
        let fields = unsafe { p50_errors_record_fields(value, 6) }.unwrap();
        assert_eq!(
            unsafe { config_string_from_value(fields[2]) }
                .unwrap()
                .as_deref(),
            Some("feature.x")
        );
        unsafe { dec_ref(value) };
    }
}
