use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static TEMP_SEQUENCE: AtomicUsize = AtomicUsize::new(0);

struct TempPath(PathBuf);

impl TempPath {
    fn new(label: &str, extension: &str) -> Self {
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "reml_backend_cli_{label}_{}_{}.{}",
            std::process::id(),
            sequence,
            extension
        ));
        let _ = fs::remove_file(&path);
        Self(path)
    }

    fn as_path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn run_backend(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml_backend"))
        .args(args)
        .output()
        .expect("reml_backend should run")
}

#[test]
fn mlir_rejects_unsupported_inputs_before_invoking_tools() {
    const FIXTURE: &str = include_str!("fixtures/mir/mlir_checked_integer.json");
    for (field, value, reason) in [
        (
            "is_public",
            serde_json::json!(true),
            "宣言または効果は未対応",
        ),
        (
            "is_async",
            serde_json::json!(true),
            "宣言または効果は未対応",
        ),
        ("return_type", serde_json::json!("f128"), "型 f128 は未対応"),
        (
            "reserved",
            serde_json::json!(["reml_reserved"]),
            "公開関数 reml_reserved",
        ),
        (
            "collision",
            serde_json::json!(["M.value", "M_u002Evalue"]),
            "外部名 @M_u002Evalue が重複",
        ),
        (
            "c_structs",
            serde_json::json!([{
                "name":"Point",
                "fields":[{"name":"x","ty":{"kind":"scalar","scalar":"float64"}}]
            }]),
            "モジュールに未対応の宣言",
        ),
        (
            "vararg",
            serde_json::json!([{
                "abi":"C","calling_convention":"c","name":"format","symbol":"format","varargs":true,
                "params":[{"name":"n","ty":"Int64"}],"return_type":"Int64","span":{"start":0,"end":1}
            }]),
            "可変長引数の外部呼び出しは未対応",
        ),
        (
            "public_unsigned",
            serde_json::json!(true),
            "公開関数 unsigned のシンボルまたは ABI は未対応",
        ),
        (
            "externs",
            serde_json::json!([{
                "abi": "C", "calling_convention": "c",
                "name": "magnitude", "symbol": "abs", "varargs": false,
                "params": [{"name": "value", "ty": "Int16"}],
                "return_type": "Int16", "span": {"start": 0, "end": 1}
            }]),
            "外部関数 magnitude の C ABI は未対応",
        ),
        (
            "target",
            serde_json::Value::Null,
            "macOS arm64 または GNU/Linux x86-64 が必要",
        ),
    ] {
        let mir = TempPath::new("mlir_input", "json");
        let llvm = TempPath::new("mlir_rejected", "ll");
        let mut module: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let targets: &[&str] = if field == "target" {
            &["x86_64-apple-darwin"]
        } else {
            if field == "c_structs" {
                module[field] = value;
            } else if matches!(field, "externs" | "vararg") {
                module["externs"] = value;
            } else if matches!(field, "reserved" | "collision") {
                for (index, name) in value.as_array().unwrap().iter().enumerate() {
                    let function = &mut module["functions"][index + 1];
                    function["is_public"] = serde_json::json!(true);
                    function["return_type"] = serde_json::json!("i64");
                    function["name"] = name.clone();
                }
            } else if field == "public_unsigned" {
                module["functions"][1]["is_public"] = value;
            } else {
                module["functions"][0][field] = value;
            }
            &["arm64-apple-darwin", "x86_64-unknown-linux-gnu"]
        };
        fs::write(mir.as_path(), module.to_string()).unwrap();
        for &target in targets {
            let reason = if field == "vararg" && target == "x86_64-unknown-linux-gnu" {
                "backend.mir.extern.varargs_target_unsupported"
            } else {
                reason
            };
            let output = Command::new(env!("CARGO_BIN_EXE_reml_backend"))
                .args(["--experimental-mlir", "--target", target, "--mir"])
                .arg(mir.as_path())
                .arg("--emit-llvm")
                .arg(llvm.as_path())
                .env("REML_MLIR_OPT", llvm.as_path())
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{stderr}");
            assert!(
                stderr.starts_with("backend.mlir:") && stderr.contains(reason),
                "{field} {target} {stderr}"
            );
            assert!(!llvm.as_path().exists());
        }
    }
}

#[test]
fn mlir_reports_missing_and_incompatible_tools_without_fallback() {
    let mir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mlir_checked_integer.json");
    let llvm = TempPath::new("mlir_missing_tool", "ll");
    // rustc --version は起動に成功し、LLVM 19 とは異なる版を返す。
    for (tool, reason) in [
        (llvm.as_path(), "native.llvm.toolchain.missing"),
        (
            std::path::Path::new("rustc"),
            "native.llvm.toolchain.version_unsupported",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml_backend"))
            .args([
                "--experimental-mlir",
                "--target",
                "arm64-apple-darwin",
                "--mir",
            ])
            .arg(&mir)
            .arg("--emit-llvm")
            .arg(llvm.as_path())
            .env("REML_MLIR_OPT", tool)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        assert!(
            stderr.contains(&format!("{reason} tool=mlir-opt")),
            "{stderr}"
        );
        assert!(!llvm.as_path().exists());
    }
}

fn llvm_tool_has_registered_target(tool: &str, target: &str) -> bool {
    let Ok(output) = Command::new(tool).arg("--version").output() else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    String::from_utf8_lossy(&output.stdout).lines().any(|line| {
        line.split_whitespace()
            .next()
            .is_some_and(|registered| registered == target)
    })
}

fn write_invalid_mir(path: &std::path::Path) {
    fs::write(
        path,
        r#"{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "functions": []
}"#,
    )
    .expect("invalid MIR fixture should be writable");
}

fn write_missing_version_mir(path: &std::path::Path) {
    fs::write(path, r#"{"functions":[]}"#).expect("missing-version MIR fixture should be writable");
}

fn write_valid_mir(path: &std::path::Path) {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = match os {
        "linux" | "macos" | "freebsd" | "openbsd" | "android" | "ios" => "unix",
        "windows" => "windows",
        "wasm" => "wasm",
        _ => "other",
    };
    let fixture = format!(
        r#"{{
  "schema_version": "{}",
  "producer": {{"name": "reml-frontend", "version": "0.0.0"}},
  "target_contract": {{"name": "reml-backend-mir", "version": "0.4"}},
  "module": "cli_valid",
  "run_config": {{
    "extensions": {{
      "target": {{
        "profile_id": "test-native",
        "requested": {{
          "os": "{os}",
          "family": "{family}",
          "arch": "{arch}",
          "features": [],
          "capabilities": [],
          "diagnostics": true
        }}
      }}
    }}
  }},
  "functions": [{{"name": "@cli_main", "return_type": "i64", "body": 0, "exprs": [{{"id": 0, "ty": "i64", "kind": {{"kind": "literal", "value": {{"kind": "int", "value": 0, "raw": "0", "base": "base10"}}}}}}]}}]
}}"#,
        reml_mir::MIR_SCHEMA_VERSION
    );
    fs::write(path, fixture).expect("valid MIR fixture should be writable");
}

fn write_unsupported_version_mir(path: &std::path::Path) {
    fs::write(
        path,
        r#"{"schema_version":"frontend-mir/0.2","functions":[]}"#,
    )
    .expect("unsupported version MIR fixture should be writable");
}

