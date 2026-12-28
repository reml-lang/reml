//! `spawn` の既定のワーカー実行と、起動したタスクの取り消し・回収を公開 CLI の AOT で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// ビルドして実行する。起動がその場の実行に戻ると終わらなくなるため、時間を区切る。
fn run(source: &str, scheduler: Option<&str>) -> Output {
    run_with(source, scheduler, &[])
}

fn run_with(source: &str, scheduler: Option<&str>, options: &[&str]) -> Output {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let path = directory.path().join("main.reml");
    std::fs::write(&path, source).expect("ソースを書く");
    let artifacts = directory.path().join("artifacts");
    let build = Command::new(env!("CARGO_BIN_EXE_reml"))
        .arg("build")
        .args(options)
        .arg("--keep-artifacts")
        .arg(&artifacts)
        .arg(&path)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(build.status.success(), "{build:?}");

    let mut command = Command::new(artifacts.join("program"));
    command.env_remove("REML_ASYNC_SCHEDULER");
    if let Some(value) = scheduler {
        command.env("REML_ASYNC_SCHEDULER", value);
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("プログラムを起動する");
    let started = Instant::now();
    while child.try_wait().expect("終了を確認する").is_none() {
        if started.elapsed() > Duration::from_secs(30) {
            child.kill().expect("止まらないプログラムを終了させる");
            panic!("プログラムが終わらない");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().expect("出力を読む");
    assert!(output.status.success(), "{output:?}");
    output
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn scoped_and_standard_spawns_can_be_cancelled_and_joined() {
    let output = run(include_str!("fixtures/task_spawn/scoped.reml"), None);
    assert_eq!(
        stdout(&output),
        "after-scope-spawn\njoin=true\njoin_all=true again_err=true\n\
         spawn-cancel=true\ndone=true,true\n"
    );
}

#[test]
fn unjoined_tasks_finish_before_the_program_exits() {
    let output = run(include_str!("fixtures/task_spawn/unjoined.reml"), None);
    assert_eq!(stdout(&output), "main-end\ntask-finished\n");
}

#[test]
fn disabling_workers_runs_the_task_at_spawn() {
    let output = run(include_str!("fixtures/task_spawn/unjoined.reml"), Some("0"));
    assert_eq!(stdout(&output), "task-finished\nmain-end\n");
}

/// ハンドラが起動中のタスクを打ち切ると、そのタスクは完了しない。終了処理で待たないことを確かめる。
#[test]
fn a_task_abandoned_by_a_handler_does_not_block_exit() {
    let output = run_with(
        include_str!("fixtures/task_spawn/abandoned.reml"),
        Some("0"),
        &["--experimental-effects"],
    );
    assert_eq!(stdout(&output), "value=7\n");
}

#[test]
fn tasks_can_perform_user_effects() {
    let source = include_str!("fixtures/task_spawn/handlers.reml");
    let inline = run_with(source, Some("0"), &["--experimental-effects"]);
    assert!(
        stdout(&inline).ends_with("outer=42\nnested=421\n"),
        "{inline:?}"
    );
    for _ in 0..5 {
        let output = run_with(source, None, &["--experimental-effects"]);
        assert_eq!(stdout(&output), stdout(&inline));
    }
}
