//! Converts native environment paths and errors, and audits successful changes to the host environment.
use super::{
    dec_ref, reml_adt_new, reml_record_from, reml_result_err_payload, reml_result_ok_payload,
    runtime_box_string, runtime_string_from_abi,
};
use ::time::{format_description::well_known::Rfc3339, OffsetDateTime};
use serde_json::Value;
use std::ffi::c_void;

#[cfg(not(target_family = "wasm"))]
extern "C" {
    fn reml_closure_code_ptr(closure: *mut c_void) -> *mut c_void;
    fn reml_panic_raise(data: *const u8, length: i64);
}

fn env_error_kind_tag(kind: crate::system::env::EnvErrorKind) -> i32 {
    match kind {
        crate::system::env::EnvErrorKind::NotFound => 0,
        crate::system::env::EnvErrorKind::PermissionDenied => 1,
        crate::system::env::EnvErrorKind::InvalidEncoding => 2,
        crate::system::env::EnvErrorKind::UnsupportedPlatform => 3,
        crate::system::env::EnvErrorKind::IoFailure => 4,
    }
}

enum EnvErrorLayout {
    Native,
    Structural,
}

unsafe fn runtime_box_env_error(
    error: &crate::system::env::EnvError,
    layout: EnvErrorLayout,
) -> *mut c_void {
    let kind = unsafe { reml_adt_new(env_error_kind_tag(error.kind), std::ptr::null_mut()) };
    let message = unsafe { runtime_box_string(&error.message) };
    let key = error
        .key
        .as_deref()
        .map(|value| unsafe { runtime_box_string(value) })
        .unwrap_or(std::ptr::null_mut());
    let mut fields = match layout {
        EnvErrorLayout::Native => [kind, message, key],
        EnvErrorLayout::Structural => [key, kind, message],
    };
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        if !field.is_null() {
            unsafe { dec_ref(field) };
        }
    }
    record
}

