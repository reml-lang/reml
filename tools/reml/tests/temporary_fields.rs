//! 関数の戻り値からレコードの欄を直接読んだり、その場で分解したりしても、値が壊れず、元のレコードが残らないことを確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::Command;

const FIELDS: &str = "message 1/message 1/4.0.0/message 0/message 1/error/1/0/message 1/built 1/regex.syntax/4096\n\
    message 12/message 12/4.0.0/message 12/message 12/error/1/0/message 12/built 12/regex.syntax/4096\n\
    19940\n";
const PATTERNS: &str = "message 1/message 0/message 1!/error/syntax/message 1/message 1/early/true/true/true/1/label 1/message 1\n\
    message 12/message 12/message 12!/error/syntax/message 12/message 12/early/true/true/true/12/label 12/message 12\n\
    23120\n";
const GENERIC_FIELDS: &str = "value 1/value 1/value 1,inner,value 1/value 1,value 2,value 3/value 1,value 1/value 2,value 1/value 1/value 1/1/same\n\
    value 12/value 12/value 12,inner,value 12/value 12,value 13,value 14/value 12,value 12/value 13,value 12/value 12/value 12/1/same\n\
    26978\n";
/// 調べるプログラムと、その出力。
const PROGRAMS: [(&str, &str); 4] = [
    ("temporary_fields.reml", FIELDS),
    ("temporary_patterns.reml", PATTERNS),
    ("temporary_generic_fields.reml", GENERIC_FIELDS),
    // `Url` の欄は、読むたびにランタイムが新しい値を作る。
    ("temporary_url_fields.reml", "200\n"),
];
/// 200回の繰り返しで、1回に1個でも残れば超える数。何も残らなければ約200個になる。
const LIVE_ALLOCATIONS: usize = 350;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn check(arguments: &[&str]) {
    for (name, expected) in PROGRAMS {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--timeout-ms", "60000", "--engine"])
            .args(arguments)
            .arg(fixture(name))
            // 解放した領域を塗りつぶし、早すぎる解放を出力の違いとして見つける。
            .env("MallocScribble", "1")
            .output()
            .expect("Reml のプログラムを実行する");
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{name}: {arguments:?}"
        );
    }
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
    for ((name, expected), optimization) in PROGRAMS
        .into_iter()
        .flat_map(|program| ["0", "2"].map(|optimization| (program, optimization)))
    {
        let artifacts = directory.path().join(format!("{name}-{optimization}"));
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["build", "--optimization", optimization, "--keep-artifacts"])
            .arg(&artifacts)
            .arg(fixture(name))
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
        assert!(report.contains(expected), "{report}");
        // ランタイムの登録表から届く値は漏れに数えられないので、残った確保の数で調べる。
        let live = report
            .lines()
            .find_map(|line| line.split_once(" nodes malloced")?.0.rsplit(' ').next())
            .and_then(|count| count.parse::<usize>().ok())
            .expect("残った確保の数");
        assert!(live < LIVE_ALLOCATIONS, "{name}: {live}: {report}");
    }
}
