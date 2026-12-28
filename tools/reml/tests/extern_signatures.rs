//! 1つの C 関数を複数の型で宣言し、それぞれの型で正しい値を受け渡せることを公開 CLI で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::Path;
use std::process::{Command, Output};

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot"])
        .args(["--capability", "ffi", "--capability", "native"])
        .args(arguments)
        .output()
        .expect("Reml のプログラムを実行する")
}

/// 整数、浮動小数点、ポインタ、`struct`、可変長、関数の番地、別モジュールの宣言を1つの関数で併用する。
#[test]
fn every_signature_receives_its_own_value() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extern_signatures");
    let project = tempfile::tempdir().expect("作業フォルダを作る");
    std::fs::create_dir(project.path().join("src")).expect("ソースの置き場所を作る");
    for file in ["reml.toml", "src/main.reml", "src/reals.reml"] {
        std::fs::copy(fixture.join(file), project.path().join(file)).expect("例を写す");
    }
    let assembled = Command::new("clang")
        .arg("-c")
        .arg(fixture.join("probe.c"))
        .arg("-o")
        .arg(project.path().join("probe.o"))
        .status()
        .expect("clang を実行する");
    assert!(assembled.success());
    let cache = project.path().join("cache");
    for optimization in ["0", "1", "2"] {
        // 保存先を指定すると、モジュールごとに分割してコンパイルする。
        for cached in [false, true] {
            let mut arguments = vec!["--optimization", optimization];
            if cached {
                arguments.extend(["--cache-dir", cache.to_str().unwrap()]);
            }
            arguments.push(project.path().to_str().unwrap());
            let output = run(&arguments);
            assert_eq!(
                output.status.code(),
                Some(0),
                "O{optimization} cached={cached}: {output:?}"
            );
        }
    }
}

#[test]
fn standard_c_functions_accept_several_signatures() {
    let case = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/boundaries/cases/ffi/extern-signatures.reml");
    for optimization in ["0", "2"] {
        let output = run(&["--optimization", optimization, case.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
    }
}

/// 1つにまとめられない名前は、LLVM の二重定義になる前に診断する。
#[test]
fn conflicting_symbols_are_diagnosed() {
    for (source, symbol) in [
        (
            r#"extern "C" { @link_name("labs") fn c_labs(value: i64) -> i64; }
fn labs(value: i64) -> i64 = value + 1
fn main() -> int = unsafe { (c_labs(-3) + labs(3)) as int }"#,
            "labs",
        ),
        (
            r#"struct Pair { quot: i32, rem: i32 }
extern "C" { @link_name("div") fn c_div(a: i32, b: i32) -> Pair; }
fn div(a: i32, b: i32) -> i32 = a
fn main() -> int = unsafe { (c_div(7, 2).quot + div(1, 2)) as int }"#,
            "div",
        ),
        (
            r#"extern "C" { fn mem_alloc(size: u64) -> Option<CPtr<u8>>; }
fn main() -> int = unsafe { if mem_alloc(8).is_some() { 0 } else { 1 } }"#,
            "mem_alloc",
        ),
    ] {
        let output = run(&["-c", source]);
        assert_ne!(output.status.code(), Some(0), "{symbol}");
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(
            text.contains("backend.mir.extern.symbol_conflict")
                && text.contains(&format!("`{symbol}`")),
            "{symbol}: {output:?}"
        );
        assert!(!text.contains("address_confused"), "{symbol}: {output:?}");
    }
}
