//! `std.gpu` を公開コマンドの LLVM AOT で動かす。
use std::process::{Command, Output};

const SUBMIT: &str = include_str!("fixtures/graphics/system-metal.reml");

fn run(source: &str, arguments: &[&str]) -> Output {
    let directory = tempfile::tempdir().expect("作業ディレクトリ");
    let program = directory.path().join("gpu.reml");
    std::fs::write(&program, source).expect("試験のプログラム");
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(directory.path())
        .arg("run")
        .args(arguments)
        .arg(&program)
        .output()
        .expect("reml run")
}

fn assert_exit(output: &Output, expected: i32) {
    assert_eq!(
        output.status.code(),
        Some(expected),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn the_gpu_capability_and_target_are_checked_at_run_time() {
    const PROBE: &str = r#"use std.gpu as Gpu
fn main() -> int {
  match Gpu.devices() with
    | Ok(_) -> 0
    | Err(error) -> match error.kind with
      | GpuErrorKind.Denied -> if error.code == "std.gpu.denied" then 43 else 1
      | GpuErrorKind.Unsupported -> if error.code == "std.gpu.unsupported" then 44 else 1
      | _ -> 1
}
"#;
    let supported = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    let (denied, granted) = if supported { (43, 0) } else { (44, 44) };
    assert_exit(&run(PROBE, &["--engine", "aot"]), denied);
    let output = run(PROBE, &["--engine", "aot", "--capability", "gpu"]);
    assert_exit(&output, granted);
}

#[test]
fn wasm_rejects_gpu_operations_by_symbol() {
    let source = "use std.gpu as Gpu\n\
        fn main() -> int { match Gpu.devices() with | Ok(_) -> 0 | Err(_) -> 1 }\n";
    let output = run(
        source,
        &[
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "command",
        ],
    );
    assert_ne!(output.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(
        diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            && diagnostic.contains("reml_std_gpu_devices_v1"),
        "{diagnostic}"
    );
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "MetalデバイスのあるmacOS arm64実機で実行する"]
fn submissions_and_devices_finish_on_metal() {
    let output = run(SUBMIT, &["--engine", "aot", "--capability", "gpu"]);
    assert_exit(&output, 0);
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "MetalデバイスのあるmacOS arm64実機で実行する"]
fn affine_results_match_the_cpu() {
    let source = include_str!("../../../docs/examples/numerics/gpu_affine/main.reml");
    let output = run(source, &["--engine", "aot", "--capability", "gpu"]);
    assert_exit(&output, 0);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        include_str!("../../../docs/examples/numerics/gpu_affine/expected.stdout")
    );
}
