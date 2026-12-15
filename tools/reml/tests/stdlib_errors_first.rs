use std::process::Command;

#[test]
fn errors_first_reaches_darwin_aot_and_wasm_fails_closed() {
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

    let temp = tempfile::tempdir().expect("errors first workspace");
    let source = temp.path().join("errors-first.reml");
    std::fs::write(
        &source,
        r#"module Runtime.Smoke.ErrorsFirst
use std.errors.availability as Availability
use std.errors.diagnostic as Diag

fn main() -> Int !{runtime, io} {
  let denied = Availability.denied("runtime.async", DenialReason.PolicyDenied)
  let unavailable = Availability.unavailable("missing.p50.capability", UnavailableReason.ProviderMissing)
  let unsupported = Availability.unsupported("runtime.async", "wasm32-wasip2")
  let _ = denied
  let _ = unavailable
  let _ = unsupported
  match Availability.require("runtime.async") with
  | Err(_) -> 2
  | Ok(_) -> {
      let redacted = Diag.redact(Diag.from_error("secret detail"), RedactionPolicy.Strict)
      let combined = Diag.with_cause(redacted, Diag.from_error("root cause"))
      let rendered = Diag.render(combined, DiagnosticStyle.Compact)
      let _ = println(rendered)
      if rendered == "errors.from_str: [redacted]" then 0 else 3
    }
}
"#,
    )
    .expect("write errors first source");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run errors first AOT");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&aot.stdout),
        "errors.from_str: [redacted]\n"
    );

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
        .expect("reject errors first Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
