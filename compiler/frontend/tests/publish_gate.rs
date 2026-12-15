use std::fs;
use std::process::Command;

#[test]
fn filtered_type_error_cannot_publish_mir_or_report_success() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let source_path = directory.path().join("invalid.reml");
    let mir_path = directory.path().join("invalid.mir.json");
    fs::write(&source_path, "fn main() = unresolved_value\n").expect("fixture write");

    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .arg("--output")
        .arg("json")
        .arg("--diagnostic-filter")
        .arg("exclude=*")
        .arg("--emit-mir")
        .arg(&mir_path)
        .arg(&source_path)
        .output()
        .expect("frontend execution");

    assert!(
        !output.status.success(),
        "filterでerrorを隠してもCLIは成功終了してはならない: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !mir_path.exists(),
        "filterでerrorを隠してもMIR artifactを公開してはならない"
    );
    let envelope: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("CLI JSON envelope");
    assert_eq!(
        envelope
            .get("diagnostics")
            .and_then(serde_json::Value::as_array)
            .map(Vec::len),
        Some(0),
        "display filter自体はerror診断を出力から除外する"
    );
}