fn write_unsupported_pilot_variant_mir(path: &std::path::Path) {
    fs::write(
        path,
        r#"{"schema_version":"frontend-mir/0.8","functions":[{"name":"pilot","return_type":"i64","body":0,"exprs":[{"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"decimal128","raw":"1.0"}}}]}]}"#,
    )
    .expect("unsupported pilot variant fixture should be writable");
}

fn write_invalid_residual_payload_mir(path: &std::path::Path) {
    fs::write(
        path,
        r#"{"schema_version":"frontend-mir/0.8","functions":[{"name":"payload","return_type":"i64","body":0,"exprs":[{"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"array","elements":[{"kind":"future"}]}}}]}]}"#,
    )
    .expect("invalid residual payload fixture should be writable");
}

fn write_unknown_expr_mir(path: &std::path::Path) {
    fs::write(
        path,
        r#"{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "module": "cli_unknown_expr",
  "functions": [{
    "name": "@cli_main",
    "return_type": "Unknown",
    "exprs": [{"id": 7, "ty": "Unknown", "kind": {"kind": "unknown"}}],
    "body": 7
  }]
}"#,
    )
    .expect("unknown MIR fixture should be writable");
}

#[test]
fn valid_mir_exits_zero_and_writes_ir() {
    let mir = TempPath::new("valid", "json");
    let llvm = TempPath::new("valid", "ll");
    write_valid_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "native".as_ref(),
    ]);

    assert!(
        output.status.success(),
        "valid MIR should succeed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let ir = fs::read_to_string(llvm.as_path()).expect("LLVM IR should be written");
    assert!(ir.contains("ModuleID = \"cli_valid\""));
    assert!(ir.contains("@cli_main"));
}

#[test]
fn zero_length_integer_array_can_be_returned_by_value() {
    let mir = TempPath::new("empty_fixed_array", "json");
    let llvm = TempPath::new("empty_fixed_array", "ll");
    write_valid_mir(mir.as_path());
    let mut module: serde_json::Value =
        serde_json::from_slice(&fs::read(mir.as_path()).unwrap()).unwrap();
    module["functions"][0] = serde_json::json!({
        "name": "@empty",
        "return_type": "[i64;0]",
        "body": 0,
        "exprs": [{
            "id": 0,
            "ty": "[i64;0]",
            "kind": { "kind": "array", "elements": [] }
        }]
    });
    fs::write(mir.as_path(), serde_json::to_vec(&module).unwrap()).unwrap();

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "native".as_ref(),
    ]);
    assert!(
        output.status.success(),
        "zero-length array return should succeed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let ir = fs::read_to_string(llvm.as_path()).unwrap();
    assert!(ir.contains("ret [0 x i64] zeroinitializer"), "{ir}");
}

#[test]
fn wasm32_target_writes_canonical_triple_and_32_bit_data_layout() {
    let mir = TempPath::new("wasm32", "json");
    let llvm = TempPath::new("wasm32", "ll");
    write_valid_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "wasm32-unknown-unknown".as_ref(),
    ]);

    assert!(
        output.status.success(),
        "wasm32 MIR should succeed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let ir = fs::read_to_string(llvm.as_path()).expect("LLVM IR should be written");
    assert!(ir.contains("target triple = \"wasm32-unknown-unknown\""));
    assert!(ir.contains("target datalayout = \"e-m:e-p:32:32"));
}

#[test]
fn wasip2_target_uses_llvm_environment_triple() {
    let mir = TempPath::new("wasip2", "json");
    let llvm = TempPath::new("wasip2", "ll");
    write_valid_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "wasm32-wasip2".as_ref(),
    ]);

    assert!(
        output.status.success(),
        "wasip2 MIR should succeed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let ir = fs::read_to_string(llvm.as_path()).expect("LLVM IR should be written");
    assert!(ir.contains("target triple = \"wasm32-unknown-wasip2\""));
    assert!(ir.contains("target datalayout = \"e-m:e-p:32:32"));
}

#[test]
fn wasm_main_uses_private_reactor_entry_without_native_main_dependencies() {
    let mir = TempPath::new("wasm_reactor", "json");
    let llvm = TempPath::new("wasm_reactor", "ll");
    write_valid_mir(mir.as_path());
    let fixture = fs::read_to_string(mir.as_path())
        .expect("MIR fixture should be readable")
        .replace("@cli_main", "main");
    fs::write(mir.as_path(), fixture).expect("MIR fixture should be writable");

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "wasm32-unknown-unknown".as_ref(),
    ]);

    assert!(
        output.status.success(),
        "wasm reactor MIR should succeed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let ir = fs::read_to_string(llvm.as_path()).expect("LLVM IR should be written");
    assert!(ir.contains("define i32 @reml_core_entry_v1()"));
    assert!(ir.contains("private core reactor entry v1"));
    assert!(!ir.contains("define i32 @main("));
    assert!(!ir.contains("@reml_effect_stack_set_stack_base"));
    assert!(!ir.contains("@reml_std_system_runtime_bootstrap_plugin"));
}

#[test]
fn wasm32_ir_emits_a_linkable_core_module_when_toolchain_is_available() {
    if !llvm_tool_has_registered_target("llc", "wasm32")
        || Command::new("wasm-ld").arg("--version").output().is_err()
    {
        eprintln!(
            "skipping WebAssembly object emission: llc has no wasm32 target or wasm-ld is unavailable"
        );
        return;
    }
    let mir = TempPath::new("wasm32_link", "json");
    let llvm = TempPath::new("wasm32_link", "ll");
    let object = TempPath::new("wasm32_link", "o");
    let module = TempPath::new("wasm32_link", "wasm");
    write_valid_mir(mir.as_path());

    let backend = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "wasm32-unknown-unknown".as_ref(),
    ]);
    assert!(
        backend.status.success(),
        "backend failed: {}",
        String::from_utf8_lossy(&backend.stderr)
    );

    let object_output = Command::new("llc")
        .args(["-mtriple=wasm32-unknown-unknown", "-filetype=obj"])
        .arg(llvm.as_path())
        .arg("-o")
        .arg(object.as_path())
        .output()
        .expect("llc should run");
    assert!(
        object_output.status.success(),
        "llc failed: {}",
        String::from_utf8_lossy(&object_output.stderr)
    );

    let link_output = Command::new("wasm-ld")
        .args(["--no-entry", "--export=cli_main"])
        .arg(object.as_path())
        .arg("-o")
        .arg(module.as_path())
        .output()
        .expect("wasm-ld should run");
    assert!(
        link_output.status.success(),
        "wasm-ld failed: {}",
        String::from_utf8_lossy(&link_output.stderr)
    );
    let bytes = fs::read(module.as_path()).expect("Core module should be written");
    assert!(bytes.starts_with(b"\0asm"));
}

#[test]
fn verification_failure_exits_one_without_writing_ir() {
    let mir = TempPath::new("invalid", "json");
    let llvm = TempPath::new("invalid", "ll");
    write_invalid_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(!llvm.as_path().exists(), "failure IR must not be published");
    assert!(String::from_utf8_lossy(&output.stderr).contains("backend verification failed"));
}

#[test]
fn emit_on_error_writes_debug_ir_but_still_exits_one() {
    let mir = TempPath::new("debug", "json");
    let llvm = TempPath::new("debug", "ll");
    write_invalid_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--emit-on-error".as_ref(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    let ir = fs::read_to_string(llvm.as_path()).expect("debug IR should be written");
    assert!(ir.contains("ModuleID = \"reml_module\""));
    assert!(ir.contains("reml.backend.publishable = false"));
}

