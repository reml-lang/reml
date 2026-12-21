// Windows には弱いシンボルの代替がないため、Rust 側の定義をリンクに含める。
#[cfg(windows)]
use reml_runtime as _;

use std::ffi::CString;
use std::os::raw::c_char;

#[repr(C)]
#[derive(Clone, Copy)]
struct RemlString {
    data: *const c_char,
    length: i64,
}

#[link(name = "reml_runtime", kind = "static")]
extern "C" {
    fn Diagnostics_u002Eemit(diagnostic: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn Diagnostics_u002Ediagnostic_from_str(value: RemlString) -> *mut core::ffi::c_void;
}

#[test]
fn std_system_diagnostics_emit_facade_accepts_boxed_string_payload() {
    let text = "[diagnostics-facade] boxed string";
    let message = CString::new(text).expect("valid C string");
    let boxed = unsafe {
        Diagnostics_u002Ediagnostic_from_str(RemlString {
            data: message.as_ptr(),
            length: text.len() as i64,
        })
    };
    let result = unsafe { Diagnostics_u002Eemit(boxed) };
    assert!(
        result.is_null(),
        "println facade should return unit-compatible null"
    );
}
