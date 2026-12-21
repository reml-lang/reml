// Windows には弱いシンボルの代替がないため、Rust 側の定義をリンクに含める。
#[cfg(windows)]
use reml_runtime as _;

use std::ffi::c_void;

#[repr(C)]
pub struct reml_resume_frame_t {
    _private: [u8; 0],
}

#[link(name = "reml_runtime", kind = "static")]
extern "C" {
    fn reml_resume_frame_new(
        fn_ptr: extern "C" fn(*mut reml_resume_frame_t, *mut c_void) -> *mut c_void,
        data: *mut c_void,
    ) -> *mut reml_resume_frame_t;
    fn reml_resume_invoke(resume_ptr: *mut c_void, payload: *mut c_void) -> *mut c_void;
}

extern "C" fn resume_identity(
    _frame: *mut reml_resume_frame_t,
    payload: *mut c_void,
) -> *mut c_void {
    payload
}

#[test]
fn resume_frame_identity_returns_payload() {
    let payload = Box::new(42_i64);
    let payload_ptr = Box::into_raw(payload) as *mut c_void;
    let frame = unsafe { reml_resume_frame_new(resume_identity, std::ptr::null_mut()) };
    assert!(!frame.is_null(), "resume frame should be allocated");
    let result = unsafe { reml_resume_invoke(frame as *mut c_void, payload_ptr) };
    assert_eq!(result, payload_ptr, "resume should return payload pointer");
    unsafe {
        drop(Box::from_raw(payload_ptr as *mut i64));
    }
}
