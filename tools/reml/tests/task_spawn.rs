//! `spawn` の既定のワーカー実行と、起動したタスクの取り消し・回収を公開 CLI の AOT で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// ビルドして実行する。起動がその場の実行に戻ると終わらなくなるため、時間を区切る。
fn run(source: &str, scheduler: Option<&str>) -> Output {
    run_with(source, scheduler, &[])
}

struct Program(tempfile::TempDir);

impl Program {
    fn command(&self) -> Command {
        let mut command = Command::new(self.0.path().join("artifacts/program"));
        command
            .env_remove("REML_ASYNC_SCHEDULER")
            .env_remove("REML_ASYNC_WORKERS");
        command
    }
}

fn build(source: &str, options: &[&str]) -> Program {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let path = directory.path().join("main.reml");
    std::fs::write(&path, source).expect("ソースを書く");
    let build = Command::new(env!("CARGO_BIN_EXE_reml"))
        .arg("build")
        .args(options)
        .arg("--keep-artifacts")
        .arg(directory.path().join("artifacts"))
        .arg(&path)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(build.status.success(), "{build:?}");
    Program(directory)
}

fn run_with(source: &str, scheduler: Option<&str>, options: &[&str]) -> Output {
    let program = build(source, options);
    let mut command = program.command();
    if let Some(value) = scheduler {
        command.env("REML_ASYNC_SCHEDULER", value);
    }
    finish(command)
}

fn finish(mut command: Command) -> Output {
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
        "after-scope-spawn\nscope-cancel=true\njoin_all=true value=7\nspawn-cancel=true\n"
    );
}

#[test]
fn unjoined_tasks_finish_before_the_scope_ends() {
    let output = run(include_str!("fixtures/task_spawn/unjoined.reml"), None);
    assert_eq!(stdout(&output), "body-end\ntask-finished\nmain-end\n");
}

#[test]
fn disabling_workers_runs_the_task_at_spawn() {
    let output = run(include_str!("fixtures/task_spawn/unjoined.reml"), Some("0"));
    assert_eq!(stdout(&output), "task-finished\nbody-end\nmain-end\n");
}

#[test]
fn tasks_can_perform_user_effects() {
    let source = include_str!("fixtures/task_spawn/handlers.reml");
    let inline = run_with(source, Some("0"), &["--experimental-effects"]);
    assert!(stdout(&inline).ends_with("nested=421\n"), "{inline:?}");
    for _ in 0..5 {
        let output = run_with(source, None, &["--experimental-effects"]);
        assert_eq!(stdout(&output), stdout(&inline));
    }
}

/// `Task.sleep` のように値を返さない標準関数を計算の結果にしても、`()` として扱う。
#[test]
fn standard_functions_without_a_value_can_end_a_task() {
    let source = include_str!("fixtures/task_spawn/unit_results.reml");
    let output = run_with(source, None, &["--experimental-effects"]);
    assert_eq!(stdout(&output), "done\n");
}

/// 待機はどれも20秒なので、取消しに応じずに待ち切れば時間を超える。
const PROMPT: Duration = Duration::from_secs(10);

#[test]
fn cancelling_a_waiting_task_ends_the_wait() {
    let source = include_str!("fixtures/task_spawn/cancel_waits.reml");
    let expected = "sleep=true\ntimeout=true\njoin=true\nresult=true\nscope=true\n\
                    cleanup: 後始末の中の待機は最後まで行う\ncleanup=true\n";
    for workers in [None, Some("1")] {
        let program = build(source, &[]);
        let mut command = program.command();
        if let Some(workers) = workers {
            command.env("REML_ASYNC_WORKERS", workers);
        }
        let started = Instant::now();
        let output = finish(command);
        assert_eq!(stdout(&output), expected, "{workers:?}");
        assert!(started.elapsed() < PROMPT, "{workers:?}");
    }

    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let path = directory.path().join("main.reml");
    std::fs::write(&path, source).expect("ソースを書く");
    let mut mir = Command::new(env!("CARGO_BIN_EXE_reml"));
    mir.args(["run", "--engine", "mir"]).arg(&path);
    let started = Instant::now();
    assert_eq!(stdout(&finish(mir)), expected);
    assert!(started.elapsed() < PROMPT);
}

#[test]
fn cancelling_a_task_ends_its_network_waits() {
    let server = std::net::TcpListener::bind("127.0.0.1:0").expect("待ち受けを始める");
    let port = server.local_addr().expect("待ち受けの番号").port();
    // 接続だけ受け付け、何も返さないまま開いておく。
    std::thread::spawn(move || server.incoming().collect::<Vec<_>>());
    let source = include_str!("fixtures/task_spawn/cancel_network.reml")
        .replace("@PORT@", &port.to_string());
    let program = build(&source, &[]);
    let started = Instant::now();
    let mut command = program.command();
    command.env(
        "REML_LAUNCH_CAPABILITIES",
        "net@stable,net.tcp.connect@stable",
    );
    let output = finish(command);
    assert_eq!(
        stdout(&output),
        "http=official.net.http.cancelled\ncancelled=true\ntcp=net.cancelled\ncancelled=true\n"
    );
    assert!(started.elapsed() < PROMPT);
}
