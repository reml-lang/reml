// Windows には弱いシンボルの代替がないため、Rust 側の定義をリンクに含める。
#[cfg(windows)]
use reml_runtime as _;

use std::ffi::c_void;
use std::fs;
use std::process::Command;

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

fn spawn_crash_child(test_name: &str, mode: &str) {
    let exe = std::env::current_exe().expect("failed to locate test binary");
    let mut log_path = std::env::temp_dir();
    log_path.push(format!("reml-invalid-resume-{}-{}.log", test_name, mode));
    let _ = fs::remove_file(&log_path);
    let output = Command::new(exe)
        .arg("--exact")
        .arg(test_name)
        .arg("--nocapture")
        .env("REML_INVALID_RESUME_CHILD", mode)
        .env("REML_EFFECT_LOG_PATH", &log_path)
        .output()
        .expect("failed to spawn child test");
    assert!(
        !output.status.success(),
        "invalid_resume should terminate process (mode={mode})"
    );
    let merged = fs::read_to_string(&log_path).unwrap_or_else(|_| {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        format!("{stderr}{stdout}")
    });
    assert!(
        merged.contains("effects.handler.invalid_resume"),
        "expected invalid_resume diagnostic/audit in output (mode={mode})"
    );
}

#[test]
fn invalid_resume_null_subprocess() {
    spawn_crash_child("invalid_resume_null_child", "null");
}

#[test]
fn invalid_resume_double_subprocess() {
    spawn_crash_child("invalid_resume_double_child", "double");
}

#[test]
fn invalid_resume_null_child() {
    if std::env::var("REML_INVALID_RESUME_CHILD").ok().as_deref() != Some("null") {
        return;
    }
    unsafe {
        reml_resume_invoke(std::ptr::null_mut(), std::ptr::null_mut());
    }
    panic!("expected abort on null resume");
}

#[test]
fn invalid_resume_double_child() {
    if std::env::var("REML_INVALID_RESUME_CHILD").ok().as_deref() != Some("double") {
        return;
    }
    let payload = Box::new(1_i64);
    let payload_ptr = Box::into_raw(payload) as *mut c_void;
    let frame = unsafe { reml_resume_frame_new(resume_identity, std::ptr::null_mut()) };
    assert!(!frame.is_null(), "resume frame should be allocated");
    unsafe {
        let _ = reml_resume_invoke(frame as *mut c_void, payload_ptr);
        let _ = reml_resume_invoke(frame as *mut c_void, payload_ptr);
    }
    panic!("expected abort on double resume");
}
