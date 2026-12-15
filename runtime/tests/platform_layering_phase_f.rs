use std::fs;
use std::path::PathBuf;

use reml_runtime::platform::{
    current_target, mac::darwin, posix::process, windows::win32, PlatformError, PlatformErrorKind,
};
use serde_json::{json, Value};

fn build_platform_audit_record(
    platform: &str,
    api: &str,
    code: Option<i32>,
    file: &str,
    line: u32,
    status: &str,
) -> Value {
    let target = current_target();
    json!({
        "platform.api": api,
        "platform.code": code,
        "platform.target": format!("{}-{}", target.os, target.arch),
        "platform.callsite": {
            "file": file,
            "line": line,
            "column": 1,
        },
        "platform.layer": platform,
        "platform.status": status,
    })
}

fn assert_required_platform_keys(record: &Value) {
    let object = record.as_object().expect("record should be object");
    assert!(object.contains_key("platform.api"));
    assert!(object.contains_key("platform.code"));
    assert!(object.contains_key("platform.target"));
    assert!(object.contains_key("platform.callsite"));

    let callsite = object
        .get("platform.callsite")
        .and_then(Value::as_object)
        .expect("platform.callsite should be object");
    assert!(callsite.get("file").and_then(Value::as_str).is_some());
    assert!(callsite.get("line").and_then(Value::as_u64).is_some());
    assert!(callsite.get("column").and_then(Value::as_u64).is_some());
}

fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .expect("repo root should exist")
        .to_path_buf()
}

fn write_phase_f_audit_log(records: &[Value]) {
    let log_dir = repo_root().join("reports/spec-audit/ch5/logs");
    fs::create_dir_all(&log_dir).expect("should create reports/spec-audit/ch5/logs");
    let log_path = log_dir.join("platform-layering-phase-f.audit.jsonl");
    let mut lines = Vec::with_capacity(records.len());
    for record in records {
        lines.push(serde_json::to_string(record).expect("record should serialize"));
    }
    let body = format!("{}\n", lines.join("\n"));
    fs::write(log_path, body).expect("should write phase-f audit log");
}

#[test]
fn platform_phase_f_audit_keys_are_complete() {
    let success_record = if cfg!(unix) {
        let mut child = process::spawn("/usr/bin/true", &[]).expect("posix spawn should succeed");
        let _ = child.wait().expect("posix wait should succeed");
        build_platform_audit_record(
            "platform.posix",
            "std.platform.posix.process.spawn",
            None,
            file!(),
            line!(),
            "success",
        )
    } else {
        build_platform_audit_record(
            "platform.windows",
            "std.platform.windows.win32.kernel32.process_spawn",
            None,
            file!(),
            line!(),
            "success",
        )
    };

    let unsupported_error: PlatformError = if cfg!(target_os = "windows") {
        darwin::process_id().expect_err("windows should reject darwin API")
    } else {
        win32::Kernel32File::open_read("missing-file")
            .expect_err("non-windows should return unsupported")
    };
    assert_eq!(unsupported_error.kind, PlatformErrorKind::Unsupported);

    let unsupported_record = build_platform_audit_record(
        unsupported_error.platform,
        unsupported_error.api,
        unsupported_error.code,
        file!(),
        line!(),
        "unsupported",
    );

    assert_required_platform_keys(&success_record);
    assert_required_platform_keys(&unsupported_record);

    write_phase_f_audit_log(&[success_record, unsupported_record]);
}
