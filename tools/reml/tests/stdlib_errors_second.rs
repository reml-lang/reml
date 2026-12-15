use std::process::Command;

#[test]
fn errors_second_reaches_darwin_aot_and_wasm_fails_closed() {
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

    let temp = tempfile::tempdir().expect("errors second workspace");
    let source = temp.path().join("errors-second.reml");
    std::fs::write(
        &source,
        r#"module Runtime.Smoke.ErrorsSecond
use std.errors.option as ErrorOption
use std.errors.result as ErrorResult

fn main() -> Int {
  let mapped = ErrorOption.map(ErrorOption.some(40), |value| value + 2)
  let present = ErrorOption.ok_or(mapped, || "unexpected")
  match ErrorResult.and_then(present, |value| {
    if value == 42 then ErrorResult.err("done") else ErrorResult.err("bad")
  }) with
  | Ok(_) -> 2
  | Err(message) -> {
      match ErrorOption.ok_or(ErrorOption.none(), || "missing") with
      | Ok(_) -> 3
      | Err(absent) -> if message == "done" && absent == "missing" then 0 else 4
    }
}
"#,
    )
    .expect("write errors second source");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run errors second AOT");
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
        .expect("reject errors second Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
