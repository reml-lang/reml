//! `scope`・`spawn`・`join`・`race` の動きを、公開 CLI の AOT と MIR で比べる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const PRELUDE: &str = include_str!("fixtures/structured_concurrency/prelude.reml");
/// 取り消される仕事は20秒待つ。待ち切った場合をこれで見分ける。
const LIMIT: Duration = Duration::from_secs(15);

fn finish(engine: &str, mut command: Command) -> Output {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("プログラムを起動する");
    let started = Instant::now();
    while child.try_wait().expect("終了を確認する").is_none() {
        if started.elapsed() > LIMIT {
            child.kill().expect("止まらないプログラムを終了させる");
            let output = child.wait_with_output().expect("出力を読む");
            panic!("{engine}が終わらない: {output:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    child.wait_with_output().expect("出力を読む")
}

/// MIR、既定のワーカー、ワーカー1つの順に実行した結果。
///
/// ワーカー1つでも、待っている仕事が兄弟の開始を妨げてはならない。ワーカーを使わない設定では、
/// 起動した仕事をその場で終わりまで動かす。待ち続ける仕事を起動しない例だけを、それでも確かめる。
fn run(body: &str, inline: bool) -> Vec<(&'static str, Output)> {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let path = directory.path().join("main.reml");
    std::fs::write(&path, format!("{PRELUDE}\n{body}")).expect("ソースを書く");
    let mut mir = Command::new(env!("CARGO_BIN_EXE_reml"));
    mir.args(["run", "--engine", "mir", "--experimental-effects"])
        .args(["--capability", "time", "--capability", "runtime.async"])
        .arg(&path);
    let build = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--experimental-effects", "--keep-artifacts"])
        .arg(directory.path().join("artifacts"))
        .arg(&path)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(build.status.success(), "{build:?}");
    let program = |engine, setting: Option<(&str, &str)>| {
        let mut command = Command::new(directory.path().join("artifacts/program"));
        command
            .env_remove("REML_ASYNC_SCHEDULER")
            .env_remove("REML_ASYNC_WORKERS")
            .envs(setting);
        (engine, finish(engine, command))
    };
    let mut results = vec![
        ("MIR", finish("MIR", mir)),
        program("AOT", None),
        program("ワーカー1つ", Some(("REML_ASYNC_WORKERS", "1"))),
    ];
    if inline {
        results.push(program("ワーカーなし", Some(("REML_ASYNC_SCHEDULER", "0"))));
    }
    results
}

fn prints(body: &str, inline: bool, expected: &str) {
    for (engine, output) in run(body, inline) {
        assert!(output.status.success(), "{engine}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{engine}"
        );
    }
}

fn panics(body: &str, printed: &str, messages: &[&str]) {
    for (engine, output) in run(body, false) {
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{engine}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), printed, "{engine}");
        for message in messages {
            assert!(error.contains(message), "{engine}: {error}");
        }
    }
}

#[test]
fn tasks_return_values_and_races_take_the_first() {
    prints(
        include_str!("fixtures/structured_concurrency/values.reml"),
        true,
        "文字1 2 1.5 3組 有4 11 あ 名6\n本体の値\n木 64\n遅い枝を片付けた\n速い1\n\
         期限切れの枝を片付けた\n失敗 期限切れ\n終わり\n",
    );
}

#[test]
fn braceless_forms_run_like_the_braced_forms() {
    prints(
        include_str!("fixtures/structured_concurrency/braceless.reml"),
        true,
        "遅い枝を片付けた\n速い1\n期限切れの枝を片付けた\n失敗 期限切れ\n合計 42\n\
         失敗 子のErr\n終わり\n",
    );
}

#[test]
fn leaving_a_scope_cancels_and_waits_for_the_rest() {
    prints(
        include_str!("fixtures/structured_concurrency/leaving.reml"),
        false,
        "兄弟を片付けた\nscopeの後始末\n関数の後始末\n失敗 読めない\n値 9\n\
         returnで離れた子を片付けた\nreturn 5\n\
         tryで離れた子を片付けた\n失敗 本体の失敗\n\
         breakで離れた子を片付けた\nbreak 1\n\
         孫を片付けた\n内側の関数の後始末\n失敗 外側の子\n\
         ラムダから戻った\n失敗 ラムダの子\n\
         後始末の中の兄弟を片付けた\n失敗 後始末の中の子\n1\n\
         後始末の中の兄弟を片付けた\n失敗 後始末の中の子\n失敗 元の失敗\n",
    );
}

#[test]
fn handlers_stay_with_the_task_that_installed_them() {
    prints(
        include_str!("fixtures/structured_concurrency/handlers.reml"),
        false,
        "再開 230\n捨てられた孫を片付けた\n本体の後始末\n放棄 7\n",
    );
}

#[test]
fn library_functions_start_wait_and_cancel() {
    prints(
        include_str!("fixtures/structured_concurrency/library.reml"),
        false,
        "sleep 1\nfast ok 2\nlate err task timeout expired\nrace 20\nrace none\nfirst 5\n\
         failed small 1\nfailed small 2\nscope 15\ncancelled err task is cancelled\n\
         success ok 1\njoined\n3 4\nresult err stop\ncleaned\n\
         nested err task timeout expired\nok 5\n",
    );
}

#[test]
fn a_panicking_child_ends_its_scope() {
    panics(
        r#"fn work() -> i64 {
  defer println("関数の後始末")
  scope { let a = spawn endless("兄弟"); let _ = spawn crash(); join a }
}
fn main() -> () { println("{work()}") }"#,
        "兄弟を片付けた\n関数の後始末\n",
        &["子の失敗"],
    );
}

