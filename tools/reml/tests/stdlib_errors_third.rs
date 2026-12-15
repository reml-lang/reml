use std::process::Command;

#[test]
fn errors_third_reaches_darwin_aot_and_wasm_fails_closed() {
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

    let temp = tempfile::tempdir().expect("errors third workspace");
    let source = temp.path().join("errors-third.reml");
    std::fs::write(
        &source,
        r#"module Runtime.Smoke.ErrorsThird
use std.errors.result as ErrorResult

fn success(value: Int) -> Result<Int, Int> { ErrorResult.ok(value) }
fn failure(value: Int) -> Result<Int, Int> { ErrorResult.err(value) }

fn main() -> Int {
  let mapped = ErrorResult.map(success(40), |value| value + 2)
  let skipped_ok = ErrorResult.map(failure(3), |value| panic("map called on Err"))
  let mapped_error = ErrorResult.map_error(failure(2), |error| error + 5)
  let skipped_error = ErrorResult.map_error(success(9), |error| panic("map_error called on Ok"))
  let ok_flag = ErrorResult.is_ok(mapped)
  let err_flag = ErrorResult.is_err(mapped_error)
  let value = ErrorResult.unwrap_or(mapped, 0)
  let fallback = ErrorResult.unwrap_or(mapped_error, 7)
  let skipped_ok_value = ErrorResult.unwrap_or(skipped_ok, 3)
  let skipped_error_value = ErrorResult.unwrap_or(skipped_error, 0)
  if ok_flag && err_flag && value == 42 && fallback == 7 && skipped_ok_value == 3 && skipped_error_value == 9 then 0 else 1
}
"#,
    )
    .expect("write errors third source");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run errors third AOT");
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
        .expect("reject errors third Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
