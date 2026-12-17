//! Builds owned native byte arrays via the C runtime helper.
use std::ffi::c_void;

unsafe extern "C" {
    fn reml_array_from_bytes(bytes: *const u8, len: i64) -> *mut c_void;
}

pub(super) unsafe fn runtime_box_bytes_array(bytes: &[u8]) -> *mut c_void {
    unsafe { reml_array_from_bytes(bytes.as_ptr(), bytes.len() as i64) }
}
