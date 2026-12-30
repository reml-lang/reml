//! `main` が返した値の表示、結果を受け取らないタスク、試験から呼ぶ `main` を公開 CLI で確かめる。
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
    check(r#"fn main() -> string = """#, 0, "\n");
}

#[test]
fn unjoined_tasks_finish_before_the_scope_ends() {
    check(
        r#"fn main() -> int { scope { let _ = spawn { println("a"); scope { let _ = spawn println("b") }; println("c") }; 5 } }"#,
        5,
        "a\nb\nc\n",
    );
    check(
        r#"
use std.concurrency.task as Task
use std.time.duration as Duration
fn main() -> int {
  scope {
    let _ = spawn { Task.sleep(Duration.from_millis(20)); println("child") }
    println("main")
  }
  0
}
"#,
        0,
        "main\nchild\n",
    );
    check(
        r#"fn main() -> Result<(), string> { scope { let _ = spawn println("child"); Err("bad") } }"#,
        1,
        "child\n",
    );
}

/// `main` がパニックしたら、MIR は残りのタスクを始めない。終わらないタスクは実行の上限で止まる。
#[test]
fn mir_stops_unjoined_tasks() {
    let panicked = run(
        &["mir"],
        r#"fn main() -> int { scope { let _ = spawn println("child"); panic("main") } }"#,
    );
    assert_eq!(panicked.status.code(), Some(1), "{panicked:?}");
    assert!(panicked.stdout.is_empty(), "{panicked:?}");
    let endless = run(
        &["mir", "--mir-max-steps", "10000"],
        "fn main() -> int { scope { let _ = spawn { while true { () } }; 0 } }",
    );
    assert_eq!(endless.status.code(), Some(124), "{endless:?}");
}

#[test]
fn tests_can_call_main() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/program_entry");
    for engine in ["mir", "aot"] {
        for (name, tests) in [("sync.reml", 4), ("tasks.reml", 2)] {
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
