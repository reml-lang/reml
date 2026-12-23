use std::process::Command;

#[test]
fn diagnostic_builder_reaches_darwin_aot_and_wasm_fails_closed() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("diagnostic builder workspace");
    let source = temp.path().join("errors-diagnostic-builder.reml");
    std::fs::write(
        &source,
        r#"module Runtime.Smoke.ErrorsDiagnosticBuilder
use std.collections.map as Map
use std.errors.diagnostic as Diag
use std.text as Text

fn empty_audit() -> AuditEnvelope = AuditEnvelope {
  audit_id: None,
  change_set: None,
  capability: None,
  metadata: Map.empty_map(),
}

fn main() -> int {
  let uuid = Diag.new_uuid()
  let spare = Diag.builder("scope release")
  let diagnostic =
    Diag.builder("canonical diagnostic")
      .with_code("errors.canonical")
      .add_hint(Diag.hint_text("check input"))
      .attach_audit(empty_audit())
      .finish()
  Diag.emit(diagnostic)
  if Text.byte_len(uuid) == 36 then 0 else 1
}
"#,
    )
    .expect("write diagnostic builder source");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run diagnostic builder AOT");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );
    let stdout = String::from_utf8_lossy(&aot.stdout);
    assert_eq!(stdout.matches("diagnostic.emit").count(), 1, "{stdout}");
    assert!(stdout.contains("message=canonical diagnostic"), "{stdout}");

    let wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            source.to_str().unwrap(),
        ])
        .output()
        .expect("reject diagnostic builder Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
