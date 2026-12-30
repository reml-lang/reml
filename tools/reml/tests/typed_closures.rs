//! 数値や小さい `struct` をそのまま受け渡すクロージャを、値、パニック、取り消し、解放、生成した IR で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/typed_closures")
        .join(name)
}

fn check(engine: &[&str], name: &str, expected: &str) {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--timeout-ms", "60000", "--engine"])
        .args(engine)
        .args(["--capability", "ffi", "--capability", "native"])
        .arg(fixture(name))
        .output()
        .expect("Reml のプログラムを実行する");
    assert_eq!(
        output.status.code(),
        Some(0),
        "{engine:?} {name}: {output:?}"
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "{engine:?} {name}"
    );
}

const COMPILED: [&[&str]; 2] = [
    &["aot", "--optimization", "0"],
    &["aot", "--optimization", "2"],
];

#[test]
fn every_scalar_keeps_its_value() {
    let expected = "-128 255 -32768 65535\n-2147483648 4294967295\n\
        -9223372036854775807 18446744073709551615\n1.75 1.5 true 😀\n\
        4294967295 λ 0.5 18446744073709551615\n1045 106 200 end\n42 10 -5\n112 8 true false\n\
        9007199254740992 9007199254740993\n346\ntrue false true\n11 12\n-12\n11 15\n-1 6 6\n";
    check(&["mir"], "values.reml", expected);
    for engine in COMPILED {
        check(engine, "values.reml", expected);
    }
}

#[test]
fn library_callbacks_and_addresses_keep_their_value() {
    for engine in COMPILED {
        check(
            engine,
            "library.reml",
            "50 20\n2\n42 true true true\ntrue false false\n42\n",
        );
    }
}

#[test]
fn structs_keep_their_fields() {
    for engine in std::iter::once(["mir"].as_slice()).chain(COMPILED) {
        check(
            engine,
            "structs.reml",
            "4 -5 -4 3 3 -4\n-1 -4 30 -4\n-4 3 -1 3\n-128 1.75 true 18446744073709551614\n\
             20 255 -300 7 3 9\n10\n5:15 7:17 7:17 2:12 \n4 255 3 9\n",
        );
        check(engine, "modules", "3 1 2\n40 40\n");
    }
}

#[test]
fn panics_and_cancellation_reach_the_caller() {
    for engine in std::iter::once(["mir"].as_slice()).chain(COMPILED) {
        check(engine, "struct_panics.reml", "11 3 1 2\n-1 -1 -1 -1\n");
        check(engine, "panics.reml", "11 6 13 1\n-1 -1 -1 -1\n");
        check(engine, "cancel.reml", "");
    }
}

fn build(source: &Path, artifacts: &Path, extra: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--capability", "ffi", "--capability", "native"])
        .args(extra)
        .arg("--keep-artifacts")
        .arg(artifacts)
        .arg(source)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn calls_release_everything() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    for name in ["values", "library", "panics", "cancel", "structs", "struct_panics"] {
        let artifacts = directory.path().join(name);
        build(&fixture(&format!("{name}.reml")), &artifacts, &[]);
        let output = Command::new("leaks")
            .args(["--atExit", "--"])
            .arg(artifacts.join("program"))
            .output()
            .expect("leaks を実行する");
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(
            report.contains(" 0 leaks for 0 total leaked bytes"),
            "{name}: {report}"
        );
    }
}

/// 型が決まった呼び出しは箱を作らず、文字列を含む呼び出しは今までの入口を使う。
#[test]
fn only_calls_without_managed_values_skip_boxing() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let source = directory.path().join("main.reml");
    std::fs::write(
        &source,
        "use std.collections.buffer as Buffer\n\
         struct Pair { x: int, y: int }\n\
         fn direct(f: (int, int) -> bool, x: int) -> bool = f(x, x + 1)\n\
         fn paired(f: (Pair) -> Pair, x: int) -> int = f(Pair { x: x, y: 1 }).y\n\
         fn moved(items: &write Pair[*]) -> () { items[0] = items[1]; Buffer.push(items, items[0]) }\n\
         fn text(f: (int, string) -> bool, x: int) -> bool = f(x, \"a\")\n\
         fn main() -> int { let items: Pair[*] = Buffer([Pair { x: 1, y: 2 }, Pair { x: 3, y: 4 }]); moved(items); \
         let _ = paired(p => p, 1); if direct((a, b) => a < b, 1) && text((a, b) => b.len() == a, 1) { 0 } else { 1 } }\n",
    )
    .expect("ソースを書く");
    let artifacts = directory.path().join("artifacts");
    build(&source, &artifacts, &["--optimization", "0"]);
    let ir = std::fs::read_to_string(artifacts.join("module.ll")).expect("LLVM IR を読む");
    let body = |name: &str| {
        ir.split("\ndefine ")
            .find(|part| {
                part.lines()
                    .next()
                    .is_some_and(|line| line.contains(&format!("@{name}(")))
            })
            .and_then(|part| part.split("\n}").next())
            .unwrap_or_else(|| panic!("{name} の定義がない"))
    };
    for direct in [body("direct"), body("paired")] {
        assert!(direct.contains("@__reml_closure_invoke_"), "{direct}");
        for boxed in ["@reml_box_", "@reml_call", "@reml_c_struct_", "@dec_ref"] {
            assert!(!direct.contains(boxed), "{boxed}: {direct}");
        }
    }
    let moved = body("moved");
    assert!(moved.contains("@reml_buffer_push_checked_v1"), "{moved}");
    for boxed in ["@reml_box_", "@reml_c_struct_"] {
        assert!(!moved.contains(boxed), "{boxed}: {moved}");
    }
    let text = body("text");
    assert!(text.contains("@reml_call"), "{text}");
    assert!(!text.contains("@__reml_closure_invoke_"), "{text}");
}