#[test]
fn unknown_expr_exits_one_without_publishing_ir() {
    let mir = TempPath::new("unknown", "json");
    let llvm = TempPath::new("unknown", "ll");
    write_unknown_expr_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        !llvm.as_path().exists(),
        "unknown expression IR must not be published"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("backend.lowering.unknown_expr"), "{stderr}");
}

#[test]
fn unknown_expr_emit_on_error_contains_failure_marker() {
    let mir = TempPath::new("unknown_debug", "json");
    let llvm = TempPath::new("unknown_debug", "ll");
    write_unknown_expr_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--emit-on-error".as_ref(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    let ir = fs::read_to_string(llvm.as_path()).expect("debug IR should be written");
    assert!(ir.contains("reml.backend.publishable = false"));
    assert!(ir.contains("backend.lowering.unknown_expr"));
}

#[test]
fn missing_mir_argument_exits_two() {
    let output = run_backend(&[]);

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--mir を指定してください"));
}

#[test]
fn unsupported_schema_version_exits_two_without_writing_ir() {
    let mir = TempPath::new("unsupported_schema", "json");
    let llvm = TempPath::new("unsupported_schema", "ll");
    write_unsupported_version_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(!llvm.as_path().exists());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("backend.mir.schema_version.unsupported"),
        "{stderr}"
    );
}

#[test]
fn missing_schema_version_exits_two_without_writing_ir() {
    let mir = TempPath::new("missing_schema", "json");
    let llvm = TempPath::new("missing_schema", "ll");
    write_missing_version_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(!llvm.as_path().exists());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("backend.mir.schema_version.invalid"),
        "{stderr}"
    );
}

#[test]
fn unsupported_pilot_variant_exits_two_without_writing_ir() {
    let mir = TempPath::new("unsupported_pilot_variant", "json");
    let llvm = TempPath::new("unsupported_pilot_variant", "ll");
    write_unsupported_pilot_variant_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(!llvm.as_path().exists());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("backend.mir.subset.unsupported"),
        "{stderr}"
    );
}

#[test]
fn invalid_residual_payload_exits_two_without_writing_ir() {
    let mir = TempPath::new("invalid_residual_payload", "json");
    let llvm = TempPath::new("invalid_residual_payload", "ll");
    write_invalid_residual_payload_mir(mir.as_path());

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(!llvm.as_path().exists());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("backend.mir.literal.invalid"), "{stderr}");
}

#[test]
fn invalid_function_envelopes_exit_two_without_writing_ir() {
    let base_function = serde_json::json!({
        "name": "pilot",
        "return_type": "i64",
        "body": 0,
        "exprs": [{
            "id": 0,
            "ty": "i64",
            "kind": {"kind": "literal", "value": {"kind": "int", "value": 0, "raw": "0", "base": "base10"}}
        }],
        "params": [{"name": "value", "span": {"start": 0, "end": 1}, "ty": "i64"}]
    });
    let cases = [
        (
            "calling_conv",
            "backend.mir.function.calling_conv.unsupported",
            serde_json::json!({"calling_conv": "ccc"}),
        ),
        (
            "return_alias",
            "backend.mir.function.return_alias.unsupported",
            serde_json::json!({"return": "i64"}),
        ),
        (
            "return_type",
            "backend.mir.function.return_type.missing",
            serde_json::json!({"remove": "return_type"}),
        ),
        (
            "body",
            "backend.mir.function.body.missing",
            serde_json::json!({"remove": "body"}),
        ),
        (
            "exprs",
            "backend.mir.function.exprs.missing",
            serde_json::json!({"remove": "exprs"}),
        ),
        (
            "body_unresolved",
            "backend.mir.function.body.unresolved",
            serde_json::json!({"body": 9}),
        ),
        (
            "expr_duplicate",
            "backend.mir.function.expr_id.duplicate",
            serde_json::json!({"duplicate_expr": true}),
        ),
        (
            "parameter_bare",
            "backend.mir.parameter.bare.unsupported",
            serde_json::json!({"params": ["i64"]}),
        ),
        (
            "parameter_name",
            "backend.mir.parameter.name.missing",
            serde_json::json!({"params": [{"span": {"start": 0, "end": 1}, "ty": "i64"}]}),
        ),
        (
            "parameter_span",
            "backend.mir.parameter.span.missing",
            serde_json::json!({"params": [{"name": "value", "ty": "i64"}]}),
        ),
        (
            "parameter_type",
            "backend.mir.parameter.type.missing",
            serde_json::json!({"params": [{"name": "value", "span": {"start": 0, "end": 1}}]}),
        ),
    ];

    for (label, expected_code, mutation) in cases {
        let mut function = base_function.clone();
        let function_object = function.as_object_mut().expect("function object");
        let mutation_object = mutation.as_object().expect("mutation object");
        if let Some(field) = mutation_object
            .get("remove")
            .and_then(serde_json::Value::as_str)
        {
            function_object.remove(field);
        } else if mutation_object.get("duplicate_expr").is_some() {
            function_object.insert(
                "exprs".to_string(),
                serde_json::json!([
                    {"id": 0, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 0, "raw": "0", "base": "base10"}}},
                    {"id": 0, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}}
                ]),
            );
        } else {
            function_object.extend(mutation_object.clone());
        }
        let mir = TempPath::new(label, "json");
        let llvm = TempPath::new(label, "ll");
        let payload = serde_json::json!({
            "schema_version": "frontend-mir/0.8",
            "functions": [function]
        });
        fs::write(
            mir.as_path(),
            serde_json::to_vec(&payload).expect("payload should serialize"),
        )
        .expect("invalid envelope fixture should be writable");

        let output = run_backend(&[
            "--mir".as_ref(),
            mir.as_path().as_os_str(),
            "--emit-llvm".as_ref(),
            llvm.as_path().as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(2), "case={label}");
        assert!(!llvm.as_path().exists(), "case={label}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(expected_code),
            "case={label} stderr={stderr}"
        );
    }
}

