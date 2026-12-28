//! ループのキャンセル確認をまとめる条件と、まとめたループの結果を公開 CLI の AOT で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SOURCE: &str = include_str!("fixtures/loop_poll/loops.reml");

#[test]
fn batched_loops_keep_their_results() {
    for optimization in ["0", "2"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", "aot", "--optimization", optimization])
            .args(["-c", SOURCE])
            .output()
            .expect("Reml のプログラムを実行する");
        assert!(output.status.success(), "O{optimization}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "evens=0,512,2500\nfirst_over=1,1024,4097\nnested=6000,6000\n\
             scaled=3,3,3\nwith_call=8997000\n",
            "O{optimization}"
        );
    }
}

#[test]
fn only_call_free_innermost_loops_are_batched() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let source = directory.path().join("loops.reml");
    std::fs::write(&source, SOURCE).expect("ソースを書く");
    let artifacts = directory.path().join("artifacts");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--keep-artifacts"])
        .arg(&artifacts)
        .arg(&source)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
    let ir = std::fs::read_to_string(artifacts.join("module.ll")).expect("LLVM IR を読む");
    for (function, batched) in [
        ("evens", 1),
        ("first_over", 1),
        // 内側のループだけをまとめ、外側は反復ごとに確認する。
        ("nested", 1),
        ("scale", 1),
        ("with_call", 0),
    ] {
        let body = ir
            .split("\ndefine ")
            .find(|part| {
                part.lines()
                    .next()
                    .is_some_and(|line| line.contains(&format!("@{function}(")))
            })
            .unwrap_or_else(|| panic!("{function} の定義がない"));
        assert_eq!(
            body.matches(".latch:\n").count(),
            batched,
            "{function}:\n{body}"
        );
    }
}

#[test]
fn a_batched_loop_observes_cancellation() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let source = directory.path().join("cancel.reml");
    std::fs::write(&source, include_str!("fixtures/loop_poll/cancel.reml")).expect("ソースを書く");
    let artifacts = directory.path().join("artifacts");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--optimization", "2", "--keep-artifacts"])
        .arg(&artifacts)
        .arg(&source)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");

    let mut child = Command::new(artifacts.join("program"))
        .env_remove("REML_ASYNC_SCHEDULER")
        .stdout(Stdio::piped())
        .spawn()
        .expect("プログラムを起動する");
    let started = Instant::now();
    while child.try_wait().expect("終了を確認する").is_none() {
        if started.elapsed() > Duration::from_secs(30) {
            child.kill().expect("止まらないプログラムを終了させる");
            panic!("ループがキャンセルに応じない");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().expect("出力を読む");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "spawned\ncancel-requested\njoined=err\n"
    );
}

#[test]
fn named_arithmetic_is_inlined_and_keeps_its_results() {
    let source = include_str!("fixtures/loop_poll/named_arithmetic.reml");
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let path = directory.path().join("named.reml");
    std::fs::write(&path, source).expect("ソースを書く");
    for optimization in ["0", "2"] {
        let artifacts = directory.path().join(optimization);
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["build", "--optimization", optimization, "--keep-artifacts"])
            .arg(&artifacts)
            .arg(&path)
            .output()
            .expect("Reml のプログラムをビルドする");
        assert!(output.status.success(), "O{optimization}: {output:?}");
        let output = Command::new(artifacts.join("program"))
            .output()
            .expect("プログラムを実行する");
        assert!(output.status.success(), "O{optimization}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "wrap=true,true\nlow=true,true\nhigh=true,true\nuint=true,true,true\n",
            "O{optimization}"
        );
        let ir = std::fs::read_to_string(artifacts.join("module.ll")).expect("LLVM IR を読む");
        assert!(
            !ir.contains("@reml_std_math_wrapping_") && !ir.contains("@reml_std_math_saturating_")
        );
        assert_eq!(ir.matches(".latch:\n").count(), 3, "{ir}");
    }
}

#[test]
fn only_a_bounded_increment_skips_the_overflow_check() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let source = directory.path().join("increments.reml");
    std::fs::write(&source, include_str!("fixtures/loop_poll/increments.reml"))
        .expect("ソースを書く");
    let artifacts = directory.path().join("artifacts");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--keep-artifacts"])
        .arg(&artifacts)
        .arg(&source)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
    let output = Command::new(artifacts.join("program"))
        .output()
        .expect("プログラムを実行する");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "plain=44988000\nunsigned=255\nothers=3001,3000,3002\n"
    );
    let ir = std::fs::read_to_string(artifacts.join("module.ll")).expect("LLVM IR を読む");
    for (function, unchecked) in [
        ("plain", 1),
        ("unsigned", 1),
        ("inclusive", 0),
        ("two_steps", 0),
        ("by_two", 0),
    ] {
        let body = ir
            .split("\ndefine ")
            .find(|part| {
                part.lines()
                    .next()
                    .is_some_and(|line| line.contains(&format!("@{function}(")))
            })
            .unwrap_or_else(|| panic!("{function} の定義がない"));
        assert_eq!(
            body.matches("= add nsw i64 ").count() + body.matches("= add nuw ").count(),
            unchecked,
            "{function}:\n{body}"
        );
    }
}
