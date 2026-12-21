use std::path::PathBuf;
use std::process::Command;

fn ffi_test_library_path() -> String {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let fixture = std::env::var_os("REML_FFI_TEST_LIBRARY")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            // Windows では CMake が非 ASCII パスの確認を兼ねた名前で出力する。
            let name = if cfg!(windows) {
                "reml_ffi_寿命"
            } else {
                "reml_ffi_test_fixture"
            };
            repository.join("runtime/native/build").join(format!(
                "{}{name}{}",
                std::env::consts::DLL_PREFIX,
                std::env::consts::DLL_SUFFIX
            ))
        });
    assert!(
        fixture.is_file(),
        "missing FFI fixture: {}",
        fixture.display()
    );
    fixture
        .to_str()
        .expect("UTF-8 FFI fixture path")
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}

#[test]
fn interop_safe_calls_reach_native_aot_and_wasm_fails_closed() {
    let fixture_path = ffi_test_library_path();
    let temp = tempfile::tempdir().expect("interop safe call workspace");
    let source = temp.path().join("interop-safe-calls.reml");
    let source_text = format!(
        r#"module Runtime.Smoke.InteropSafeCalls
use std.interop.c as c_ffi
use std.interop.c.dsl as ffi
use std.interop.ffi as Typed

fn serialized_call(fun: ForeignFunction, args: FfiArgs) -> Result<FfiValue, FfiError> !{{ffi, unsafe}} {{
  c_ffi.call_ffi(fun, args)
}}

fn guarded_call(cap: FfiCapability, fun: ForeignFunction, args: FfiArgs) -> Result<FfiValue, FfiError> !{{ffi, unsafe, security, audit}} {{
  c_ffi.call_with_capability(cap, fun, args)
}}

fn const_pointer_descriptor() -> FfiType {{
  ffi.const_ptr(ffi.double)
}}

fn main() -> Int =
  effect {{ffi, unsafe}} {{
    let safe_opened = c_ffi.bind_library("{fixture_path}")
    match safe_opened with
    | Err(_) -> 1
    | Ok(safe_library) -> {{
        let opened = ffi.bind_library("{fixture_path}")
        match opened with
        | Err(_) -> 2
        | Ok(library) -> {{
            let signature = ffi.fn_sig([ffi.double], ffi.double, false)
            let safe_bound = c_ffi.get_function(safe_library, "reml_ffi_test_sentinel", signature)
            match safe_bound with
            | Err(_) -> 3
            | Ok(_) -> {{
                let bound = library.bind_fn("reml_ffi_test_sentinel", signature)
                match bound with
                | Err(_) -> 4
                | Ok(raw) -> {{
                    let wrapped = ffi.wrap(raw, {{
                      name: "sentinel", null_check: false, ownership_mode: None, error_map: None
                    }})
                    match wrapped with
                    | Err(_) -> 5
                    | Ok(function) -> match Typed.call(function, 5.0) with
                      | Err(_) -> 6
                      | Ok(value) -> if value == 32.0 then 0 else 7
                  }}
              }}
          }}
      }}
  }}
"#
    );
    std::fs::write(&source, source_text).expect("write interop safe call source");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--capability",
            "c-ffi",
            source.to_str().unwrap(),
        ])
        .output()
        .expect("run interop safe calls AOT");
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
            "--capability",
            "c-ffi",
            source.to_str().unwrap(),
        ])
        .output()
        .expect("reject interop safe calls Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported"),
        "{diagnostic}"
    );
}

#[test]
fn typed_ffi_function_remains_callable_after_library_close() {
    let fixture_path = ffi_test_library_path();
    let temp = tempfile::tempdir().expect("型付きFFIの作業領域");
    let source = temp.path().join("interop-close.reml");
    let source_text = format!(
        r#"use std.interop.ffi as Ffi
use std.interop.ffi.LibraryOptions as LibraryOptions
use std.path as Path

fn call_after_close() -> Result<Float, FfiError> !{{ffi, unsafe}} {{
  let library = try Ffi.load(Path.from_string("{fixture_path}"), LibraryOptions.Local)
  let function = try Ffi.symbol(library, "reml_ffi_test_sentinel")
  let _ = try Ffi.close(library)
  Ffi.call(function, 5.0)
}}

fn main() -> Int {{
  match call_after_close() with
  | Ok(value) -> if value == 32.0 then 0 else 1
  | Err(_) -> 2
}}
"#
    );
    std::fs::write(&source, source_text).expect("型付きFFIのソースを書き込む");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(temp.path())
        .args([
            "run",
            "--engine",
            "aot",
            "--profile",
            "debug",
            "--capability",
            "c-ffi",
        ])
        .arg(&source)
        .output()
        .expect("型付きFFIの公開AOTを実行");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn verified_binding_checks_launch_authority_on_both_public_paths() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/reliability/io/ffi_verified_binding.reml");
    let temp = tempfile::tempdir().expect("確認済みFFIの作業領域");
    let cases: &[(&[&str], i32)] = &[
        (&["--capability", "c-ffi"], 42),
        (&[], 43),
        (&["--env", "REML_LAUNCH_CAPABILITIES=c-ffi@stable"], 43),
    ];
    for (options, expected) in cases {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temp.path())
            .args(["run", "--engine", "aot", "--profile", "debug"])
            .args(*options)
            .arg(&fixture)
            .output()
            .expect("確認済みFFIの公開AOTを実行");
        assert_eq!(
            output.status.code(),
            Some(*expected),
            "{options:?} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
