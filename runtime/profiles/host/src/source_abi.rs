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
    source_owner(ProfileHostAbiValue::Manifest(CapabilityManifest::default()))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_require_v2(
    manifest: *mut c_void,
    id: reml_string_t,
    limits: *mut c_void,
) -> *mut c_void {
    let limit = crate::concurrency_resource_abi::resource_limit_set_from_source_value(limits)
        .map_or(ManifestLimit::Invalid, ManifestLimit::Source);
    let Some(id) = (unsafe { decode_id(id) }) else {
        return null_mut();
    };
    let next = unsafe {
        with_value_ref(source_token(manifest), |value| match value {
            ProfileHostAbiValue::Manifest(manifest) => Some(manifest.with_limit(id, limit)),
            _ => None,
        })
    }
    .flatten();
    next.map_or(null_mut(), |manifest| {
        source_owner(ProfileHostAbiValue::Manifest(manifest))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_instantiate_v2(
    manifest: *mut c_void,
) -> *mut c_void {
    let declaration = unsafe {
        with_value_ref(source_token(manifest), |value| match value {
            ProfileHostAbiValue::Manifest(manifest) => Some(manifest.clone()),
            _ => None,
        })
    }
    .flatten();
    unsafe { dec_ref(manifest) };
    source_result(
        declaration
            .ok_or_else(failure)
            .and_then(instantiate)
            .map(ProfileHostAbiValue::Host),
    )
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_query_v3(
    host: *mut c_void,
    id: reml_string_t,
) -> *mut c_void {
    reml_profile_host_capability_query_v2(source_token(host), id)
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_query_detail_v2(
    host: *mut c_void,
    id: reml_string_t,
) -> *mut c_void {
    reml_profile_host_capability_query_detail_v1(source_token(host), id)
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_request_v2(
    host: *mut c_void,
    id: reml_string_t,
) -> *mut c_void {
    decode_result(reml_profile_host_capability_request_v1(
        source_token(host),
        id,
    ))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_revoke_v2(
    host: *mut c_void,
    grant: *mut c_void,
) -> *mut c_void {
    let result = reml_profile_host_capability_revoke_v1(source_token(host), source_token(grant));
    unsafe { dec_ref(grant) };
    decode_result(result)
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
        reml_std_concurrency_resource_cpu_quota_cores,
        reml_std_concurrency_resource_memory_limit_hard, reml_unbox_i64, Map_u002Eempty_map,
        RESULT_TAG_ERR, RESULT_TAG_OK,
    };

    fn str_arg(text: &str) -> reml_string_t {
        reml_string_t {
            data: text.as_ptr(),
            length: text.len() as i64,
        }
    }

    unsafe fn ok_payload(result: *mut c_void) -> *mut c_void {
        assert!(reml_is_ctor_tag(result, RESULT_TAG_OK));
        let payload = reml_adt_payload(result);
        inc_ref(payload);
        dec_ref(result);
        payload
    }

    #[test]
    fn source_manifest_keeps_limits_after_inputs_are_released() {
        use crate::runtime::std_concurrency_runtime::{CpuQuota, MemoryLimit};
        use std::num::NonZeroU64;

        let original = reml_profile_host_capability_manifest_v2();
        let annotation = serde_json::json!({"provider": ["host", 4]});
        let limits = unsafe {
            let cpu = ok_payload(reml_std_concurrency_resource_cpu_quota_cores(2));
            let memory = ok_payload(reml_std_concurrency_resource_memory_limit_hard(4096));
            let map = crate::collections_map_abi::runtime_map_insert_owned_local(
                Map_u002Eempty_map(),
                runtime_box_string("case"),
                crate::data_value_abi::runtime_json_value(crate::data::json::Json::from_serde(
                    annotation.clone(),
                )),
            );
            runtime_owned_record(vec![map, cpu, memory])
        };
        let required =
            reml_profile_host_capability_require_v2(original, str_arg("storage"), limits);
        unsafe {
            dec_ref(limits);
            inc_ref(required);
            let host = ok_payload(reml_profile_host_capability_instantiate_v2(required));
            let source_limits = with_value_ref(source_token(required), |value| match value {
                ProfileHostAbiValue::Manifest(manifest) => manifest.requirements["storage"].clone(),
                _ => panic!("manifest"),
            })
            .unwrap();
            let ManifestLimit::Source(source_limits) = source_limits else {
                panic!("source limits");
            };
            assert_eq!(source_limits.cpu, Some(CpuQuota::cores(2).unwrap()));
            assert_eq!(
                source_limits.memory,
                Some(MemoryLimit::hard(NonZeroU64::new(4096).unwrap()))
            );
            assert_eq!(source_limits.annotations["case"], annotation);
            assert_eq!(
                ok_payload(reml_profile_host_capability_shutdown_v2(host)),
                null_mut()
            );
            let empty = ok_payload(reml_profile_host_capability_instantiate_v2(original));
            let detail = reml_profile_host_capability_query_detail_v2(empty, str_arg("storage"));
            let error = p50_errors_record_fields(detail, 4).unwrap()[0];
            let denial = p50_errors_record_fields(error, 6).unwrap()[2];
            assert!(reml_is_ctor_tag(denial, DenialReason::PolicyDenied as i32));
            dec_ref(detail);
            assert_eq!(
                ok_payload(reml_profile_host_capability_shutdown_v2(empty)),
                null_mut()
            );
            dec_ref(required);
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
