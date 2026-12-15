use std::process::Command;

#[test]
fn json_stringify_reaches_darwin_aot_and_wasm_fails_closed() {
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

    let temp = tempfile::tempdir().expect("JSON stringify workspace");
    let source = temp.path().join("json-stringify.reml");
    std::fs::write(
        &source,
        r#"module Runtime.Smoke.JsonStringify
use std.encode.json as JsonCodec

fn main() -> Int {
  let none_text = JsonCodec.stringify(None)
  let limits = { max_depth: 32, max_input_bytes: 4096 }
  match JsonCodec.parse("[2,1]", limits) with
  | Err(_) -> 2
  | Ok(value) -> {
      let some_text = JsonCodec.stringify(Some(value))
      let _ = println(none_text)
      let _ = println(some_text)
      if none_text == "null" && some_text == "[2,1]" then 0 else 3
    }
}
"#,
    )
    .expect("write JSON stringify source");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run JSON stringify AOT");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&aot.stdout), "null\n[2,1]\n");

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
        .expect("reject JSON stringify Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
