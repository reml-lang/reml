//! `int` と `float` 用に複製する総称関数を、値、パニック、解放、生成した IR で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/generic_numbers")
        .join(name)
}

fn check(name: &str, extra: &[&str], expected: &str) {
    for engine in [
        &["mir"][..],
        &["aot", "--optimization", "0"],
        &["aot", "--optimization", "2"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--timeout-ms", "60000", "--engine"])
            .args(engine)
            .args(extra)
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
}

#[test]
fn numbers_and_other_types_follow_the_same_rules() {
    check(
        "values.reml",
        &[],
        "-9223372036854775807 0 3 9223372036854775807\n-0.25 0 1.5 false true 7\n75 2\n1.5\n\
         9 7 5\ntrue true\n6 3\n59049 1 7\n5\n42 text 1\n",
    );
}

#[test]
fn panics_reach_the_joining_task() {
    check("panics.reml", &[], "-1 8\n8 -1\n");
}

/// 検査結果を保存する1回目と、使い回す2回目で同じ結果になる。
#[test]
fn functions_from_other_modules_are_copied() {
    let cache = tempfile::tempdir().expect("キャッシュ用ディレクトリ");
    let cache = ["--cache-dir", cache.path().to_str().unwrap()];
    for _ in 0..2 {
        check("modules", &cache, "2\n2.5\n200\n");
    }
}

fn build(source: &Path, artifacts: &Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--optimization", "0", "--keep-artifacts"])
        .arg(artifacts)
        .arg(source)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn copies_release_everything() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    for name in ["values", "panics"] {
        let artifacts = directory.path().join(name);
        build(&fixture(&format!("{name}.reml")), &artifacts);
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

/// `T` の `Buffer` を、`A` の値にまとめる呼び出しで複製される関数の本体。
fn copies(element: &str, result: &str, call: &str) -> Vec<String> {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let source = directory.path().join("main.reml");
    std::fs::write(
        &source,
        format!(
            "struct Point {{ x: int, y: int }}\n\
             fn fold<T: Copy, A: Copy>(items: &T[*], start: A, step: (A, T) -> A) -> A {{\n\
             \x20 var total = start\n  var at = 0\n\
             \x20 while at < len(items) {{ total = step(total, items[at]); at += 1 }}\n  total\n}}\n\
             fn sum(items: &{element}[*]) -> {result} {{ {call} }}\n\
             fn main() -> int {{ 0 }}\n"
        ),
    )
    .expect("ソースを書く");
    let artifacts = directory.path().join("artifacts");
    build(&source, &artifacts);
    let ir = std::fs::read_to_string(artifacts.join("module.ll")).expect("LLVM IR を読む");
    ir.split("\ndefine ")
        .filter(|part| {
            part.lines()
                .next()
                .is_some_and(|line| line.contains(" @__reml_specialized_"))
        })
        .filter_map(|part| part.split("\n}").next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn only_numbers_are_copied_and_never_boxed() {
    for (element, result, call) in [
        ("int", "int", "fold(items, 0, (n, x) => n + x)"),
        ("float", "float", "fold(items, 0.0, (n, x) => n + x)"),
        (
            "int",
            "float",
            "fold(items, 0.5, (n, x) => if x > 0 { n } else { 1.0 })",
        ),
    ] {
        let copies = copies(element, result, call);
        assert_eq!(copies.len(), 1, "{element} {result}: {copies:#?}");
        for boxed in ["@reml_box_", "@reml_unbox_", "@reml_call"] {
            assert!(!copies[0].contains(boxed), "{boxed}: {}", copies[0]);
        }
    }
    // 値で扱うと箱を作り直すことになる型は、`int` にまとめるときも今までの本体を使う。
    for (element, call) in [
        ("Point", "fold(items, 0, (n, p) => n + p.x)"),
        ("i32", "fold(items, 0, (n, x) => n + (x as int))"),
        ("bool", "fold(items, true, (all, x) => all && x)"),
    ] {
        let result = if element == "bool" { "bool" } else { "int" };
        let copies = copies(element, result, call);
        assert!(copies.is_empty(), "{element}: {copies:#?}");
    }
}