#[test]
fn invalid_pattern_envelopes_exit_two_without_writing_ir() {
    let base_match = serde_json::json!({
        "schema_version": "frontend-mir/0.8",
        "functions": [{
            "name": "main", "return_type": "i64", "body": 2,
            "exprs": [
                {"id": 0, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 0, "raw": "0", "base": "base10"}}},
                {"id": 1, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}},
                {"id": 2, "ty": "i64", "kind": {"kind": "match", "target": 0,
                    "arms": [{"pattern": {"span": {"start": 0, "end": 1}, "kind": {"kind": "wildcard"}}, "body": 1}],
                    "lowering": {"owner": "main", "span": {"start": 0, "end": 1}, "target_type": "i64", "arm_count": 1,
                        "arms": [{"pattern": {"label": "_"}, "has_guard": false}]}}
                }
            ]
        }],
        "active_patterns": []
    });
    let mut unknown_pattern = base_match.clone();
    *unknown_pattern
        .pointer_mut("/functions/0/exprs/2/kind/arms/0/pattern/kind/kind")
        .unwrap() = serde_json::json!("future");
    let mut lowering_mismatch = base_match;
    *lowering_mismatch
        .pointer_mut("/functions/0/exprs/2/kind/lowering/arm_count")
        .unwrap() = serde_json::json!(2);
    let active_invariant = serde_json::json!({
        "schema_version": "frontend-mir/0.8", "functions": [],
        "active_patterns": [{"name": "A", "span": {"start": 0, "end": 1}, "kind": {"kind": "partial"},
            "return_carrier": {"carrier": "option_like"}, "has_miss_path": false, "params": [], "body": 0,
            "exprs": [{"id": 0, "ty": "()", "kind": {"kind": "literal", "value": {"kind": "unit"}}}], "dict_ref_ids": []}]
    });
    for (label, payload, code) in [
        (
            "unknown_pattern",
            unknown_pattern,
            "backend.mir.pattern.kind.unsupported",
        ),
        (
            "lowering_mismatch",
            lowering_mismatch,
            "backend.mir.match.lowering.inconsistent",
        ),
        (
            "active_invariant",
            active_invariant,
            "backend.mir.active_pattern.invariant.invalid",
        ),
    ] {
        let mir = TempPath::new(label, "json");
        let llvm = TempPath::new(label, "ll");
        fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
        let output = run_backend(&[
            "--mir".as_ref(),
            mir.as_path().as_os_str(),
            "--emit-llvm".as_ref(),
            llvm.as_path().as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(2), "case={label}");
        assert!(!llvm.as_path().exists(), "case={label}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(code), "case={label} stderr={stderr}");
    }
}

#[test]
fn invalid_effect_handler_envelopes_exit_two_without_writing_ir() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-effect-handler-canonical.json");
    let base: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).expect("effect fixture")).unwrap();

    let mut direct_effect = base.clone();
    *direct_effect
        .pointer_mut("/functions/0/exprs/1/kind/call/effect")
        .unwrap() = serde_json::json!("Counter::next");

    let mut missing_entries = base.clone();
    missing_entries
        .pointer_mut("/functions/0/exprs/6/kind/handler")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("entries");

    let mut missing_parameter_type = base.clone();
    missing_parameter_type
        .pointer_mut("/functions/0/exprs/6/kind/handler/entries/0/params/0")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("ty");

    let mut orphan_resume = base.clone();
    *orphan_resume.pointer_mut("/functions/0/body").unwrap() = serde_json::json!(3);
    *orphan_resume
        .pointer_mut("/functions/0/exprs/6/kind/handler/entries/0/body")
        .unwrap() = serde_json::json!(2);

    for (label, payload, code) in [
        (
            "direct_effect",
            direct_effect,
            "backend.mir.effect.identifier.invalid",
        ),
        (
            "missing_entries",
            missing_entries,
            "backend.mir.handler.entries.missing",
        ),
        (
            "missing_parameter_type",
            missing_parameter_type,
            "backend.mir.handler.parameter.invalid",
        ),
        (
            "orphan_resume",
            orphan_resume,
            "backend.mir.resume.owner.missing",
        ),
    ] {
        let mir = TempPath::new(label, "json");
        let llvm = TempPath::new(label, "ll");
        fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
        let output = run_backend(&[
            "--mir".as_ref(),
            mir.as_path().as_os_str(),
            "--emit-llvm".as_ref(),
            llvm.as_path().as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(2), "case={label}");
        assert!(!llvm.as_path().exists(), "case={label}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(code), "case={label} stderr={stderr}");
    }
}

#[test]
fn invalid_extern_native_envelopes_exit_two_without_writing_ir() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let base: serde_json::Value = serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();

    let mut bad_abi = base.clone();
    *bad_abi.pointer_mut("/externs/0/abi").unwrap() = serde_json::json!("Rust");
    let mut missing_symbol = base.clone();
    missing_symbol
        .pointer_mut("/externs/0")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("symbol");
    let mut legacy_ffi = base.clone();
    legacy_ffi
        .pointer_mut("/functions/0")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert("ffi_calls".into(), serde_json::json!([]));
    let mut bad_option = base.clone();
    *bad_option
        .pointer_mut("/functions/0/exprs/2/kind/options/0")
        .unwrap() = serde_json::json!("future");
    let mut unresolved_input = base.clone();
    *unresolved_input
        .pointer_mut("/functions/0/exprs/2/kind/inputs/0/expr")
        .unwrap() = serde_json::json!(99);
    let mut missing_asm_operand_type = base.clone();
    missing_asm_operand_type
        .pointer_mut("/functions/0/exprs/2/kind/inputs/0")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("operand_type");
    let mut missing_llvm_result_abi = base.clone();
    missing_llvm_result_abi
        .pointer_mut("/functions/0/exprs/3/kind")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("result_abi");
    let mut bad_placeholder = base.clone();
    *bad_placeholder
        .pointer_mut("/functions/0/exprs/3/kind/template")
        .unwrap() = serde_json::json!("%0 = add i64 $1, 1");
    let mut missing_result = base;
    *missing_result
        .pointer_mut("/functions/0/exprs/3/kind/template")
        .unwrap() = serde_json::json!("add i64 $0, 1");

    for (label, payload, code) in [
        ("extern_abi", bad_abi, "backend.mir.extern.abi.unsupported"),
        (
            "extern_symbol",
            missing_symbol,
            "backend.mir.extern.symbol.missing",
        ),
        (
            "legacy_ffi",
            legacy_ffi,
            "backend.mir.ffi_calls.legacy_unsupported",
        ),
        (
            "asm_option",
            bad_option,
            "backend.mir.inline_asm.option.unsupported",
        ),
        (
            "asm_input",
            unresolved_input,
            "backend.mir.native.reference.unresolved",
        ),
        (
            "asm_operand_type",
            missing_asm_operand_type,
            "native.inline_asm.typed_contract_missing",
        ),
        (
            "llvm_result_abi",
            missing_llvm_result_abi,
            "native.llvm_ir.typed_contract_missing",
        ),
        (
            "llvm_placeholder",
            bad_placeholder,
            "backend.mir.llvm_ir.placeholder.invalid",
        ),
        (
            "llvm_result",
            missing_result,
            "native.llvm_ir.control_flow_forbidden",
        ),
    ] {
        let mir = TempPath::new(label, "json");
        let llvm = TempPath::new(label, "ll");
        fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
        let output = run_backend(&[
            "--mir".as_ref(),
            mir.as_path().as_os_str(),
            "--emit-llvm".as_ref(),
            llvm.as_path().as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(2), "case={label}");
        assert!(!llvm.as_path().exists(), "case={label}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(code), "case={label} stderr={stderr}");
    }
}

#[test]
fn native_constructs_without_unstable_annotations_fail_closed() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let mir = TempPath::new("native_missing_unstable_annotation", "json");
    let llvm = TempPath::new("native_missing_unstable_annotation", "ll");
    fs::copy(fixture, mir.as_path()).expect("native MIR fixture should be copied");

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--target".as_ref(),
        "x86_64-unknown-linux-gnu".as_ref(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(!llvm.as_path().exists(), "failure IR must not be published");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("native.inline_asm.unstable_annotation_missing"),
        "stderr={stderr}"
    );
    assert!(
        stderr.contains("native.llvm_ir.unstable_annotation_missing"),
        "stderr={stderr}"
    );
}

#[cfg(not(feature = "native-unstable"))]
#[test]
fn matching_annotations_do_not_bypass_disabled_compiler_feature() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(&fixture).unwrap()).unwrap();
    *payload.pointer_mut("/externs").unwrap() = serde_json::json!([]);
    *payload.pointer_mut("/functions/0/attributes").unwrap() =
        serde_json::json!(["unstable:inline_asm", "unstable:llvm_ir"]);
    let mir = TempPath::new("native_feature_disabled", "json");
    let llvm = TempPath::new("native_feature_disabled", "ll");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();

    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--target".as_ref(),
        "x86_64-unknown-linux-gnu".as_ref(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!llvm.as_path().exists());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("native.unstable.disabled"),
        "stderr={stderr}"
    );
    assert!(
        !stderr.contains("unstable_annotation_missing"),
        "stderr={stderr}"
    );
}

