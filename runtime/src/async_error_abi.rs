//! Native payload ownership for async, receive, and send errors.
//! Releases the initial child references after the record retains them, then transfers the record to the result.
use crate::collections_list_abi::{runtime_build_ptr_list_payload, runtime_collect_ptr_list};
use crate::native_value_access::p50_errors_record_fields;
use crate::native_value_codec::runtime_box_string;
use crate::{
    dec_ref, reml_adt_new, reml_adt_payload, reml_is_ctor_tag, reml_record_from,
    reml_result_err_payload, List_u002Eempty, Map_u002Eempty_map, RESULT_TAG_ERR,
};
use std::ffi::c_void;

unsafe fn p50_async_error(kind_tag: i32, message: &str) -> *mut c_void {
    let cause = List_u002Eempty();
    let error = unsafe { p50_async_error_with_causes(kind_tag, message, cause) };
    unsafe { dec_ref(cause) };
    error
}

unsafe fn p50_async_error_with_causes(
    kind_tag: i32,
    message: &str,
    cause: *mut c_void,
) -> *mut c_void {
    let kind = reml_adt_new(kind_tag, std::ptr::null_mut());
    let message = runtime_box_string(message);
    let metadata = Map_u002Eempty_map();
    let mut fields = [kind, message, std::ptr::null_mut(), cause, metadata];
    let error = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
    release_error_fields([kind, message, metadata]);
    error
}

pub(crate) unsafe fn p50_receive_error(kind_tag: i32, message: &str) -> *mut c_void {
    reml_result_err_payload(p50_async_error(kind_tag, message))
}

/// 欄を名前順に並べた、Reml の並びの `Err`。
pub(crate) unsafe fn structural_async_error(kind_tag: i32, message: &str) -> *mut c_void {
    let error = unsafe { p50_async_error(kind_tag, message) };
    let Some(fields) = (unsafe { p50_errors_record_fields(error, 5) }) else {
        return unsafe { reml_result_err_payload(error) };
    };
    let [kind, message, span, cause, metadata] = [0, 1, 2, 3, 4].map(|index| fields[index]);
    let mut fields = [cause, kind, message, metadata, span];
    unsafe {
        let ordered = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        dec_ref(error);
        reml_result_err_payload(ordered)
    }
}

pub(crate) unsafe fn p50_timer_provider_error(message: &str, cause_message: &str) -> *mut c_void {
    const RUNTIME_UNAVAILABLE: i32 = 3;
    let kind = reml_adt_new(RUNTIME_UNAVAILABLE, std::ptr::null_mut());
    let cause_message = runtime_box_string(cause_message);
    let origin = reml_adt_new(4, std::ptr::null_mut()); // AsyncErrorOrigin.Timer
    let metadata = Map_u002Eempty_map();
    let mut fields = [kind, cause_message, origin, std::ptr::null_mut(), metadata];
    let link = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
    let causes = runtime_build_ptr_list_payload(&[link]);
    let error = p50_async_error_with_causes(RUNTIME_UNAVAILABLE, message, causes);
    release_error_fields([kind, cause_message, origin, metadata, link, causes]);
    reml_result_err_payload(error)
}

pub(super) unsafe fn first_success_error(
    failures: impl Iterator<Item = *mut c_void>,
) -> *mut c_void {
    let mut records = Vec::new();
    for result in failures {
        let Some(fields) = (unsafe { p50_errors_record_fields(reml_adt_payload(result), 5) })
        else {
            return unsafe { p50_receive_error(11, "invalid task error in first_success") };
        };
        records.push(fields);
    }
    let origin = unsafe { reml_adt_new(0, std::ptr::null_mut()) }; // AsyncErrorOrigin.Task
    let mut links = Vec::new();
    let mut created = Vec::new();
    for error in records {
        let mut fields = [error[0], error[1], origin, error[2], error[4]];
        let link = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        created.push(link);
        links.push(link);
        links.extend(unsafe { runtime_collect_ptr_list(error[3]) });
    }
    let cause = unsafe { runtime_build_ptr_list_payload(&links) };
    for link in created {
        unsafe { dec_ref(link) };
    }
    unsafe {
        dec_ref(origin);
        let error = p50_async_error_with_causes(0, "all task candidates failed", cause);
        dec_ref(cause);
        reml_result_err_payload(error)
    }
}

