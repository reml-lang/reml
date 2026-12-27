use std::path::Path;
use std::process::Command;

const EXPECTED: &str = concat!(
    "111 1112\n",
    "1 log??-2-50\n",
    "7 51\n",
    "false a 1.75 | 1.75 true z\n",
    "113 57 4 57 113 7\n",
    "203 203\n",
    "body 1\n",
    "defer d502\n",
    "206\n",
    "26580\n",
);

#[test]
fn handlers_share_mutable_variables_on_mir_and_aot() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/reliability/effects/handler_state.reml");
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--experimental-effects"])
            .arg(&source)
            .output()
            .expect("run handler state fixture");
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            EXPECTED,
            "{engine}: {result:?}"
        );
    }
}

const CELL: &str = r#"
@effect_stage("experimental")
@effect_realm("local")
effect Cell : state {
  operation put : int -> ()
  operation take : () -> int
}

fn body() -> int = {
  defer println("body defer")
  perform Cell::put(50)
  let read = perform Cell::take(())
  println("read {read}")
  read
}

fn boom(value: int) -> int = {
  defer println("boom defer")
  if value >= 0 { panic("boom {value}") }
  value
}
"#;

fn run_cell_program(engine: &str, program: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", engine, "--experimental-effects", "-c"])
        .arg(format!("{CELL}\n{program}"))
        .output()
        .expect("run handler program")
}

/// `resume` を待つ節から、元の診断を保ったまま後始末を順に実行する。
#[test]
fn panics_run_waiting_handler_defers_on_mir_and_aot() {
    let cases = [
        (
            "later clause",
            r#"fn main() -> int = {
  var log = "log"
  defer println("main defer {log}")
  let result = handle body() with
    handler Cell {
      operation put(value, resume) {
        defer println("put defer")
        log = "{log}{value}"
        let done: int = resume(())
        println("unreachable {done}")
        done
      }
      operation take(resume) { defer println("take defer"); panic("stop {log}") }
      return value { value }
    }
  println("unreachable {result}")
  0
}"#,
            "take defer\nbody defer\nput defer\nmain defer log50\n",
            "stop log50",
        ),
        (
            "resumed target",
            r#"fn work() -> int = {
  perform Cell::put(1)
  perform Cell::put(2)
  boom(perform Cell::take(()))
}

fn main() -> int = {
  defer println("main defer")
  let result = handle work() with
    handler Cell {
      operation put(value, resume) { defer println("put defer {value}"); let done: int = resume(()); done }
      operation take(resume) { defer println("take defer"); resume(9) }
      return value { value }
    }
  println("unreachable {result}")
  0
}"#,
            "boom defer\ntake defer\nput defer 2\nput defer 1\nmain defer\n",
            "boom 9",
        ),
        (
            "return clause",
            r#"fn main() -> int = {
  defer println("main defer")
  let result = handle body() with
    handler Cell {
      operation put(value, resume) { defer println("put defer"); let done: int = resume(()); done }
      operation take(resume) { resume(1) }
      return value { boom(value) }
    }
  println("unreachable {result}")
  0
}"#,
            "read 1\nbody defer\nboom defer\nput defer\nmain defer\n",
            "boom 1",
        ),
    ];
    for (name, program, stdout, message) in cases {
        for engine in ["mir", "aot"] {
            let result = run_cell_program(engine, program);
            assert_eq!(result.status.code(), Some(1), "{engine} {name}: {result:?}");
            assert_eq!(
                String::from_utf8_lossy(&result.stdout),
                stdout,
                "{engine} {name}: {result:?}"
            );
            assert!(
                String::from_utf8_lossy(&result.stderr).contains(message),
                "{engine} {name}: {result:?}"
            );
        }
    }
}

/// 再開した計算が途中で `return` しても、待っていた節がその値を受け取る。
#[test]
fn early_returns_reach_the_waiting_handler_on_mir_and_aot() {
    let program = r#"fn work() -> int = {
  let result = handle { let read = body(); if read == 1 { return 8 }; read } with
    handler Cell {
      operation put(value, resume) { let done: int = resume(()); println("done {done}"); done + 1 }
      operation take(resume) { resume(1) }
      return value { value * 10 }
    }
  result
}

fn main() -> int = {
  println("{work()}")
  0
}"#;
    for engine in ["mir", "aot"] {
        let result = run_cell_program(engine, program);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            "read 1\nbody defer\ndone 8\n9\n",
            "{engine}: {result:?}"
        );
    }
}

/// 再開した計算と放棄した計算のどちらでも、受け渡した値、局所変数、一時値が残らない。
#[cfg(target_os = "macos")]
#[test]
fn handlers_release_transferred_and_abandoned_values_on_aot() {
    let source = std::fs::read_to_string(ownership_fixture()).expect("read ownership fixture");
    assert_eq!(source.matches("0..200 ").count(), 1);
    let work = tempfile::tempdir().expect("create a work directory");
    let app = work.path().join("handler_ownership.reml");
    std::fs::write(&app, source.replace("0..200 ", "0..50000 ")).expect("write the program");
    let artifacts = work.path().join("artifacts");
    let built = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", "--profile", "debug"])
        .args(["--experimental-effects", "--keep-artifacts"])
        .arg(&artifacts)
        .arg(&app)
        .output()
        .expect("build handler ownership fixture");
    assert_eq!(built.status.code(), Some(0), "{built:?}");
    let result = Command::new("/usr/bin/time")
        .arg("-l")
        .arg(artifacts.join("program"))
        .output()
        .expect("measure handler ownership fixture");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.code(), Some(0), "{stderr}");
    let resident: usize = stderr
        .lines()
        .find(|line| line.contains("maximum resident set size"))
        .and_then(|line| line.split_whitespace().next()?.parse().ok())
        .expect("resident memory");
    // 1回に64バイト残るだけでも、3 MiB を超えて増える。
    assert!(resident < 5 << 20, "常駐メモリ {resident} バイト");
}

fn ownership_fixture() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/reliability/effects/handler_ownership.reml")
}

#[test]
fn handlers_transfer_values_on_mir_and_aot() {
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--experimental-effects"])
            .arg(ownership_fixture())
            .output()
            .expect("run handler ownership fixture");
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            "25695\n",
            "{engine}: {result:?}"
        );
    }
}
