//! 中身を公開しない標準の値が、最後の持ち主とともに解放されることを確かめる。
//!
//! 小さな領域はランタイムがまとめて管理するので、`leaks` では漏れが見えない。使ったメモリの最大量を
//! 回数を変えて比べる。
#![cfg(target_os = "macos")]

use std::{fs, path::Path, process::Command};

const SOURCE: &str = include_str!("fixtures/opaque_owners.reml");

fn peak_memory(directory: &Path, rounds: u32) -> u64 {
    let source = directory.join(format!("owners_{rounds}.reml"));
    let artifacts = directory.join(format!("artifacts_{rounds}"));
    fs::write(&source, SOURCE.replace("ROUNDS", &rounds.to_string())).expect("例を書き出す");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--capability", "filesystem", "--keep-artifacts"])
        .arg(&artifacts)
        .arg(&source)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
    let output = Command::new("/usr/bin/time")
        .arg("-l")
        .arg(artifacts.join("program"))
        .current_dir(directory)
        .output()
        .expect("プログラムを実行する");
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .find_map(|line| line.trim().strip_suffix("maximum resident set size"))
        .and_then(|bytes| bytes.trim().parse().ok())
        .expect("最大のメモリ量")
}

#[test]
fn values_are_released_with_their_last_owner() {
    let directory = tempfile::tempdir().expect("一時ディレクトリ");
    let few = peak_memory(directory.path(), 20_000);
    let many = peak_memory(directory.path(), 220_000);
    // 1回につき16バイト漏れるだけで、3 MB 増える。
    assert!(many < few + 1_500_000, "{few} -> {many}");
}
