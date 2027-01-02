//! `std.image` を公開コマンドの LLVM AOT で動かす。
use std::process::{Command, Output};

const DECODE: &str = include_str!("fixtures/image/decode.reml");

fn run(arguments: &[&str]) -> Output {
    let directory = tempfile::tempdir().expect("作業ディレクトリ");
    let program = directory.path().join("image.reml");
    std::fs::write(&program, DECODE).expect("試験のプログラム");
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(directory.path())
        .args(["run", "--engine", "aot"])
        .args(arguments)
        .arg(&program)
        .output()
        .expect("reml run")
}

#[test]
fn images_decode_without_a_capability() {
    let output = run(&[]);
    let expected = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        0
    } else {
        44
    };
    assert_eq!(
        output.status.code(),
        Some(expected),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn wasm_rejects_decoding_by_symbol() {
    let output = run(&["--target", "wasm32-wasip2", "--entry", "command"]);
    assert_ne!(output.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(
        diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            && diagnostic.contains("reml_std_image_decode_v1"),
        "{diagnostic}"
    );
}
