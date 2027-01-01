//! 変数に入れずに渡した値や、分岐で選んだ値が、一度だけ解放されることを確かめる。
#![cfg(target_os = "macos")]

use std::{fs, path::Path, process::Command};

#[test]
fn passed_and_chosen_values_are_released_once() {
    assert_released_once("passed_owners.reml");
}

#[test]
fn readers_builders_and_codecs_are_released_once() {
    assert_released_once("handle_owners.reml");
}

fn assert_released_once(fixture: &str) {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    fs::write(directory.path().join("owned.txt"), "owned").expect("読み込むファイルを書く");
    fs::write(directory.path().join("rows.csv"), "a,b\nc,d\n").expect("CSV を書く");
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(fixture);
    for optimization in ["0", "2"] {
        let artifacts = directory.path().join(optimization);
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["build", "--capability", "filesystem"])
            .args(["--capability", "process"])
            .args(["--optimization", optimization, "--keep-artifacts"])
            .arg(&artifacts)
            .arg(&source)
            .output()
            .expect("Reml のプログラムをビルドする");
        assert!(output.status.success(), "{output:?}");
        let program = artifacts.join("program");
        // 解放した領域を保護し、早すぎる解放と二重の解放をその場で止める。
        let output = Command::new(&program)
            .current_dir(directory.path())
            .env("DYLD_INSERT_LIBRARIES", "/usr/lib/libgmalloc.dylib")
            .output()
            .expect("プログラムを実行する");
        assert!(output.status.success(), "{output:?}");
        let output = Command::new("leaks")
            .args(["--atExit", "--"])
            .arg(&program)
            .current_dir(directory.path())
            .output()
            .expect("leaks を実行する");
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(
            report.contains(" 0 leaks for 0 total leaked bytes"),
            "{report}"
        );
    }
}