#[cfg(feature = "native-unstable")]
#[test]
fn invalid_or_duplicate_unstable_annotations_fail_closed() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    for (label, attributes) in [
        (
            "native_unstable_typo",
            serde_json::json!(["unstable:inline_asn", "unstable:llvm_ir"]),
        ),
        (
            "native_unstable_duplicate",
            serde_json::json!([
                "unstable:inline_asm",
                "unstable:inline_asm",
                "unstable:llvm_ir"
            ]),
        ),
    ] {
        let mut payload: serde_json::Value =
            serde_json::from_slice(&fs::read(&fixture).unwrap()).unwrap();
        *payload.pointer_mut("/externs").unwrap() = serde_json::json!([]);
        *payload.pointer_mut("/functions/0/attributes").unwrap() = attributes;
        let mir = TempPath::new(label, "json");
        let llvm = TempPath::new(label, "ll");
        fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();

        let output = run_backend(&[
            "--mir".as_ref(),
            mir.as_path().as_os_str(),
            "--emit-llvm".as_ref(),
            llvm.as_path().as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(1), "case={label}");
        assert!(!llvm.as_path().exists(), "case={label}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("native.unstable.annotation_invalid"),
            "case={label} stderr={stderr}"
        );
    }
}

#[cfg(feature = "native-unstable")]
#[test]
fn annotated_native_constructs_are_emitted_exactly_once() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    *payload.pointer_mut("/externs").unwrap() = serde_json::json!([]);
    *payload.pointer_mut("/functions/0/attributes").unwrap() =
        serde_json::json!(["unstable:inline_asm", "unstable:llvm_ir"]);

    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = match os {
        "linux" | "macos" | "freebsd" | "openbsd" | "android" | "ios" => "unix",
        "windows" => "windows",
        "wasm" => "wasm",
        _ => "other",
    };
    payload["run_config"] = serde_json::json!({
        "extensions": {
            "target": {
                "profile_id": "native-embedding-test",
                "requested": {
                    "os": os,
                    "family": family,
                    "arch": arch,
                    "features": [],
                    "capabilities": [],
                    "diagnostics": true
                }
            }
        }
    });

    let mir = TempPath::new("native_exactly_once", "json");
    let llvm = TempPath::new("native_exactly_once", "ll");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "native".as_ref(),
    ]);

    assert!(
        output.status.success(),
        "annotated native MIR should pass with feature: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let ir = fs::read_to_string(llvm.as_path()).expect("LLVM IR should be written");
    assert_eq!(
        ir.matches("call void asm sideeffect \"nop\"").count(),
        1,
        "one inline asm MIR node must emit one LLVM asm call"
    );
    assert_eq!(
        ir.matches(" = add i64 1, 1").count(),
        1,
        "one llvm_ir MIR node must emit one raw LLVM instruction"
    );
}

#[cfg(feature = "native-unstable")]
#[test]
fn llvm_ir_operand_type_mismatch_fails_before_publication() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    *payload.pointer_mut("/externs").unwrap() = serde_json::json!([]);
    *payload.pointer_mut("/functions/0/attributes").unwrap() =
        serde_json::json!(["unstable:inline_asm", "unstable:llvm_ir"]);
    *payload
        .pointer_mut("/functions/0/exprs/3/kind/template")
        .unwrap() = serde_json::json!("%0 = add i32 $0, 1");
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = if os == "windows" { "windows" } else { "unix" };
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "native-type-mismatch", "requested": {
            "os": os, "family": family, "arch": arch, "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });

    let mir = TempPath::new("native_operand_type_mismatch", "json");
    let llvm = TempPath::new("native_operand_type_mismatch", "ll");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "native".as_ref(),
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(!llvm.as_path().exists(), "failure IR must not be published");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("native.llvm_ir.operand_type_mismatch"),
        "stderr={stderr}"
    );
}

#[cfg(feature = "native-unstable")]
#[test]
fn llvm_ir_pointer_address_space_mismatch_fails_before_publication() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    *payload.pointer_mut("/externs").unwrap() = serde_json::json!([]);
    *payload.pointer_mut("/functions/0/attributes").unwrap() =
        serde_json::json!(["unstable:inline_asm", "unstable:llvm_ir"]);
    *payload
        .pointer_mut("/functions/0/exprs/3/kind/template")
        .unwrap() = serde_json::json!("%0 = ptrtoint ptr addrspace(3) $0 to i64");
    *payload
        .pointer_mut("/functions/0/exprs/3/kind/input_types/0")
        .unwrap() = serde_json::json!({
        "kind": "pointer", "address_space": 0, "mutability": "const"
    });
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = if os == "windows" { "windows" } else { "unix" };
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "native-address-space-mismatch", "requested": {
            "os": os, "family": family, "arch": arch, "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });

    let mir = TempPath::new("native_address_space_mismatch", "json");
    let llvm = TempPath::new("native_address_space_mismatch", "ll");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "native".as_ref(),
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(!llvm.as_path().exists(), "failure IR must not be published");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("native.llvm_ir.operand_type_mismatch"),
        "stderr={stderr}"
    );
}

#[cfg(feature = "native-unstable")]
#[test]
fn llvm_ir_pointer_result_address_space_mismatch_fails_before_publication() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    *payload.pointer_mut("/externs").unwrap() = serde_json::json!([]);
    *payload.pointer_mut("/functions/0/attributes").unwrap() =
        serde_json::json!(["unstable:inline_asm", "unstable:llvm_ir"]);
    *payload
        .pointer_mut("/functions/0/exprs/3/kind/template")
        .unwrap() = serde_json::json!("%0 = inttoptr i64 $0 to ptr addrspace(3)");
    *payload
        .pointer_mut("/functions/0/exprs/3/kind/result_abi")
        .unwrap() = serde_json::json!({
        "kind": "pointer", "address_space": 0, "mutability": "const"
    });
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = if os == "windows" { "windows" } else { "unix" };
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "native-result-address-space-mismatch", "requested": {
            "os": os, "family": family, "arch": arch, "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });

    let mir = TempPath::new("native_result_address_space_mismatch", "json");
    let llvm = TempPath::new("native_result_address_space_mismatch", "ll");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "native".as_ref(),
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(!llvm.as_path().exists(), "failure IR must not be published");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("native.llvm_ir.result_type_mismatch"),
        "stderr={stderr}"
    );
}

#[cfg(feature = "native-unstable")]
#[test]
fn llvm_verifier_failure_blocks_publication() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    *payload.pointer_mut("/externs").unwrap() = serde_json::json!([]);
    *payload.pointer_mut("/functions/0/attributes").unwrap() =
        serde_json::json!(["unstable:inline_asm", "unstable:llvm_ir"]);
    *payload
        .pointer_mut("/functions/0/exprs/3/kind/template")
        .unwrap() = serde_json::json!("%0 = add i64 $0");
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = if os == "windows" { "windows" } else { "unix" };
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "native-llvm-verifier-failure", "requested": {
            "os": os, "family": family, "arch": arch, "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });
    let mir = TempPath::new("native_llvm_verifier_failure", "json");
    let llvm = TempPath::new("native_llvm_verifier_failure", "ll");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "native".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        !llvm.as_path().exists(),
        "invalid module must not be published"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("native.llvm.verification_failed")
            && stderr.contains("stage=pre_opt_verify")
            && stderr.contains("llvm_ir expr#3 span=49:75"),
        "stderr={stderr}"
    );
}

