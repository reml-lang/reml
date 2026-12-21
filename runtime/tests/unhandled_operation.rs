// Windows には弱いシンボルの代替がないため、Rust 側の定義をリンクに含める。
#[cfg(windows)]
use reml_runtime as _;

use std::ffi::{c_char, c_void, CString};
use std::fs;
use std::process::Command;

// The native archive calls standard I/O and time providers in the Rust runtime.
use reml_runtime as _;

#[link(name = "reml_runtime", kind = "static")]
extern "C" {
    fn reml_perform1(effect: *const c_char, payload: *mut c_void) -> *mut c_void;
}

fn spawn_crash_child(test_name: &str) {
    let exe = std::env::current_exe().expect("failed to locate test binary");
    let mut log_path = std::env::temp_dir();
    log_path.push(format!("reml-unhandled-operation-{}.log", test_name));
    let _ = fs::remove_file(&log_path);
    let output = Command::new(exe)
        .arg("--exact")
        .arg(test_name)
        .arg("--nocapture")
        .env("REML_UNHANDLED_CHILD", "1")
        .env("REML_EFFECT_LOG_PATH", &log_path)
        .output()
        .expect("failed to spawn child test");
    assert!(
        !output.status.success(),
        "unhandled operation should terminate process"
    );
    let merged = fs::read_to_string(&log_path).unwrap_or_else(|_| {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        format!("{stderr}{stdout}")
    });
    assert!(
        merged.contains("effects.handler.unhandled_operation"),
        "expected unhandled_operation diagnostic/audit in output"
    );
}

#[test]
fn unhandled_operation_subprocess() {
    spawn_crash_child("unhandled_operation_child");
}

#[test]
fn unhandled_operation_child() {
    if std::env::var("REML_UNHANDLED_CHILD").ok().as_deref() != Some("1") {
        return;
    }
    let effect = CString::new("Test::unhandled").expect("effect string");
    unsafe {
        let _ = reml_perform1(effect.as_ptr(), std::ptr::null_mut());
    }
    panic!("expected abort on unhandled operation");
}
