//! `Future` を返す `main` の本体が最後まで動き、得た値が終了コードと表示になることを公開 CLI で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::Path;
use std::process::{Command, Output};

const ENGINES: [&[&str]; 3] = [
    &["mir"],
    &["aot", "--optimization", "0"],
    &["aot", "--optimization", "2"],
];

fn run(engine: &[&str], input: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--timeout-ms", "60000", "--engine"])
        .args(engine)
        .args(input)
        .output()
        .expect("Reml のプログラムを実行する")
}

fn check(source: &str, status: i32, stdout: &str) {
    for engine in ENGINES {
        let output = run(engine, &["-c", source]);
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
fn async_main_runs_to_the_end() {
    check(r#"async fn main() -> int { println("hi"); 7 }"#, 7, "hi\n");
    check(r#"async fn main() { println("hi") }"#, 0, "hi\n");
    check(
        r#"async fn main() -> int { defer println("last"); if true { return 3 }; 4 }"#,
        3,
        "last\n",
    );
    check(
        "async fn main() -> int { let task = spawn async { 41 }; match join task with | Ok(value) -> value + 1 | Err(_) -> 1 }",
        42,
        "",
    );
}

/// `async fn` と書かなくても、`main` が `Future` を返せば待つ。待って得た値が `Future` でも同じ。
#[test]
fn returned_futures_are_awaited() {
    check(
        r#"fn main() -> Future<int> = async { println("hi"); 7 }"#,
        7,
        "hi\n",
    );
    check(
        r#"async fn main() -> Future<int> = async { println("inner"); 6 }"#,
        6,
        "inner\n",
    );
}

#[test]
fn async_main_reports_err() {
    for engine in ENGINES {
        let output = run(
            engine,
            &[
                "-c",
                r#"async fn main() -> Result<int, string> { println("run"); Err("failed") }"#,
            ],
        );
        assert_eq!(output.status.code(), Some(1), "{engine:?}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "run\n");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("error: main returned Err:\nfailed"),
            "{engine:?}: {output:?}"
        );
    }
}

/// ほかの関数から見た `main` は、これまでどおり `Future` を返す。同名の局所変数とも混ざらない。
#[test]
fn other_uses_of_main_keep_the_future() {
    check(
        r#"
fn twice(main: Future<int>) -> int = await main
fn again(left: int) -> int = if left == 0 { await main() } else { left }
async fn main() -> int {
  let body: () -> Future<int> = main
  let main = async { 5 }
  twice(main) + again(4)
}
"#,
        9,
        "",
    );
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/async_main");
    for engine in ENGINES {
        let output = run(engine, &[project.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(7), "{engine:?}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "app\nother\n");
    }
}