#[cfg(feature = "native-unstable")]
#[test]
fn missing_native_typed_contract_fails_closed() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    *payload.pointer_mut("/externs").unwrap() = serde_json::json!([]);
    *payload.pointer_mut("/functions/0/attributes").unwrap() =
        serde_json::json!(["unstable:inline_asm", "unstable:llvm_ir"]);
    payload
        .pointer_mut("/functions/0/exprs/2/kind/inputs/0")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("operand_type");
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = if os == "windows" { "windows" } else { "unix" };
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "native-contract-missing", "requested": {
            "os": os, "family": family, "arch": arch, "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });

    let mir = TempPath::new("native_typed_contract_missing", "json");
    let llvm = TempPath::new("native_typed_contract_missing", "ll");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "native".as_ref(),
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(!llvm.as_path().exists(), "failure IR must not be published");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("native.inline_asm.typed_contract_missing"),
        "stderr={stderr}"
    );
}

#[cfg(feature = "native-unstable")]
#[test]
fn inline_asm_output_writeback_contract_fails_closed() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let base: serde_json::Value = serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    for (label, writeback, expected) in [
        (
            "writeback_missing",
            None,
            "native.inline_asm.typed_contract_missing",
        ),
        (
            "writeback_mismatch",
            Some("pointer"),
            "native.inline_asm.writeback_mismatch",
        ),
    ] {
        let mut payload = base.clone();
        *payload.pointer_mut("/functions/0/exprs/0/kind").unwrap() = serde_json::json!({
            "kind":"identifier","ident":{"name":"output","span":{"start":20,"end":21}}
        });
        let mut output = serde_json::json!({
            "constraint": "=r",
            "target": 0,
            "operand_type": {"kind": "integer", "bits": 64, "signedness": "signed"}
        });
        if let Some(writeback) = writeback {
            output["writeback"] = serde_json::json!(writeback);
        }
        *payload
            .pointer_mut("/functions/0/exprs/2/kind/outputs")
            .unwrap() = serde_json::json!([output]);
        let mir = TempPath::new(label, "json");
        let llvm = TempPath::new(label, "ll");
        fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();

        let result = run_backend(&[
            "--mir".as_ref(),
            mir.as_path().as_os_str(),
            "--emit-llvm".as_ref(),
            llvm.as_path().as_os_str(),
        ]);
        assert_eq!(result.status.code(), Some(2), "case={label}");
        assert!(!llvm.as_path().exists(), "case={label}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(stderr.contains(expected), "case={label} stderr={stderr}");
    }
}

#[cfg(feature = "native-unstable")]
#[test]
fn inline_asm_scalar_output_uses_typed_writeback_alignment() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-inline-asm-scalar-output.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = if os == "windows" { "windows" } else { "unix" };
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "native-output-writeback", "requested": {
            "os": os, "family": family, "arch": arch, "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });
    let mir = TempPath::new("native_output_writeback", "json");
    let llvm = TempPath::new("native_output_writeback", "ll");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();

    let result = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "native".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&result.stderr)
    );
    let ir = fs::read_to_string(llvm.as_path()).expect("LLVM IR should be published");
    assert_eq!(
        ir.matches("call i64 asm sideeffect \"nop\", \"=r\"()")
            .count(),
        1
    );
    assert!(ir.contains("store i64 %asm"), "ir={ir}");
    assert!(ir.contains("align 8"), "ir={ir}");
}

#[cfg(feature = "native-unstable")]
#[test]
fn inline_asm_multiple_outputs_preserve_order_and_emit_once() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-inline-asm-scalar-output.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    let exprs = payload
        .pointer_mut("/functions/0/exprs")
        .and_then(serde_json::Value::as_array_mut)
        .unwrap();
    exprs.push(serde_json::json!({
        "id": 7, "span": {"start": 180, "end": 181}, "ty": "i64", "dict_ref_ids": [],
        "kind": {"kind": "literal", "value": {"kind": "int", "value": 0, "raw": "0", "base": "base10"}}
    }));
    exprs.push(serde_json::json!({
        "id": 8, "span": {"start": 230, "end": 236}, "ty": "i64", "dict_ref_ids": [],
        "kind": {"kind": "identifier", "ident": {"name": "second", "span": {"start": 230, "end": 236}}}
    }));
    payload
        .pointer_mut("/functions/0/exprs/4/kind/statements")
        .and_then(serde_json::Value::as_array_mut)
        .unwrap()
        .insert(
            1,
            serde_json::json!({
                "span": {"start": 170, "end": 181},
                "kind": {"kind": "let", "pattern": {"span": {"start": 170, "end": 176}, "kind": {"kind": "var", "name": "second"}}, "value": 7, "mutable": true}
            }),
        );
    payload
        .pointer_mut("/functions/0/exprs/2/kind/outputs")
        .and_then(serde_json::Value::as_array_mut)
        .unwrap()
        .push(serde_json::json!({
            "constraint": "=r", "target": 8,
            "operand_type": {"kind": "integer", "bits": 64, "signedness": "signed"},
            "writeback": "scalar"
        }));
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = if os == "windows" { "windows" } else { "unix" };
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "native-output-tuple", "requested": {
            "os": os, "family": family, "arch": arch, "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });
    let mir = TempPath::new("native_output_tuple", "json");
    let llvm = TempPath::new("native_output_tuple", "ll");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();

    let result = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "native".as_ref(),
    ]);
    assert!(
        result.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&result.stderr)
    );
    let ir = fs::read_to_string(llvm.as_path()).expect("LLVM IR should be published");
    assert_eq!(
        ir.matches("call {i64, i64} asm sideeffect \"nop\", \"=r,=r\"()")
            .count(),
        1,
        "ir={ir}"
    );
    assert_eq!(ir.matches("extractvalue {i64, i64}").count(), 2, "ir={ir}");
    assert!(ir.contains(", 0"), "first output index missing: {ir}");
    assert!(ir.contains(", 1"), "second output index missing: {ir}");
    assert!(ir.matches("align 8").count() >= 2, "ir={ir}");
}

