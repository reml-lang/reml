//! 標準ライブラリに渡した関数のパニックが、タスクを起動した側へ届き、途中の値も解放することを確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAMS: [(&str, &str); 6] = [
    (
        "collections",
        "呼び出し 1\n呼び出し 2\ntrue v1v0v1 2 v1-v0-\n",
    ),
    ("values", "v1 v1 v1,v0\n"),
    ("services", "v1v1\n"),
    ("audit", "err\n"),
    (
        "assertions",
        "成功 testing.assertion_failed\n成功 testing.assertion_failed ab1\n成功成功成功成功\n成功成功成功\ntesting.callback_failure\n",
    ),
    (
        "strings",
        "ab1ab2\nab3ab4\nab5out5out5\nab7ab8+static\nab0ab1zz3\nn1n2\nt1!t1!\ni1i2\n42\n",
    ),
];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/callback_panics")
        .join(format!("{name}.reml"))
}

fn check(optimization: &str) {
    for (name, expected) in PROGRAMS {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--timeout-ms", "60000", "--engine", "aot"])
            .args(["--optimization", optimization])
            .arg(fixture(name))
            .output()
            .expect("Reml のプログラムを実行する");
        assert_eq!(output.status.code(), Some(0), "{name}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected, "{name}");
    }
}

#[test]
fn unoptimized_callbacks_return_panics_as_task_results() {
    check("0");
}

#[test]
fn optimized_callbacks_return_panics_as_task_results() {
    check("2");
}

#[test]
fn panics_release_intermediate_values() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    for (name, _) in PROGRAMS {
        let artifacts = directory.path().join(name);
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["build", "--keep-artifacts"])
            .arg(&artifacts)
            .arg(fixture(name))
            .output()
            .expect("Reml のプログラムをビルドする");
        assert!(output.status.success(), "{name}: {output:?}");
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
