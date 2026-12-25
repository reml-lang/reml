use super::*;

unsafe extern "C" {
    fn reml_ctor_payload_Err(value: *mut c_void) -> *mut c_void;
    fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
}

extern "C" fn text_all_alphabetic(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    if argc != 1 || argv.is_null() {
        return std::ptr::null_mut();
    }
    let value = unsafe { *argv };
    let scalar = runtime_text_char_from_value(value);
    unsafe { reml_box_bool(u8::from(scalar.is_some_and(char::is_alphabetic))) }
}

#[path = "std_text_arc_lifecycle_tests/bytes.rs"]
mod bytes;
#[path = "std_text_arc_lifecycle_tests/ownership.rs"]
mod ownership;
#[path = "std_text_arc_lifecycle_tests/pretty.rs"]
mod pretty;
#[path = "std_text_arc_lifecycle_tests/stream_decode.rs"]
mod stream_decode;
#[path = "std_text_arc_lifecycle_tests/transform.rs"]
mod transform;
#[path = "std_text_arc_lifecycle_tests/unicode.rs"]
mod unicode;
