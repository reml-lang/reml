use std::process::Command;

#[test]
fn errors_guards_and_setters_reach_darwin_aot_and_wasm_fails_closed() {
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

    let temp = tempfile::tempdir().expect("errors guards and setters workspace");
    let source = temp.path().join("errors-guards-and-setters.reml");
    std::fs::write(
        &source,
        r#"module Runtime.Smoke.ErrorsGuardsAndSetters
use std.collections.slot as SlotOps
use std.errors as Errors
use std.errors.diagnostic as Diag
use std.parse.span as Span

fn tick(counter: &write Slot<int>, message: string) -> string {
  counter.value = counter.value + 1
  message
}

fn main() -> int {
  let counter = Slot(0)
  let diagnostic =
    Diag.builder("guard boundary")
      .with_domain(Diag.DiagnosticDomain.Config)
      .with_severity(Diag.Severity.Warning)
      .with_span(Span.empty())
      .finish()
  let _ = diagnostic
  let true_counter = SlotOps.share(counter)
  let false_counter = SlotOps.share(counter)
  let some_counter = SlotOps.share(counter)
  let none_counter = SlotOps.share(counter)
  let true_result = Errors.ensure(true, || tick(true_counter, "unexpected true"))
  let false_result = Errors.ensure(false, || tick(false_counter, "expected false"))
  let some_result = Errors.ensure_not_null(Some(7), || tick(some_counter, "unexpected some"))
  let none_result: Result<int, string> = Errors.ensure_not_null(None, || tick(none_counter, "expected none"))
  let branches = match true_result with | Ok(_) -> 1 | Err(_) -> 0
  let branches = branches + match false_result with | Err(_) -> 1 | Ok(_) -> 0
  let branches = branches + match some_result with | Ok(value) -> value | Err(_) -> 0
  let branches = branches + match none_result with | Err(_) -> 1 | Ok(_) -> 0
  if counter.value == 2 && branches == 10 then 0 else 1
}
"#,
    )
    .expect("write errors guards and setters source");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run errors guards and setters AOT");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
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
        .expect("reject errors guards and setters Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("execution.wasm.frontend_failed")
            || diagnostic.contains("backend.mir.io.buffer_unsupported"),
        "{diagnostic}"
    );
}
