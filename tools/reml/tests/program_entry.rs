//! `main` が返した値の表示、回収していないタスク、試験から呼ぶ `main` を公開 CLI で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::Path;
use std::process::{Command, Output};

fn run(engine: &[&str], source: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--timeout-ms", "60000", "--engine"])
        .args(engine)
        .args(["-c", source])
        .output()
        .expect("Reml のプログラムを実行する")
}

fn check(source: &str, status: i32, stdout: &str) {
    for engine in [
        &["mir"][..],
        &["aot", "--optimization", "0"],
        &["aot", "--optimization", "2"],
    ] {
        let output = run(engine, source);
        assert_eq!(
            output.status.code(),
            Some(status),
            "{engine:?} {source}: {output:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            stdout,
            "{engine:?} {source}"
        );
    }
}

#[test]
fn returned_strings_are_printed() {
    check(
        r#"fn main() -> string { println("run"); "text" }"#,
        0,
        "run\ntext\n",
    );
    check(r#"async fn main() -> string = "text""#, 0, "text\n");
    check(r#"fn main() -> string = """#, 0, "\n");
}

#[test]
fn unjoined_tasks_finish_before_exit() {
    check(
        r#"fn main() -> int { let _ = spawn async { println("a"); let _ = spawn async { println("b") }; println("c") }; 5 }"#,
        5,
        "a\nc\nb\n",
    );
    check(
        r#"
use std.concurrency.task as Task
use std.time.duration as Duration
fn main() -> int {
  let _ = Task.spawn(Task.future.map(Task.sleep_async(Duration.from_millis(20)), _ => println("child")))
  println("main")
  0
}
"#,
        0,
        "main\nchild\n",
    );
    check(
        r#"fn main() -> Result<(), string> { let _ = spawn async { println("child") }; Err("bad") }"#,
        1,
        "child\n",
    );
}

/// `main` がパニックしたら、MIR は残りのタスクを始めない。終わらないタスクは実行の上限で止まる。
#[test]
fn mir_stops_unjoined_tasks() {
    let panicked = run(
        &["mir"],
        r#"fn main() -> int { let _ = spawn async { println("child") }; panic("main") }"#,
    );
    assert_eq!(panicked.status.code(), Some(1), "{panicked:?}");
    assert!(panicked.stdout.is_empty(), "{panicked:?}");
    let endless = run(
        &["mir", "--mir-max-steps", "10000"],
        "fn main() -> int { let _ = spawn async { while true { () } }; 0 }",
    );
    assert_eq!(endless.status.code(), Some(124), "{endless:?}");
}

#[test]
fn tests_can_call_main() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/program_entry");
    for engine in ["mir", "aot"] {
        for (name, tests) in [("sync.reml", 4), ("async.reml", 2)] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["test", "--engine", engine])
                .arg(fixtures.join(name))
                .output()
                .expect("Reml の試験を実行する");
            assert_eq!(output.status.code(), Some(0), "{engine} {name}: {output:?}");
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert_eq!(
                stdout.matches("Passed").count(),
                tests,
                "{engine}: {stdout}"
            );
        }
    }
}
