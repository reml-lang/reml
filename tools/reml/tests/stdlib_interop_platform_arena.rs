use std::path::{Path, PathBuf};
use std::process::Command;

fn library_fixture(source: PathBuf, directory: &Path) -> PathBuf {
    if !cfg!(target_os = "windows") {
        return source;
    }

    let text = std::fs::read_to_string(&source).expect("read interop fixture");
    let fixture = directory.join(source.file_name().expect("interop fixture name"));
    std::fs::write(
        &fixture,
        text.replace("/usr/lib/libSystem.B.dylib", "ucrtbase.dll"),
    )
    .expect("write Windows interop fixture");
    fixture
}

#[test]
fn interop_platform_arena_load_close_reach_darwin_aot_and_wasm_fails_closed() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = std::env::var_os("REML_FRONTEND")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            repository
                .join("compiler/frontend/target/debug")
                .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX))
        });
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );
    let source = repository
        .join("tests/examples/runtime_smoke/authoring-interop-platform-arena-aot-smoke.reml");
    let temp = tempfile::tempdir().expect("interop library fixtures workspace");
    let load_close_source = library_fixture(
        repository.join(
            "tests/examples/runtime_smoke/authoring-interop-platform-load-close-aot-smoke.reml",
        ),
        temp.path(),
    );
    let symbol_call_source = library_fixture(
        repository.join(
            "tests/examples/runtime_smoke/authoring-interop-platform-symbol-call-aot-smoke.reml",
        ),
        temp.path(),
    );
    let marshal_unmarshal_source = repository.join(
        "tests/examples/runtime_smoke/authoring-interop-platform-marshal-unmarshal-aot-smoke.reml",
    );
    let resource_borrow_source = repository.join(
        "tests/examples/runtime_smoke/authoring-interop-platform-resource-borrow-aot-smoke.reml",
    );
    let resource_lifecycle_source = repository.join(
        "tests/examples/runtime_smoke/authoring-interop-platform-resource-lifecycle-aot-smoke.reml",
    );

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run high-level interop arena AOT");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );

    let load_close_aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--capability",
            "c-ffi",
            load_close_source.to_str().unwrap(),
        ])
        .output()
        .expect("run high-level interop load/close AOT");
    assert_eq!(
        load_close_aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&load_close_aot.stdout),
        String::from_utf8_lossy(&load_close_aot.stderr)
    );

    let symbol_call_aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--capability",
            "c-ffi",
            symbol_call_source.to_str().unwrap(),
        ])
        .output()
        .expect("run high-level typed symbol/call AOT");
    assert_eq!(
        symbol_call_aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&symbol_call_aot.stdout),
        String::from_utf8_lossy(&symbol_call_aot.stderr)
    );

    let marshal_unmarshal_aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            marshal_unmarshal_source.to_str().unwrap(),
        ])
        .output()
        .expect("run high-level interop marshal/unmarshal AOT");
    assert_eq!(
        marshal_unmarshal_aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&marshal_unmarshal_aot.stdout),
        String::from_utf8_lossy(&marshal_unmarshal_aot.stderr)
    );

    let resource_borrow_aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            resource_borrow_source.to_str().unwrap(),
        ])
        .output()
        .expect("run high-level interop resource borrow AOT");
    assert_eq!(
        resource_borrow_aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&resource_borrow_aot.stdout),
        String::from_utf8_lossy(&resource_borrow_aot.stderr)
    );

    let resource_lifecycle_aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            resource_lifecycle_source.to_str().unwrap(),
        ])
        .output()
        .expect("run high-level interop resource lifecycle AOT");
    assert_eq!(
        resource_lifecycle_aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&resource_lifecycle_aot.stdout),
        String::from_utf8_lossy(&resource_lifecycle_aot.stderr)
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
        .expect("reject high-level interop arena Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );

    let load_close_wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            load_close_source.to_str().unwrap(),
        ])
        .output()
        .expect("reject high-level interop load/close Wasm consumer");
    assert_ne!(load_close_wasm.status.code(), Some(0));
    let load_close_diagnostic = String::from_utf8_lossy(&load_close_wasm.stderr);
    assert!(
        load_close_diagnostic.contains("target.wasm.native_ffi_unsupported")
            || load_close_diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || load_close_diagnostic.contains("execution.wasm.frontend_failed"),
        "{load_close_diagnostic}"
    );

    let symbol_call_wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            symbol_call_source.to_str().unwrap(),
        ])
        .output()
        .expect("reject high-level typed symbol/call Wasm consumer");
    assert_ne!(symbol_call_wasm.status.code(), Some(0));
    let symbol_call_diagnostic = String::from_utf8_lossy(&symbol_call_wasm.stderr);
    assert!(
        symbol_call_diagnostic.contains("target.wasm.native_ffi_unsupported")
            || symbol_call_diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || symbol_call_diagnostic.contains("execution.wasm.frontend_failed"),
        "{symbol_call_diagnostic}"
    );

    let marshal_unmarshal_wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            marshal_unmarshal_source.to_str().unwrap(),
        ])
        .output()
        .expect("reject high-level interop marshal/unmarshal Wasm consumer");
    assert_ne!(marshal_unmarshal_wasm.status.code(), Some(0));
    let marshal_unmarshal_diagnostic = String::from_utf8_lossy(&marshal_unmarshal_wasm.stderr);
    assert!(
        marshal_unmarshal_diagnostic.contains("target.wasm.native_ffi_unsupported")
            || marshal_unmarshal_diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || marshal_unmarshal_diagnostic.contains("execution.wasm.frontend_failed"),
        "{marshal_unmarshal_diagnostic}"
    );

    let resource_borrow_wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            resource_borrow_source.to_str().unwrap(),
        ])
        .output()
        .expect("reject high-level interop resource borrow Wasm consumer");
    assert_ne!(resource_borrow_wasm.status.code(), Some(0));
    let resource_borrow_diagnostic = String::from_utf8_lossy(&resource_borrow_wasm.stderr);
    assert!(
        resource_borrow_diagnostic.contains("target.wasm.native_ffi_unsupported")
            || resource_borrow_diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || resource_borrow_diagnostic.contains("execution.wasm.frontend_failed"),
        "{resource_borrow_diagnostic}"
    );

    let resource_lifecycle_wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            resource_lifecycle_source.to_str().unwrap(),
        ])
        .output()
        .expect("reject high-level interop resource lifecycle Wasm consumer");
    assert_ne!(resource_lifecycle_wasm.status.code(), Some(0));
    let resource_lifecycle_diagnostic = String::from_utf8_lossy(&resource_lifecycle_wasm.stderr);
    assert!(
        resource_lifecycle_diagnostic.contains("target.wasm.native_ffi_unsupported")
            || resource_lifecycle_diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || resource_lifecycle_diagnostic.contains("execution.wasm.frontend_failed"),
        "{resource_lifecycle_diagnostic}"
    );
}