#[cfg(feature = "native-unstable")]
#[test]
fn native_branches_are_emitted_once_at_each_optimization_level() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-inline-asm-scalar-output.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    let function = payload
        .pointer_mut("/functions/0")
        .and_then(serde_json::Value::as_object_mut)
        .unwrap();
    function.insert("name".into(), serde_json::json!("native_branch_once"));
    function.insert("return_type".into(), serde_json::json!("()"));
    function.insert("body".into(), serde_json::json!(5));
    function.insert(
        "exprs".into(),
        serde_json::json!([
            {"id":0,"span":{"start":0,"end":4},"ty":"Bool","dict_ref_ids":[],"kind":{"kind":"literal","value":{"kind":"bool","value":true}}},
            {"id":1,"span":{"start":5,"end":15},"ty":"()","dict_ref_ids":[],"kind":{"kind":"inline_asm","template":"nop","outputs":[],"inputs":[],"clobbers":[],"options":["volatile"]}},
            {"id":2,"span":{"start":16,"end":26},"ty":"()","dict_ref_ids":[],"kind":{"kind":"inline_asm","template":"nop","outputs":[],"inputs":[],"clobbers":[],"options":["volatile"]}},
            {"id":3,"span":{"start":0,"end":26},"ty":"()","dict_ref_ids":[],"kind":{"kind":"if_else","condition":0,"then_branch":1,"else_branch":2}},
            {"id":4,"span":{"start":0,"end":26},"ty":"()","dict_ref_ids":[],"kind":{"kind":"unsafe","body":3}},
            {"id":5,"span":{"start":0,"end":26},"ty":"()","dict_ref_ids":[],"kind":{"kind":"block","tail":4}}
        ]),
    );
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let family = if os == "windows" { "windows" } else { "unix" };
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "native-branch-once", "requested": {
            "os": os, "family": family, "arch": arch, "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });

    for level in ["0", "1", "2", "3", "s"] {
        let mir = TempPath::new(&format!("native_branch_o{level}"), "json");
        let llvm = TempPath::new(&format!("native_branch_o{level}"), "ll");
        fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
        let result = run_backend(&[
            "--mir".as_ref(),
            mir.as_path().as_os_str(),
            "--emit-llvm".as_ref(),
            llvm.as_path().as_os_str(),
            "--target".as_ref(),
            "native".as_ref(),
            "--opt-level".as_ref(),
            level.as_ref(),
        ]);
        assert!(
            result.status.success(),
            "level={level} stderr={}",
            String::from_utf8_lossy(&result.stderr)
        );
        let ir = fs::read_to_string(llvm.as_path()).expect("LLVM IR should be published");
        assert_eq!(
            ir.matches("call void asm sideeffect \"nop\"").count(),
            2,
            "each of two branch expressions must emit once at level={level}: {ir}"
        );
    }
}

#[cfg(feature = "native-unstable")]
#[test]
fn x86_constraint_is_rejected_for_aarch64_before_publication() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    *payload.pointer_mut("/externs").unwrap() = serde_json::json!([]);
    *payload.pointer_mut("/functions/0/attributes").unwrap() =
        serde_json::json!(["unstable:inline_asm", "unstable:llvm_ir"]);
    *payload
        .pointer_mut("/functions/0/exprs/2/kind/inputs/0/constraint")
        .unwrap() = serde_json::json!("a");
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "aarch64-validation", "requested": {
            "os": "macos", "family": "unix", "arch": "aarch64", "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });

    let mir = TempPath::new("aarch64_x86_constraint", "json");
    let llvm = TempPath::new("aarch64_x86_constraint", "ll");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
    let output = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "aarch64-apple-darwin".as_ref(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(!llvm.as_path().exists(), "failure IR must not be published");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("native.inline_asm.invalid_constraint"),
        "stderr={stderr}"
    );
}

#[cfg(feature = "native-unstable")]
#[test]
fn inline_asm_register_conflicts_fail_before_publication() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let base: serde_json::Value = serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    for (label, constraint, clobbers, expected) in [
        (
            "explicit_clobber_conflict",
            "{ax}",
            serde_json::json!(["rax"]),
            "native.inline_asm.register_conflict",
        ),
        (
            "reserved_stack_pointer",
            "{rsp}",
            serde_json::json!([]),
            "native.inline_asm.reserved_register",
        ),
    ] {
        let mut payload = base.clone();
        *payload.pointer_mut("/externs").unwrap() = serde_json::json!([]);
        *payload.pointer_mut("/functions/0/attributes").unwrap() =
            serde_json::json!(["unstable:inline_asm", "unstable:llvm_ir"]);
        *payload
            .pointer_mut("/functions/0/exprs/2/kind/inputs/0/constraint")
            .unwrap() = serde_json::json!(constraint);
        *payload
            .pointer_mut("/functions/0/exprs/2/kind/clobbers")
            .unwrap() = clobbers;
        payload["run_config"] = serde_json::json!({
            "extensions": {"target": {"profile_id": label, "requested": {
                "os": "linux", "family": "unix", "arch": "x86_64", "features": [],
                "capabilities": [], "diagnostics": true
            }}}
        });
        let mir = TempPath::new(label, "json");
        let llvm = TempPath::new(label, "ll");
        fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
        let result = run_backend(&[
            "--mir".as_ref(),
            mir.as_path().as_os_str(),
            "--emit-llvm".as_ref(),
            llvm.as_path().as_os_str(),
            "--target".as_ref(),
            "x86_64-unknown-linux-gnu".as_ref(),
        ]);
        assert_eq!(result.status.code(), Some(1), "case={label}");
        assert!(!llvm.as_path().exists(), "case={label}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(stderr.contains(expected), "case={label} stderr={stderr}");
    }
}

