//! 公開Remlの値とホストプロバイダーのハンドルを接続する。

use super::*;
use crate::{
    dec_ref, reml_adt_new, reml_foreign_owner_new, reml_foreign_owner_payload_for,
    reml_result_err_payload, reml_result_ok_payload, runtime_box_string, runtime_owned_record,
};
use std::ptr::null_mut;

extern "C" fn release_source_owner(token: *mut c_void) {
    let _ = release_profile_host_value(token);
}

fn source_owner(value: ProfileHostAbiValue) -> *mut c_void {
    let token = abi_value(value);
    unsafe { reml_foreign_owner_new(token, release_source_owner as *mut c_void) }
}

fn source_token(value: *mut c_void) -> *mut c_void {
    unsafe { reml_foreign_owner_payload_for(value, release_source_owner as *mut c_void) }
}

fn failure() -> HostError {
    HostError::new(HostErrorKind::HostFailure)
}

fn source_result(result: Result<ProfileHostAbiValue, HostError>) -> *mut c_void {
    unsafe {
        match result {
            Ok(ProfileHostAbiValue::Unit) => reml_result_ok_payload(null_mut()),
            Ok(ProfileHostAbiValue::Message(message)) => {
                let value = message.0 as *mut c_void;
                std::mem::forget(message);
                reml_result_ok_payload(value)
            }
            Ok(value) => reml_result_ok_payload(source_owner(value)),
            Err(error) => reml_result_err_payload(runtime_owned_record(vec![
                reml_adt_new(error.kind as i32, null_mut()),
                runtime_box_string(error.message),
            ])),
        }
    }
}

fn decode_result(value: *mut c_void) -> *mut c_void {
    let result = match unsafe { take_value(value) } {
        Some(ProfileHostAbiValue::Result(result)) => result.map(|value| *value),
        _ => Err(failure()),
    };
    source_result(result)
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_manifest_v2() -> *mut c_void {
    source_owner(ProfileHostAbiValue::Manifest(CapabilityManifest))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_instantiate_v2(
    manifest: *mut c_void,
) -> *mut c_void {
    let valid = unsafe {
        with_value_ref(source_token(manifest), |value| {
            matches!(value, ProfileHostAbiValue::Manifest(_))
        })
    };
    unsafe { dec_ref(manifest) };
    source_result(if valid == Some(true) {
        Ok(ProfileHostAbiValue::Host(Host))
    } else {
        Err(failure())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_shutdown_v2(host: *mut c_void) -> *mut c_void {
    let result = reml_profile_host_capability_shutdown_v1(source_token(host));
    unsafe { dec_ref(host) };
    decode_result(result)
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_post_v2(
    event_loop: *mut c_void,
    message: *mut c_void,
) -> *mut c_void {
    decode_result(reml_profile_host_event_post_v1(event_loop, message))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_receive_v2(
    event_loop: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    decode_result(reml_profile_host_event_receive_v1(event_loop, cancellation))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_suspend_v2(event_loop: *mut c_void) -> *mut c_void {
    decode_result(reml_profile_host_event_suspend_v1(event_loop))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_resume_v2(
    event_loop: *mut c_void,
    token: *mut c_void,
) -> *mut c_void {
    let result = reml_profile_host_event_resume_v1(event_loop, source_token(token));
    unsafe { dec_ref(token) };
    decode_result(result)
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_terminate_v2(
    event_loop: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    decode_result(reml_profile_host_event_terminate_v1(event_loop, deadline))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inc_ref, p50_errors_record_fields, reml_adt_payload, reml_box_i64, reml_is_ctor_tag,
        reml_unbox_i64, RESULT_TAG_ERR, RESULT_TAG_OK,
    };

    unsafe fn ok_payload(result: *mut c_void) -> *mut c_void {
        assert!(reml_is_ctor_tag(result, RESULT_TAG_OK));
        let payload = reml_adt_payload(result);
        inc_ref(payload);
        dec_ref(result);
        payload
    }

    #[test]
    fn source_host_shuts_down_once() {
        let manifest = reml_profile_host_capability_manifest_v2();
        unsafe {
            let host = ok_payload(reml_profile_host_capability_instantiate_v2(manifest));
            assert_eq!(
                ok_payload(reml_profile_host_capability_shutdown_v2(host)),
                null_mut()
            );
        }
    }

    #[test]
    fn event_results_keep_the_message_and_release_rejected_owners() {
        let options = abi_value(ProfileHostAbiValue::EventLoopOptions(
            EventLoopOptions::new(1, 12).unwrap(),
        ));
        let running = reml_profile_host_event_loop_v1(options);
        assert!(release_profile_host_value(options));
        unsafe {
            let placed = reml_profile_host_event_post_v2(running, reml_box_i64(9));
            assert_eq!(ok_payload(placed), null_mut());
            let rejected_message = reml_profile_host_capability_manifest_v2();
            let token = source_token(rejected_message);
            let rejected = reml_profile_host_event_post_v2(running, rejected_message);
            assert!(reml_is_ctor_tag(rejected, RESULT_TAG_ERR));
            let error = p50_errors_record_fields(reml_adt_payload(rejected), 2).unwrap();
            assert!(reml_is_ctor_tag(
                error[0],
                HostErrorKind::QuotaExceeded as i32
            ));
            assert!(take_value(token).is_none());
            dec_ref(rejected);

            let suspended = ok_payload(reml_profile_host_event_suspend_v2(running));
            let resumed = reml_profile_host_event_resume_v2(running, suspended);
            assert_eq!(ok_payload(resumed), null_mut());
            let received = ok_payload(reml_profile_host_event_receive_v2(running, null_mut()));
            assert_eq!(reml_unbox_i64(received), 9);
            dec_ref(received);
            let terminated = reml_profile_host_event_terminate_v2(running, null_mut());
            assert_eq!(ok_payload(terminated), null_mut());
            assert!(!release_profile_host_value(running));
        }
    }
}
