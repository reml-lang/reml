//! 読んだ値を使い終わる前に同じ変数へ代入しても、AOT で値が壊れず、古い値も残らないことを確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::Command;

const EXPECTED: &str =
    "value 1/value 1+value 0/value 1/value 1+value 1/value 1+value 1+value 0/value 1.value 3./value 1/value 2/value 1+value 0 value 0value 1 value 1 next next value 1 value 1 value 1 last/true value 1/value 3 value 0 value 1 value 1 value 0\n\
    value 12/value 12+value 0/value 12/value 12+value 12/value 12+value 12+value 0/value 12.value 14./value 12/value 13/value 12+value 0 value 0value 12 value 12 next next value 12 value 12 value 12 last/true value 12/value 14 value 0 value 12 value 12 value 0\n\
    47000\n";
const PROGRAM: &str = "reassigned_operands.reml";
/// 200回の繰り返しで、1回に1個でも残れば超える数。何も残らなければ約200個になる。
const LIVE_ALLOCATIONS: usize = 350;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn check(arguments: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--timeout-ms", "60000", "--engine"])
        .args(arguments)
        .arg(fixture(PROGRAM))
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
fn reassigned_operands_match_on_mir_and_aot() {
    check(&["mir"]);
    for optimization in ["0", "2"] {
        check(&["aot", "--optimization", optimization]);
    }
}

#[test]
fn replaced_values_are_released() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    for optimization in ["0", "2"] {
        let artifacts = directory.path().join(optimization);
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["build", "--optimization", optimization, "--keep-artifacts"])
            .arg(&artifacts)
            .arg(fixture(PROGRAM))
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
        // ランタイムの登録表から届く値は漏れに数えられないので、残った確保の数で調べる。
        let live = report
            .lines()
            .find_map(|line| line.split_once(" nodes malloced")?.0.rsplit(' ').next())
            .and_then(|count| count.parse::<usize>().ok())
            .expect("残った確保の数");
        assert!(live < LIVE_ALLOCATIONS, "{optimization}: {live}: {report}");
    }
}