#[cfg(not(target_family = "wasm"))]
fn runtime_box_env_path_result(
    result: crate::system::env::EnvResult<std::path::PathBuf>,
) -> *mut c_void {
    match result {
        Ok(path) => boxed_env_path(&path),
        Err(error) => unsafe {
            reml_result_err_payload(runtime_box_env_error(&error, EnvErrorLayout::Native))
        },
    }
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_env_cache_dir"]
pub extern "C" fn reml_runtime_system_env_cache_dir(
    app: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let app = unsafe { runtime_string_from_abi(app) };
    runtime_box_env_path_result(crate::system::env::cache_dir(&app))
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_env_config_dir"]
pub extern "C" fn reml_runtime_system_env_config_dir(
    app: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let app = unsafe { runtime_string_from_abi(app) };
    runtime_box_env_path_result(crate::system::env::config_dir(&app))
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_env_current_dir"]
pub extern "C" fn reml_runtime_system_env_current_dir() -> *mut c_void {
    runtime_box_env_path_result(crate::system::env::current_dir())
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_env_current_exe"]
pub extern "C" fn reml_runtime_system_env_current_exe() -> *mut c_void {
    runtime_box_env_path_result(crate::system::env::current_exe())
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_env_get"]
pub extern "C" fn reml_runtime_system_env_get(
    name: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let name = unsafe { runtime_string_from_abi(name) };
    match crate::system::env::get_env(&name) {
        Ok(value) => unsafe {
            reml_result_ok_payload(
                value
                    .as_deref()
                    .map(|value| runtime_box_string(value))
                    .unwrap_or(std::ptr::null_mut()),
            )
        },
        Err(error) => unsafe {
            reml_result_err_payload(runtime_box_env_error(&error, EnvErrorLayout::Native))
        },
    }
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_env_home_dir"]
pub extern "C" fn reml_runtime_system_env_home_dir() -> *mut c_void {
    match crate::system::env::home_dir() {
        Ok(Some(path)) => boxed_env_path(&path),
        Ok(None) => unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
        Err(error) => unsafe {
            reml_result_err_payload(runtime_box_env_error(&error, EnvErrorLayout::Native))
        },
    }
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_env_temp_dir"]
pub extern "C" fn reml_runtime_system_env_temp_dir() -> *mut c_void {
    runtime_box_env_path_result(crate::system::env::temp_dir())
}

#[export_name = "reml_std_platform_system_env_has_capability"]
pub extern "C" fn reml_platform_system_env_has_capability(
    id: crate::parse::ffi::reml_string_t,
) -> bool {
    let capability = unsafe { runtime_string_from_abi(id) };
    crate::runtime::api::has_capability(&capability)
}

thread_local! {
    static ENV_MUTATION_CALLSITE: std::cell::RefCell<Option<Value>> = const {
        std::cell::RefCell::new(None)
    };
}

/// Stages the location immediately before a generated call to set or remove an environment key.
///
/// # Safety
/// `file` must point to a valid NUL-terminated string for this call.
#[no_mangle]
pub unsafe extern "C" fn reml_platform_env_mutation_callsite(
    file: *const std::ffi::c_char,
    line: u32,
    column: u32,
) {
    let callsite = (!file.is_null() && line > 0 && column > 0).then(|| {
        let file = unsafe { std::ffi::CStr::from_ptr(file) }.to_string_lossy();
        serde_json::json!({"file": file, "line": line, "column": column})
    });
    ENV_MUTATION_CALLSITE.with(|staged| staged.replace(callsite));
}

/// Stages an indirect call site only for closures that consume it synchronously.
///
/// # Safety
/// `closure` must be null or a runtime value, and `file` must be a valid C string.
#[cfg(not(target_family = "wasm"))]
#[no_mangle]
pub unsafe extern "C" fn reml_platform_env_mutation_indirect_callsite(
    closure: *mut c_void,
    file: *const std::ffi::c_char,
    line: u32,
    column: u32,
) {
    if closure.is_null() || unsafe { super::reml_get_type_tag(closure) } != super::REML_TAG_CLOSURE
    {
        return;
    }
    let code = unsafe { reml_closure_code_ptr(closure) };
    if code == reml_platform_env_remove_callable as *mut c_void
        || code == reml_platform_env_set_callable as *mut c_void
    {
        unsafe { reml_platform_env_mutation_callsite(file, line, column) };
    }
}

#[cfg(not(target_family = "wasm"))]
unsafe fn env_callable_arguments<const N: usize>(
    argc: i64,
    argv: *mut *mut c_void,
) -> Option<[crate::parse::ffi::reml_string_t; N]> {
    if argc == N as i64 && !argv.is_null() {
        return Some(std::array::from_fn(|index| unsafe {
            super::reml_unbox_string(*argv.add(index))
        }));
    }
    ENV_MUTATION_CALLSITE.with(|staged| staged.take());
    let message = b"invalid argument count for platform environment mutation";
    unsafe { reml_panic_raise(message.as_ptr(), message.len() as i64) };
    None
}

/// # Safety
/// `argv` must point to `argc` boxed arguments, with one string for a legal call.
#[cfg(not(target_family = "wasm"))]
#[no_mangle]
pub unsafe extern "C" fn reml_platform_env_remove_callable(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    let Some([key]) = (unsafe { env_callable_arguments(argc, argv) }) else {
        return std::ptr::null_mut();
    };
    reml_platform_system_env_remove_env(key)
}

/// # Safety
/// `argv` must point to `argc` boxed arguments, with two strings for a legal call.
#[cfg(not(target_family = "wasm"))]
#[no_mangle]
pub unsafe extern "C" fn reml_platform_env_set_callable(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    let Some([key, value]) = (unsafe { env_callable_arguments(argc, argv) }) else {
        return std::ptr::null_mut();
    };
    reml_platform_system_env_set_env_v1(key, value)
}

fn record_platform_env_mutation_audit(
    operation: &str,
    key: &str,
    requested_by: &str,
    callsite: Option<Value>,
) {
    let mut envelope = env_mutation_envelope(operation, key, requested_by);
    if let Some(callsite) = callsite {
        envelope.insert_metadata("platform.callsite", callsite);
    }
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let event = crate::audit::AuditEvent::new(timestamp, envelope);
    crate::capability::registry::CapabilityRegistry::registry().record_audit_event(event);
}

#[export_name = "reml_std_platform_system_env_remove_env"]
pub extern "C" fn reml_platform_system_env_remove_env(
    key: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let callsite = ENV_MUTATION_CALLSITE.with(|staged| staged.take());
    let key = unsafe { runtime_string_from_abi(key) };
    match crate::system::env::remove_env(&key) {
        Ok(()) => {
            record_platform_env_mutation_audit(
                "remove",
                &key,
                "std.platform.system.env.remove_env",
                callsite,
            );
            unsafe { reml_result_ok_payload(std::ptr::null_mut()) }
        }
        Err(error) => unsafe {
            reml_result_err_payload(runtime_box_env_error(&error, EnvErrorLayout::Structural))
        },
    }
}

#[export_name = "reml_std_platform_system_env_set_env_v1"]
pub extern "C" fn reml_platform_system_env_set_env_v1(
    key: crate::parse::ffi::reml_string_t,
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let callsite = ENV_MUTATION_CALLSITE.with(|staged| staged.take());
    let key = unsafe { runtime_string_from_abi(key) };
    let value = unsafe { runtime_string_from_abi(value) };
    match crate::system::env::set_env(&key, &value) {
        Ok(()) => {
            record_platform_env_mutation_audit(
                "set",
                &key,
                "std.platform.system.env.set_env",
                callsite,
            );
            unsafe { reml_result_ok_payload(std::ptr::null_mut()) }
        }
        Err(error) => unsafe {
            reml_result_err_payload(runtime_box_env_error(&error, EnvErrorLayout::Structural))
        },
    }
}

#[cfg(not(target_family = "wasm"))]
fn boxed_env_path(path: &std::path::Path) -> *mut c_void {
    match path.to_str() {
        Some(path) => unsafe { reml_result_ok_payload(runtime_box_string(path)) },
        None => {
            let error = crate::system::env::EnvError::new(
                crate::system::env::EnvErrorKind::InvalidEncoding,
                "native path is not valid UTF-8",
            );
            unsafe {
                reml_result_err_payload(runtime_box_env_error(&error, EnvErrorLayout::Native))
            }
        }
    }
}

fn env_mutation_envelope(
    operation: &str,
    key: &str,
    requested_by: &str,
) -> crate::audit::AuditEnvelope {
    let target = crate::platform::current_target();
    let mut envelope = crate::audit::AuditEnvelope::new();
    envelope.capability = Some("system.env".into());
    envelope.insert_metadata("event.kind", Value::String("env_mutation".into()));
    envelope.insert_metadata("platform.api", Value::String(requested_by.into()));
    envelope.insert_metadata("platform.code", Value::Null);
    envelope.insert_metadata(
        "platform.target",
        Value::String(format!("{}-{}", target.os, target.arch)),
    );
    envelope.insert_metadata("env.operation", Value::String(operation.into()));
    envelope.insert_metadata("env.key", Value::String(key.into()));
    envelope.insert_metadata("env.scope", Value::String("process".into()));
    envelope.insert_metadata("requested_by", Value::String(requested_by.into()));
    envelope
}

#[cfg(all(test, not(target_family = "wasm")))]
mod p50_system_env_process_second_runtime_tests {
    use super::*;
    use crate::{
        p50_errors_record_fields, reml_adt_payload, reml_get_type_tag, reml_is_ctor_tag,
        reml_unbox_string, REML_TAG_STRING, RESULT_TAG_ERR, RESULT_TAG_OK,
    };
    fn text(value: &'static str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }
    fn assert_ok_owned_string(result: *mut c_void) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        let payload = unsafe { reml_adt_payload(result) };
        assert!(!payload.is_null());
        assert_eq!(unsafe { reml_get_type_tag(payload) }, REML_TAG_STRING);
        assert!(!unsafe { runtime_string_from_abi(reml_unbox_string(payload)) }.is_empty());
        unsafe { dec_ref(result) };
    }

    #[test]
    fn env_path_provider_returns_owned_results_and_typed_errors_for_invalid_apps() {
        assert_ok_owned_string(reml_runtime_system_env_cache_dir(text("reml-test")));
        assert_ok_owned_string(reml_runtime_system_env_config_dir(text("reml-test")));
        assert_ok_owned_string(reml_runtime_system_env_current_dir());
        assert_ok_owned_string(reml_runtime_system_env_current_exe());
        assert_ok_owned_string(reml_runtime_system_env_temp_dir());

        let invalid = reml_runtime_system_env_cache_dir(text("bad/name"));
        assert!(unsafe { reml_is_ctor_tag(invalid, RESULT_TAG_ERR) });
        assert!(unsafe { p50_errors_record_fields(reml_adt_payload(invalid), 3) }.is_some());
        unsafe { dec_ref(invalid) };

        let home = reml_runtime_system_env_home_dir();
        assert!(unsafe { reml_is_ctor_tag(home, RESULT_TAG_OK) });
        let payload = unsafe { reml_adt_payload(home) };
        if !payload.is_null() {
            assert_eq!(unsafe { reml_get_type_tag(payload) }, REML_TAG_STRING);
        }
        unsafe { dec_ref(home) };
    }
}
#[cfg(all(test, not(feature = "metrics")))]
mod platform_env_runtime_tests {
    use super::*;
    use crate::runtime_abi_tests::{decode_err_payload, decode_ok_payload};
    #[test]
    fn platform_env_forwarder_shares_the_registry_and_audits_removal() {
        let capability = "runtime.async";
        assert!(super::reml_platform_system_env_has_capability(
            crate::parse::ffi::reml_string_t {
                data: capability.as_ptr(),
                length: capability.len() as i64,
            }
        ));

        let key = format!("REML_P50_PLATFORM_REMOVE_{}", std::process::id());
        std::env::set_var(&key, "present");
        let before = crate::capability::registry::CapabilityRegistry::registry()
            .capability_checks()
            .len();
        unsafe { reml_platform_env_mutation_callsite(c"fixture.reml".as_ptr(), 3, 7) };
        let removed =
            super::reml_platform_system_env_remove_env(crate::parse::ffi::reml_string_t {
                data: key.as_ptr(),
                length: key.len() as i64,
            });
        assert!(decode_ok_payload(removed).is_null());
        assert!(std::env::var_os(&key).is_none());
        let events =
            crate::capability::registry::CapabilityRegistry::registry().capability_checks();
        let event = events[before..]
            .iter()
            .find(|event| {
                event.event_kind() == Some("env_mutation")
                    && event
                        .envelope
                        .metadata
                        .get("env.key")
                        .and_then(Value::as_str)
                        == Some(key.as_str())
            })
            .expect("audit for the removed key");
        let metadata = &event.envelope.metadata;
        assert_eq!(metadata["env.operation"], "remove");
        assert_eq!(metadata["env.scope"], "process");
        assert_eq!(
            metadata["platform.api"],
            "std.platform.system.env.remove_env"
        );
        assert_eq!(metadata["platform.api"], metadata["requested_by"]);
        assert_eq!(metadata["platform.code"], Value::Null);
        let target = crate::platform::current_target();
        assert_eq!(
            metadata["platform.target"],
            format!("{}-{}", target.os, target.arch)
        );
        assert_eq!(
            metadata["platform.callsite"],
            serde_json::json!({"file": "fixture.reml", "line": 3, "column": 7})
        );
        assert!(ENV_MUTATION_CALLSITE.with(|staged| staged.borrow().is_none()));
    }

    #[test]
    fn platform_env_set_v1_validates_before_mutating_and_audits_success() {
        let key = format!("REML_P50_PLATFORM_SET_{}", std::process::id());
        let value = "portable-platform";
        let before = crate::capability::registry::CapabilityRegistry::registry()
            .capability_checks()
            .len();
        let result = super::reml_platform_system_env_set_env_v1(
            crate::parse::ffi::reml_string_t {
                data: key.as_ptr(),
                length: key.len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: value.as_ptr(),
                length: value.len() as i64,
            },
        );
        assert!(decode_ok_payload(result).is_null());
        assert_eq!(std::env::var(&key).as_deref(), Ok(value));
        let events =
            crate::capability::registry::CapabilityRegistry::registry().capability_checks();
        assert!(events[before..].iter().any(|event| {
            event.event_kind() == Some("env_mutation")
                && event
                    .envelope
                    .metadata
                    .get("env.operation")
                    .and_then(Value::as_str)
                    == Some("set")
        }));
        unsafe { super::dec_ref(result) };
        std::env::remove_var(key);

        let invalid = "BAD=KEY";
        let rejected = super::reml_platform_system_env_set_env_v1(
            crate::parse::ffi::reml_string_t {
                data: invalid.as_ptr(),
                length: invalid.len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: value.as_ptr(),
                length: value.len() as i64,
            },
        );
        assert!(!decode_err_payload(rejected).is_null());
        unsafe { super::dec_ref(rejected) };
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod env_boundary_tests {
    use super::*;
    use crate::{
        config_string_from_value, p50_errors_record_fields, reml_adt_payload, reml_is_ctor_tag,
        RESULT_TAG_ERR, RESULT_TAG_OK,
    };
    fn text(value: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }
    #[test]
    fn env_error_preserves_tags_in_native_and_callable_layouts() {
        use crate::system::env::{EnvError, EnvErrorKind};
        for (index, kind) in [
            EnvErrorKind::NotFound,
            EnvErrorKind::PermissionDenied,
            EnvErrorKind::InvalidEncoding,
            EnvErrorKind::UnsupportedPlatform,
            EnvErrorKind::IoFailure,
        ]
        .into_iter()
        .enumerate()
        {
            for key in [None, Some("key")] {
                let mut error = EnvError::new(kind, "message");
                if let Some(key) = key {
                    error = error.with_key(key);
                }
                for (layout, [kind_slot, message_slot, key_slot]) in [
                    (EnvErrorLayout::Native, [0, 1, 2]),
                    (EnvErrorLayout::Structural, [1, 2, 0]),
                ] {
                    let value = unsafe { runtime_box_env_error(&error, layout) };
                    let fields = unsafe { p50_errors_record_fields(value, 3) }.unwrap();
                    assert!(unsafe { reml_is_ctor_tag(fields[kind_slot], index as i32) });
                    assert_eq!(
                        unsafe { config_string_from_value(fields[key_slot]) }
                            .unwrap()
                            .as_deref(),
                        key
                    );
                    assert_eq!(
                        unsafe { config_string_from_value(fields[message_slot]) }
                            .unwrap()
                            .as_deref(),
                        Some("message")
                    );
                    unsafe { dec_ref(value) };
                }
            }
        }
    }
    #[test]
    fn env_path_returns_owned_strings_and_typed_utf8_errors() {
        let result = runtime_box_env_path_result(Ok(std::path::PathBuf::from("a/b")));
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        let value = unsafe { reml_adt_payload(result) };
        assert_eq!(
            unsafe { config_string_from_value(value) }
                .unwrap()
                .as_deref(),
            Some("a/b")
        );
        unsafe { dec_ref(result) };
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            let result = runtime_box_env_path_result(Ok(std::path::PathBuf::from(
                std::ffi::OsString::from_vec(vec![0xff]),
            )));
            assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
            let error = unsafe { reml_adt_payload(result) };
            let fields = unsafe { p50_errors_record_fields(error, 3) }.unwrap();
            assert!(fields[2].is_null());
            assert!(unsafe { reml_is_ctor_tag(fields[0], 2) });
            assert_eq!(
                unsafe { config_string_from_value(fields[1]) }
                    .unwrap()
                    .as_deref(),
                Some("native path is not valid UTF-8")
            );
            unsafe { dec_ref(result) };
        }
    }
    #[test]
    fn invalid_env_mutations_preserve_host_values_and_audit_and_missing_get_returns_none() {
        let key = format!("REML_CMR_ENV_BOUNDARY_{}", std::process::id());
        assert!(std::env::var_os(&key).is_none());
        let untouched = std::env::var_os("KEY");
        let before = crate::capability::registry::CapabilityRegistry::registry()
            .capability_checks()
            .len();
        for (key, value) in [("BAD=KEY", "value"), ("KEY", "bad\0value"), ("", "value")] {
            let rejected = reml_platform_system_env_set_env_v1(text(key), text(value));
            assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
            unsafe { dec_ref(rejected) };
        }
        let rejected = reml_platform_system_env_remove_env(text("BAD=KEY"));
        assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
        unsafe { dec_ref(rejected) };
        assert_eq!(
            crate::capability::registry::CapabilityRegistry::registry()
                .capability_checks()
                .len(),
            before
        );
        assert_eq!(std::env::var_os("KEY"), untouched);
        let missing = reml_runtime_system_env_get(text(&key));
        assert!(unsafe { reml_is_ctor_tag(missing, RESULT_TAG_OK) });
        assert!(unsafe { reml_adt_payload(missing) }.is_null());
        unsafe { dec_ref(missing) };
        assert!(std::env::var_os(&key).is_none());
    }
}
