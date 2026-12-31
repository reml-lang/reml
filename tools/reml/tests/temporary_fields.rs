//! 関数の戻り値から標準のレコードの欄を直接読んでも、値が壊れず、元のレコードが残らないことを確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::Command;

const EXPECTED: &str = "message 1/message 1/4.0.0/message 0/message 1/error/1/0/message 1/built 1/regex.syntax/4096\n\
    message 12/message 12/4.0.0/message 12/message 12/error/1/0/message 12/built 12/regex.syntax/4096\n\
    19940\n";
/// 200回の繰り返しで、1回に1個でも残れば超える数。何も残らなければ約200個になる。
const LIVE_ALLOCATIONS: usize = 350;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/temporary_fields.reml")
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
fn temporary_record_fields_match_on_mir_and_aot() {
    check(&["mir"]);
    for optimization in ["0", "2"] {
        check(&["aot", "--optimization", optimization]);
    }
}

#[test]
fn temporary_records_are_released() {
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
        // ランタイムの登録表から届く値は漏れに数えられないので、残った確保の数で調べる。
        let live = report
            .lines()
            .find_map(|line| line.split_once(" nodes malloced")?.0.rsplit(' ').next())
            .and_then(|count| count.parse::<usize>().ok())
            .expect("残った確保の数");
        assert!(live < LIVE_ALLOCATIONS, "{live}: {report}");
    }
}
