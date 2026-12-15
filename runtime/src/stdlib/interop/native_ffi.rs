//! 起動時の権限とFFIバインディングの発行元をネイティブABIで検査する。

use std::ffi::c_void;
use std::ptr::null_mut;

use crate::launch_capability_abi::native_launch_grant;
use crate::parse::ffi::reml_string_t;
use crate::{
    dec_ref, inc_ref, net_string_from_value, reml_adt_new, reml_box_float, reml_call,
    reml_foreign_owner_new, reml_foreign_owner_payload_for, reml_get_type_tag,
    reml_result_err_payload, reml_result_ok_payload, reml_unbox_float, runtime_box_string,
    runtime_owned_record, REML_TAG_FLOAT,
};

type Value = *mut c_void;

unsafe extern "C" {
    fn reml_std_interop_ffi_load_v1(path: Value, options: Value) -> Value;
    fn reml_std_interop_ffi_close_v1(library: Value) -> Value;
    fn reml_std_interop_ffi_symbol_v1(library: Value, name: Value, layouts: Value) -> Value;
    fn reml_std_interop_ffi_call_v1(function: Value, arguments: Value) -> Value;
    fn reml_std_interop_c_dsl_bind_library(name: reml_string_t) -> Value;
    fn reml_std_interop_c_dsl_bind_fn(library: Value, name: Value, signature: Value) -> Value;
    fn reml_std_interop_c_dsl_wrap_v1(function: Value, options: Value) -> Value;
    fn reml_std_interop_c_get_function_v1(
        library: Value,
        name: reml_string_t,
        signature: Value,
    ) -> Value;
    fn reml_std_interop_c_call_ffi_v1(function: Value, arguments: Value) -> Value;
    fn reml_std_interop_c_call_with_capability_v1(
        capability: Value,
        function: Value,
        arguments: Value,
    ) -> Value;
    fn reml_ffi_is_f64_to_f64_signature_v1(signature: Value) -> bool;
    fn reml_is_ctor_Ok(value: Value) -> bool;
    fn reml_ctor_payload_Ok(value: Value) -> Value;
}

#[repr(i32)]
enum ErrorKind {
    SymbolNotFound = 1,
    InvalidSignature = 2,
    InvalidArgument = 3,
    UnsupportedPlatform = 6,
    CallFailed = 7,
    PermissionDenied = 8,
}

fn fail(kind: ErrorKind, code: &str) -> Value {
    unsafe {
        reml_result_err_payload(runtime_owned_record(vec![
            reml_adt_new(kind as i32, null_mut()),
            runtime_box_string(code),
            null_mut(),
            null_mut(),
        ]))
    }
}

fn authorized(launch_id: u64, operation: impl FnOnce() -> Value) -> Value {
    if native_launch_grant(launch_id, "c-ffi").flatten().is_none() {
        fail(ErrorKind::PermissionDenied, "ffi.capability.denied")
    } else {
        operation()
    }
}

#[no_mangle]
pub extern "C" fn reml_std_interop_ffi_load_v2(
    path: Value,
    options: Value,
    launch_id: u64,
) -> Value {
    authorized(launch_id, || unsafe {
        reml_std_interop_ffi_load_v1(path, options)
    })
}

#[no_mangle]
pub extern "C" fn reml_std_interop_ffi_close_v2(library: Value, launch_id: u64) -> Value {
    if native_launch_grant(launch_id, "c-ffi").flatten().is_none() {
        // owned引数は拒否時も呼び出し側に戻らない。
        unsafe { dec_ref(library) };
        return fail(ErrorKind::PermissionDenied, "ffi.capability.denied");
    }
    unsafe { reml_std_interop_ffi_close_v1(library) }
}

#[no_mangle]
pub extern "C" fn reml_std_interop_ffi_symbol_v2(
    library: Value,
    name: Value,
    layouts: Value,
    launch_id: u64,
) -> Value {
    authorized(launch_id, || unsafe {
        reml_std_interop_ffi_symbol_v1(library, name, layouts)
    })
}