#[test]
fn a_panicking_arm_ends_the_race() {
    panics(
        r#"fn main() -> () { let n = race { | crash() | endless("兄弟") }; println("{n}") }"#,
        "兄弟を片付けた\n",
        &["子の失敗"],
    );
}

#[test]
fn a_failure_in_the_body_wins_over_cleanup() {
    panics(
        r#"fn cleaning() -> Result<i64, string> { scope { let a = try spawn failing("後始末の子"); Ok(join a) } }
fn failed() -> i64 { defer show(cleaning()); panic("元の失敗") }
fn main() -> () { println("{failed()}") }"#,
        "失敗 後始末の子\n",
        &["元の失敗"],
    );
    panics(
        r#"fn bad() -> () { panic("後始末の失敗") }
fn load() -> Result<i64, string> { defer bad(); scope { let a = try spawn failing("子のErr"); Ok(join a) } }
fn main() -> () { show(load()) }"#,
        "",
        &["子のErr", "後始末の失敗"],
    );
}

#[test]
fn a_cancelled_task_has_no_value() {
    panics(
        r#"fn main() -> () {
  scope {
    let t = spawn endless("子")
    pause(20)
    let _ = Task.cancel(t, None)
    println("{join t}")
  }
}"#,
        "子を片付けた\n",
        &["joined task was cancelled"],
    );
}

/// 失敗した処理をやり直す回数、待ち時間、打ち切る条件、待つ間の取消し。
#[test]
fn retry_repeats_failed_work_until_the_policy_stops_it() {
    prints(
        include_str!("fixtures/structured_concurrency/retry.reml"),
        false,
        "初回: 成功1 1\n途中: 成功3 3\n上限: 期限 3\n対象外: 設定 1\n不正: 設定 0\n倍: 成功5 5\n\
         自作: 期限 4\n待つ前の失敗 123\n後始末\n期限切れ 1\n",
    );
}

/// `Task.retry` に渡した関数の `panic` は、呼び出し側へ伝わる。
#[test]
fn panics_in_retry_reach_the_caller() {
    for (work, should_retry, delay) in [
        ("panic(\"停止\")", "true", "Duration.from_millis(0)"),
        (
            "Task.timeout(Duration.from_millis(0), () => 1)",
            "panic(\"停止\")",
            "Duration.from_millis(0)",
        ),
        (
            "Task.timeout(Duration.from_millis(0), () => 1)",
            "true",
            "panic(\"停止\")",
        ),
    ] {
        panics(
            &format!(
                r#"fn stop(value: bool) -> bool = value
fn main() -> int {{
  defer println("後始末")
  let policy: RetryPolicy = {{
    max_attempts: 3,
    backoff: BackoffStrategy.Custom(n => {delay}),
    should_retry: error => stop({should_retry}),
  }}
  let _ = Task.retry(() => {work}, policy)
  println("続き")
  0
}}"#
            ),
            "後始末\n",
            &["停止"],
        );
    }
}

/// `yield` を使う関数の最後の値は捨てる。値の型は問わない。
#[test]
fn trailing_values_of_generators_are_discarded() {
    prints(
        r#"fn numbers() -> Generator<int> { yield 1; yield 2; 0 }
fn words() -> Generator<int> { yield 4; "終わり" }
fn sum(items: Generator<int>) -> int = items |> std.collections.iter.from_generator |> std.collections.iter.fold(0, (a: int, b: int) => a + b)
fn main() -> int {
  println("{sum(numbers())} {sum(words())}")
  0
}"#,
        true,
        "3 4\n",
    );
}

/// `with_deadline` に渡した関数が返した失敗は、そのまま呼び出し側へ届く。MIR は未対応。
#[test]
fn errors_from_deadline_callbacks_keep_their_fields() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let path = directory.path().join("main.reml");
    let body = r#"use std.time.deadline as Deadline
fn main() -> int {
  let outcome = match Deadline.after(Duration.from_millis(9000)) with
    | Ok(limit) -> Task.with_deadline(limit, _ => Task.timeout(Duration.from_millis(0), () => 1))
    | Err(_) -> panic("期限を作れない")
  match outcome with
  | Ok(_) -> println("終わった")
  | Err(error) -> match error.kind with
    | AsyncErrorKind.Timeout -> println("期限切れ {error.message}")
    | _ -> println("ほか")
  0
}"#;
    std::fs::write(
        &path,
        format!("use std.concurrency.task as Task\nuse std.time.duration as Duration\n{body}"),
    )
    .expect("ソースを書く");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot"])
        .arg(&path)
        .output()
        .expect("Reml のプログラムを実行する");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "期限切れ task timeout expired\n"
    );
}
