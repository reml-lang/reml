//! 外側の変数の値を `if` やブロックから返しても、値が壊れず、漏れもしないことを確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::Command;

const EXPECTED: &str = "ab1zz1 ab2zz2 ab3zz3 \n\
    ab4zz4 ab5zz5 ab6zz6 \n\
    ab9zz7 ab8zz8 ab9\n\
    ab1cab2ab3ab40\n\
    ab5ab6ab7ab7ab7ab8\n";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/returned_values.reml")
}

fn check(arguments: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--timeout-ms", "60000", "--engine"])
        .args(arguments)
        .arg(fixture())
        // 解放した領域を塗りつぶし、早すぎる解放を出力の違いとして見つける。
        .env("MallocScribble", "1")
        .output()
        .expect("Reml のプログラムを実行する");
    assert_eq!(output.status.code(), Some(0), "{arguments:?}: {output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        EXPECTED,
        "{arguments:?}"
    );
}

#[test]
fn returned_values_match_on_mir_and_aot() {
    check(&["mir"]);
    for optimization in ["0", "2"] {
        check(&["aot", "--optimization", optimization]);
    }
}

#[test]
fn returned_values_are_released_once() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    for optimization in ["0", "2"] {
        let artifacts = directory.path().join(optimization);
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["build", "--optimization", optimization, "--keep-artifacts"])
            .arg(&artifacts)
            .arg(fixture())
            .output()
            .expect("Reml のプログラムをビルドする");
        assert!(output.status.success(), "{output:?}");
        let output = Command::new("leaks")
            .args(["--atExit", "--"])
            .arg(artifacts.join("program"))
            .env("MallocScribble", "1")
            .output()
            .expect("leaks を実行する");
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(report.contains(EXPECTED), "{report}");
        assert!(
            report.contains(" 0 leaks for 0 total leaked bytes"),
            "{report}"
        );
    }
}