pub(super) unsafe fn race_cleanup_incomplete(result: *mut c_void) -> *mut c_void {
    const MESSAGE: &str = "task race cleanup did not complete";
    const CLEANUP_INCOMPLETE: i32 = 14;
    let primary = if unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) } {
        unsafe { p50_errors_record_fields(reml_adt_payload(result), 5) }
    } else {
        None
    };
    let Some(mut primary) = primary else {
        unsafe { dec_ref(result) };
        return unsafe { p50_receive_error(CLEANUP_INCOMPLETE, MESSAGE) };
    };
    let kind = unsafe { reml_adt_new(CLEANUP_INCOMPLETE, std::ptr::null_mut()) };
    let message = unsafe { runtime_box_string(MESSAGE) };
    let origin = unsafe { reml_adt_new(0, std::ptr::null_mut()) }; // AsyncErrorOrigin.Task
    let metadata = unsafe { Map_u002Eempty_map() };
    let mut link_fields = [kind, message, origin, std::ptr::null_mut(), metadata];
    let link = unsafe { reml_record_from(link_fields.len() as i64, link_fields.as_mut_ptr()) };
    let mut links = unsafe { runtime_collect_ptr_list(primary[3]) };
    links.push(link);
    let cause = unsafe { runtime_build_ptr_list_payload(&links) };
    primary[3] = cause;
    let error = unsafe { reml_record_from(primary.len() as i64, primary.as_mut_ptr()) };
    unsafe {
        release_error_fields([kind, message, origin, metadata, link, cause, result]);
        reml_result_err_payload(error)
    }
}

pub(crate) unsafe fn p50_send_error(
    kind_tag: i32,
    message: &str,
    value: *mut c_void,
) -> *mut c_void {
    let error = p50_async_error(kind_tag, message);
    let mut fields = [error, value];
    let send_error = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
    dec_ref(error);
    reml_result_err_payload(send_error)
}
// Release initial field references in order using a stack array without adding allocations.
unsafe fn release_error_fields<const N: usize>(fields: [*mut c_void; N]) {
    for value in fields {
        dec_ref(value);
    }
}

#[cfg(test)]
mod async_error_boundary_tests {
    use super::*;
    use crate::collections_list_abi::runtime_collect_ptr_list;
    use crate::native_value_access::p50_errors_record_fields;
    use crate::native_value_codec::net_string_from_value;
    use crate::{inc_ref, reml_adt_payload, reml_is_ctor_tag, RESULT_TAG_ERR};

    #[test]
    fn async_error_keeps_five_fields_and_receive_result_owns_error() {
        unsafe {
            let error = p50_async_error(3, "a\0界");
            let fields = p50_errors_record_fields(error, 5).unwrap();
            assert!(reml_is_ctor_tag(fields[0], 3));
            assert_eq!(net_string_from_value(fields[1]).as_deref(), Some("a\0界"));
            assert!(fields[2].is_null());
            assert!(runtime_collect_ptr_list(fields[3]).is_empty());
            assert!(crate::net_http_abi::decode_string_map(fields[4])
                .unwrap()
                .is_empty());
            dec_ref(error);
            let result = p50_receive_error(2, "closed");
            assert!(reml_is_ctor_tag(result, RESULT_TAG_ERR));
            let error = reml_adt_payload(result);
            let fields = p50_errors_record_fields(error, 5).unwrap();
            assert!(reml_is_ctor_tag(fields[0], 2));
            assert_eq!(net_string_from_value(fields[1]).as_deref(), Some("closed"));
            dec_ref(result);
        }
    }

    #[test]
    fn send_error_retains_borrowed_value_until_parent_last_drop() {
        unsafe {
            let value = runtime_box_string("payload");
            let result = p50_send_error(1, "send failed", value);
            assert!(reml_is_ctor_tag(result, RESULT_TAG_ERR));
            let send_error = reml_adt_payload(result);
            let fields = p50_errors_record_fields(send_error, 2).unwrap();
            assert_eq!(fields[1], value);
            assert_eq!(net_string_from_value(value).as_deref(), Some("payload"));
            dec_ref(value);
            inc_ref(result);
            dec_ref(result);
            assert_eq!(net_string_from_value(fields[1]).as_deref(), Some("payload"));
            let error = p50_errors_record_fields(fields[0], 5).unwrap();
            assert!(reml_is_ctor_tag(error[0], 1));
            assert_eq!(
                net_string_from_value(error[1]).as_deref(),
                Some("send failed")
            );
            dec_ref(result);
            let result = p50_send_error(0, "null", std::ptr::null_mut());
            let fields = p50_errors_record_fields(reml_adt_payload(result), 2).unwrap();
            assert!(fields[1].is_null());
            dec_ref(result);
        }
    }
}