#[no_mangle]
pub extern "C" fn reml_std_interop_ffi_call_v2(
    function: Value,
    arguments: Value,
    launch_id: u64,
) -> Value {
    authorized(launch_id, || unsafe {
        let dsl = dsl_function(function);
        if dsl.is_null() {
            return reml_std_interop_ffi_call_v1(function, arguments);
        }
        reml_call(dsl, 1, [arguments].as_mut_ptr())
    })
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_bind_library_v2(name: reml_string_t, launch_id: u64) -> Value {
    authorized(launch_id, || unsafe {
        reml_std_interop_c_dsl_bind_library(name)
    })
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_dsl_bind_library_v2(
    name: reml_string_t,
    launch_id: u64,
) -> Value {
    reml_std_interop_c_bind_library_v2(name, launch_id)
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_get_function_v2(
    library: Value,
    name: reml_string_t,
    signature: Value,
    launch_id: u64,
) -> Value {
    authorized(launch_id, || unsafe {
        reml_std_interop_c_get_function_v1(library, name, signature)
    })
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_call_ffi_v2(
    function: Value,
    arguments: Value,
    launch_id: u64,
) -> Value {
    authorized(launch_id, || unsafe {
        reml_std_interop_c_call_ffi_v1(function, arguments)
    })
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_call_with_capability_v2(
    capability: Value,
    function: Value,
    arguments: Value,
    launch_id: u64,
) -> Value {
    authorized(launch_id, || unsafe {
        reml_std_interop_c_call_with_capability_v1(capability, function, arguments)
    })
}

unsafe extern "C" fn release_dsl_function(closure: Value) {
    unsafe { dec_ref(closure) };
}

unsafe fn dsl_function(value: Value) -> Value {
    unsafe { reml_foreign_owner_payload_for(value, release_dsl_function as Value) }
}

fn own_dsl_function(outcome: Value) -> Value {
    unsafe {
        if !reml_is_ctor_Ok(outcome) {
            return outcome;
        }
        let closure = reml_ctor_payload_Ok(outcome);
        inc_ref(closure);
        dec_ref(outcome);
        let owner = reml_foreign_owner_new(closure, release_dsl_function as Value);
        if owner.is_null() {
            dec_ref(closure);
            return fail(ErrorKind::CallFailed, "ffi.bind_fn.owner_allocation_failed");
        }
        reml_result_ok_payload(owner)
    }
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_dsl_bind_fn_v2(
    library: Value,
    name: Value,
    signature: Value,
    launch_id: u64,
) -> Value {
    authorized(launch_id, || {
        own_dsl_function(unsafe { reml_std_interop_c_dsl_bind_fn(library, name, signature) })
    })
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_dsl_wrap_v2(
    function: Value,
    options: Value,
    launch_id: u64,
) -> Value {
    authorized(launch_id, || {
        let closure = unsafe { dsl_function(function) };
        own_dsl_function(unsafe { reml_std_interop_c_dsl_wrap_v1(closure, options) })
    })
}

#[cfg(target_os = "macos")]
struct VerifiedLibrary(Value);

#[cfg(target_os = "macos")]
impl Drop for VerifiedLibrary {
    fn drop(&mut self) {
        unsafe { libc::dlclose(self.0) };
    }
}

struct VerifiedFunction {
    call: unsafe extern "C" fn(f64) -> f64,
    #[cfg(target_os = "macos")]
    _library: VerifiedLibrary,
}

impl VerifiedFunction {
    #[cfg(target_os = "macos")]
    fn cos() -> Option<Self> {
        use std::ffi::CStr;

        let path = c"/usr/lib/system/libsystem_m.dylib";
        let handle = unsafe {
            libc::dlopen(
                path.as_ptr(),
                libc::RTLD_NOW | libc::RTLD_LOCAL | libc::RTLD_FIRST,
            )
        };
        if handle.is_null() {
            return None;
        }
        let library = VerifiedLibrary(handle);
        let address = unsafe { libc::dlsym(handle, c"cos".as_ptr()) };
        if address.is_null() {
            return None;
        }
        let mut info = std::mem::MaybeUninit::<libc::Dl_info>::uninit();
        if unsafe { libc::dladdr(address, info.as_mut_ptr()) } == 0 {
            return None;
        }
        let info = unsafe { info.assume_init() };
        if info.dli_fname.is_null() || unsafe { CStr::from_ptr(info.dli_fname) } != path {
            return None;
        }
        // 固定したシステムライブラリの C の cos は double を一つ受け取り double を返す。
        let call =
            unsafe { std::mem::transmute::<Value, unsafe extern "C" fn(f64) -> f64>(address) };
        Some(Self {
            call,
            _library: library,
        })
    }

    #[cfg(not(target_os = "macos"))]
    fn cos() -> Option<Self> {
        None
    }
}

unsafe extern "C" fn release_verified(payload: Value) {
    drop(unsafe { Box::from_raw(payload.cast::<VerifiedFunction>()) });
}

fn bind_verified(name: Value) -> Value {
    match unsafe { net_string_from_value(name) }.as_deref() {
        Some("cos") => {}
        Some(_) => return fail(ErrorKind::SymbolNotFound, "ffi.verified.symbol_not_found"),
        None => return fail(ErrorKind::InvalidArgument, "ffi.verified.invalid_symbol"),
    }
    let Some(function) = VerifiedFunction::cos() else {
        return fail(
            ErrorKind::UnsupportedPlatform,
            "ffi.verified.provider_unavailable",
        );
    };
    let payload = Box::into_raw(Box::new(function)).cast();
    let owner = unsafe { reml_foreign_owner_new(payload, release_verified as Value) };
    if owner.is_null() {
        unsafe { release_verified(payload) };
        return fail(
            ErrorKind::CallFailed,
            "ffi.verified.owner_allocation_failed",
        );
    }
    unsafe { reml_result_ok_payload(owner) }
}

#[no_mangle]
pub extern "C" fn reml_std_interop_ffi_bind_verified_v1(name: Value, launch_id: u64) -> Value {
    authorized(launch_id, || bind_verified(name))
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_dsl_bind_verified_v1(
    name: Value,
    signature: Value,
    launch_id: u64,
) -> Value {
    authorized(launch_id, || {
        if unsafe { reml_ffi_is_f64_to_f64_signature_v1(signature) } {
            bind_verified(name)
        } else {
            fail(
                ErrorKind::InvalidSignature,
                "ffi.verified.signature_unsupported",
            )
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_std_interop_ffi_call_verified_v1(
    function: Value,
    arguments: Value,
    launch_id: u64,
) -> Value {
    authorized(launch_id, || unsafe {
        let payload = reml_foreign_owner_payload_for(function, release_verified as Value);
        let Some(function) = payload.cast::<VerifiedFunction>().as_ref() else {
            return fail(ErrorKind::InvalidArgument, "ffi.verified.invalid_function");
        };
        if arguments.is_null() || reml_get_type_tag(arguments) != REML_TAG_FLOAT {
            return fail(ErrorKind::InvalidArgument, "ffi.call.arguments_mismatch");
        }
        let value = (function.call)(reml_unbox_float(arguments));
        reml_result_ok_payload(reml_box_float(value))
    })
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::launch_capability_abi::{
        reml_capture_launch_capabilities_v1, reml_release_launch_capabilities_v1,
        with_native_launch_capabilities,
    };
    use crate::{native_value_access::p50_record_field, reml_adt_payload, reml_is_ctor_tag};

    #[test]
    fn verified_owner_requires_the_current_launch_grant_at_call_time() {
        let granted = with_native_launch_capabilities("c-ffi@stable".into(), || {
            reml_capture_launch_capabilities_v1()
        });
        let denied = with_native_launch_capabilities(String::new(), || {
            reml_capture_launch_capabilities_v1()
        });
        unsafe {
            let name = runtime_box_string("cos");
            let bound = reml_std_interop_ffi_bind_verified_v1(name, granted);
            assert!(reml_is_ctor_Ok(bound));
            let function = reml_ctor_payload_Ok(bound);
            let argument = reml_box_float(0.0);
            let refused = reml_std_interop_ffi_call_verified_v1(function, argument, denied);
            let kind = p50_record_field(reml_adt_payload(refused), 0, 4).unwrap();
            assert!(reml_is_ctor_tag(kind, ErrorKind::PermissionDenied as i32));
            let accepted = reml_std_interop_ffi_call_verified_v1(function, argument, granted);
            assert!(reml_is_ctor_Ok(accepted));
            assert_eq!(reml_unbox_float(reml_ctor_payload_Ok(accepted)), 1.0);
            for value in [accepted, refused, argument, bound, name] {
                dec_ref(value);
            }
        }
        reml_release_launch_capabilities_v1(granted);
        reml_release_launch_capabilities_v1(denied);
    }
}