#[cfg(all(
    feature = "native-unstable",
    target_os = "macos",
    target_arch = "aarch64"
))]
#[test]
fn aarch64_inline_asm_compiles_links_and_runs() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = manifest.join("tests/fixtures/mir/mir-inline-asm-aarch64-e2e.json");
    let harness = manifest.join("tests/fixtures/native/inline_asm_scalar_output_harness.c");
    let llvm = TempPath::new("native_aarch64_e2e", "ll");
    let object = TempPath::new("native_aarch64_e2e", "o");
    let executable = TempPath::new("native_aarch64_e2e", "out");
    let backend = run_backend(&[
        "--mir".as_ref(),
        fixture.as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "aarch64-apple-darwin".as_ref(),
    ]);
    assert!(
        backend.status.success(),
        "backend stderr={}",
        String::from_utf8_lossy(&backend.stderr)
    );

    let compile = Command::new("/usr/bin/clang")
        .args(["-c", "-x", "ir"])
        .arg(llvm.as_path())
        .arg("-o")
        .arg(object.as_path())
        .output()
        .expect("Apple clang should compile LLVM IR");
    assert!(
        compile.status.success(),
        "clang compile stderr={}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let link = Command::new("/usr/bin/clang")
        .arg(object.as_path())
        .arg(harness)
        // Strip standard library wrappers unreachable from the standalone harness entry point.
        .arg("-Wl,-dead_strip")
        .arg("-o")
        .arg(executable.as_path())
        .output()
        .expect("Apple clang should link native fixture");
    assert!(
        link.status.success(),
        "clang link stderr={}",
        String::from_utf8_lossy(&link.stderr)
    );
    let run = Command::new(executable.as_path())
        .output()
        .expect("native fixture should run");
    assert!(
        run.status.success(),
        "native stderr={}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[cfg(all(
    feature = "native-unstable",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[test]
fn x86_64_linux_inline_asm_compiles_links_and_runs() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = manifest.join("tests/fixtures/mir/mir-inline-asm-scalar-output.json");
    let harness = manifest.join("tests/fixtures/native/inline_asm_scalar_output_harness.c");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "native-x86_64-linux-e2e", "requested": {
            "os": "linux", "family": "unix", "arch": "x86_64", "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });
    let mir = TempPath::new("native_x86_64_linux_e2e", "json");
    let llvm = TempPath::new("native_x86_64_linux_e2e", "ll");
    let object = TempPath::new("native_x86_64_linux_e2e", "o");
    let executable = TempPath::new("native_x86_64_linux_e2e", "out");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
    let backend = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "x86_64-unknown-linux-gnu".as_ref(),
    ]);
    assert!(
        backend.status.success(),
        "backend stderr={}",
        String::from_utf8_lossy(&backend.stderr)
    );
    let compile = Command::new("clang")
        .args(["-c", "-x", "ir"])
        .arg(llvm.as_path())
        .arg("-o")
        .arg(object.as_path())
        .output()
        .expect("clang should compile LLVM IR");
    assert!(
        compile.status.success(),
        "clang compile stderr={}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let link = Command::new("clang")
        .arg(object.as_path())
        .arg(harness)
        .arg("-o")
        .arg(executable.as_path())
        .output()
        .expect("clang should link native fixture");
    assert!(
        link.status.success(),
        "clang link stderr={}",
        String::from_utf8_lossy(&link.stderr)
    );
    let run = Command::new(executable.as_path())
        .output()
        .expect("native fixture should run");
    assert!(
        run.status.success(),
        "native stderr={}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[cfg(all(
    feature = "native-unstable",
    target_os = "macos",
    target_arch = "aarch64"
))]
#[test]
fn aarch64_llvm_ir_arithmetic_compiles_links_and_runs() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = manifest.join("tests/fixtures/mir/mir-llvm-ir-arithmetic-aarch64-e2e.json");
    let harness = manifest.join("tests/fixtures/native/llvm_ir_arithmetic_harness.c");
    let llvm = TempPath::new("llvm_ir_aarch64_e2e", "ll");
    let object = TempPath::new("llvm_ir_aarch64_e2e", "o");
    let executable = TempPath::new("llvm_ir_aarch64_e2e", "out");
    let backend = run_backend(&[
        "--mir".as_ref(),
        fixture.as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "aarch64-apple-darwin".as_ref(),
    ]);
    assert!(
        backend.status.success(),
        "backend stderr={}",
        String::from_utf8_lossy(&backend.stderr)
    );
    let compile = Command::new("/usr/bin/clang")
        .args(["-c", "-x", "ir"])
        .arg(llvm.as_path())
        .arg("-o")
        .arg(object.as_path())
        .output()
        .expect("Apple clang should compile LLVM IR fragment module");
    assert!(
        compile.status.success(),
        "clang compile stderr={}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let link = Command::new("/usr/bin/clang")
        .arg(object.as_path())
        .arg(harness)
        // Strip standard library wrappers unreachable from the standalone harness entry point.
        .arg("-Wl,-dead_strip")
        .arg("-o")
        .arg(executable.as_path())
        .output()
        .expect("Apple clang should link LLVM IR fragment fixture");
    assert!(
        link.status.success(),
        "clang link stderr={}",
        String::from_utf8_lossy(&link.stderr)
    );
    let run = Command::new(executable.as_path())
        .output()
        .expect("LLVM IR fragment fixture should run");
    assert!(
        run.status.success(),
        "native stderr={}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[cfg(all(
    feature = "native-unstable",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[test]
fn x86_64_linux_llvm_ir_arithmetic_compiles_links_and_runs() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = manifest.join("tests/fixtures/mir/mir-llvm-ir-arithmetic-aarch64-e2e.json");
    let harness = manifest.join("tests/fixtures/native/llvm_ir_arithmetic_harness.c");
    let mut payload: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
    payload["run_config"] = serde_json::json!({
        "extensions": {"target": {"profile_id": "llvm-ir-x86_64-linux-e2e", "requested": {
            "os": "linux", "family": "unix", "arch": "x86_64", "features": [],
            "capabilities": [], "diagnostics": true
        }}}
    });
    let mir = TempPath::new("llvm_ir_x86_64_linux_e2e", "json");
    let llvm = TempPath::new("llvm_ir_x86_64_linux_e2e", "ll");
    let object = TempPath::new("llvm_ir_x86_64_linux_e2e", "o");
    let executable = TempPath::new("llvm_ir_x86_64_linux_e2e", "out");
    fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
    let backend = run_backend(&[
        "--mir".as_ref(),
        mir.as_path().as_os_str(),
        "--emit-llvm".as_ref(),
        llvm.as_path().as_os_str(),
        "--target".as_ref(),
        "x86_64-unknown-linux-gnu".as_ref(),
    ]);
    assert!(
        backend.status.success(),
        "backend stderr={}",
        String::from_utf8_lossy(&backend.stderr)
    );
    let compile = Command::new("clang")
        .args(["-c", "-x", "ir"])
        .arg(llvm.as_path())
        .arg("-o")
        .arg(object.as_path())
        .output()
        .expect("clang should compile LLVM IR fragment module");
    assert!(
        compile.status.success(),
        "clang compile stderr={}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let link = Command::new("clang")
        .arg(object.as_path())
        .arg(harness)
        .arg("-o")
        .arg(executable.as_path())
        .output()
        .expect("clang should link LLVM IR fragment fixture");
    assert!(
        link.status.success(),
        "clang link stderr={}",
        String::from_utf8_lossy(&link.stderr)
    );
    let run = Command::new(executable.as_path())
        .output()
        .expect("LLVM IR fragment fixture should run");
    assert!(
        run.status.success(),
        "native stderr={}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn invalid_plugin_debug_envelopes_exit_two_without_writing_ir() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-plugin-debug-canonical.json");
    let base: serde_json::Value = serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();

    let mut plugin_schema = base.clone();
    *plugin_schema
        .pointer_mut("/plugin_bootstrap/0/schema_version")
        .unwrap() = serde_json::json!("future");
    let mut plugin_capability = base.clone();
    let duplicate = plugin_capability
        .pointer("/plugin_bootstrap/0/capabilities/0")
        .unwrap()
        .clone();
    plugin_capability
        .pointer_mut("/plugin_bootstrap/0/capabilities")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    let mut debug_schema = base.clone();
    *debug_schema.pointer_mut("/debug/schemaVersion").unwrap() = serde_json::json!("future");
    let mut debug_reference = base.clone();
    *debug_reference
        .pointer_mut("/debug/locations/0/mirId")
        .unwrap() = serde_json::json!(99);
    let mut debug_duplicate = base;
    let duplicate = debug_duplicate
        .pointer("/debug/locations/0")
        .unwrap()
        .clone();
    debug_duplicate
        .pointer_mut("/debug/locations")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(duplicate);

    for (label, payload, code) in [
        (
            "plugin_schema",
            plugin_schema,
            "backend.mir.plugin_bootstrap.schema.invalid",
        ),
        (
            "plugin_capability",
            plugin_capability,
            "backend.mir.plugin_bootstrap.capability.duplicate",
        ),
        (
            "debug_schema",
            debug_schema,
            "backend.mir.debug.schema.invalid",
        ),
        (
            "debug_reference",
            debug_reference,
            "backend.mir.debug.reference.unresolved",
        ),
        (
            "debug_duplicate",
            debug_duplicate,
            "backend.mir.debug.location.duplicate",
        ),
    ] {
        let mir = TempPath::new(label, "json");
        let llvm = TempPath::new(label, "ll");
        fs::write(mir.as_path(), serde_json::to_vec(&payload).unwrap()).unwrap();
        let output = run_backend(&[
            "--mir".as_ref(),
            mir.as_path().as_os_str(),
            "--emit-llvm".as_ref(),
            llvm.as_path().as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(2), "case={label}");
        assert!(!llvm.as_path().exists(), "case={label}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(code), "case={label} stderr={stderr}");
    }
}
