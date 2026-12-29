//! 値を C に預ける操作を、値、所有、スレッド、効果、メモリの使用量で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/pointer_held")
        .join(name)
}

fn run(source: &Path, optimization: &str, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", "--optimization", optimization])
        .args(["--capability", "ffi", "--capability", "native"])
        .args(extra)
        .arg(source)
        .output()
        .expect("Reml のプログラムを実行する")
}

fn check(name: &str, optimization: &str, extra: &[&str], expected: &str) {
    let output = run(&fixture(name), optimization, extra);
    assert_eq!(
        output.status.code(),
        Some(0),
        "O{optimization} {name}: {output:?}"
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
}

fn run_source(source: &str, extra: &[&str]) -> Output {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let path = directory.path().join("main.reml");
    std::fs::write(&path, source).expect("ソースを書く");
    run(&path, "0", extra)
}

#[test]
fn every_kind_of_value_can_be_held_and_taken_back() {
    for optimization in ["0", "2"] {
        check("values.reml", optimization, &[], "");
    }
    check("declarations.reml", "0", &[], "");
}

#[test]
fn generic_functions_work_across_modules() {
    let cache = tempfile::tempdir().expect("キャッシュ用ディレクトリ");
    let cache = ["--cache-dir", cache.path().to_str().unwrap()];
    check("modules", "0", &[], "");
    check("modules", "2", &[], "");
    check("modules", "2", &cache, "");
    check("modules", "2", &cache, "");
}

#[test]
fn held_closures_run_on_other_threads() {
    for optimization in ["0", "2"] {
        check("threads.reml", optimization, &[], "47 80002\n");
    }
}

/// 漏れがなければ、終了時にどこからも指されない領域は残らない。
fn check_leaks(source: &Path) {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let artifacts = directory.path().join("artifacts");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--keep-artifacts"])
        .arg(&artifacts)
        .arg(source)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
    let output = Command::new("leaks")
        .args(["--atExit", "--"])
        .arg(artifacts.join("program"))
        .output()
        .expect("leaks を実行する");
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(
        report.contains(" 0 leaks for 0 total leaked bytes"),
        "{report}"
    );
}

#[test]
fn taking_a_value_back_releases_everything() {
    check_leaks(&fixture("repeat.reml"));
}

/// スレッドとロック、音声のコールバックを、C のコードなしで書ける。
#[test]
fn threads_locks_and_audio_callbacks_need_no_c_code() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/interop");
    for name in ["worker_threads", "audio_callback"] {
        let example = examples.join(name);
        let source = example.join("main.reml");
        let expected = std::fs::read_to_string(example.join("expected.stdout")).expect("期待値");
        for optimization in ["0", "2"] {
            let output = run(&source, optimization, &[]);
            assert_eq!(
                output.status.code(),
                Some(0),
                "O{optimization} {name}: {output:?}"
            );
            assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        }
        check_leaks(&source);
    }
}

#[test]
fn a_value_cannot_be_taken_twice() {
    for operation in ["take_held", "read_held"] {
        let output = run_source(
            &format!(
                "use std.interop.c.pointer as C\nfn main() -> int = unsafe {{\n  let state = C.hold(5)\n  let _ = C.take_held(state)\n  C.{operation}(state)\n}}\n"
            ),
            &[],
        );
        assert!(!output.status.success(), "{output:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains("may have been taken already"), "{error}");
    }
}

/// 利用者の効果は、関数の中で処理していれば預けられる。
#[test]
fn held_functions_must_handle_their_own_effects() {
    let run = |body: &str| {
        run_source(
            &format!(
                "use std.interop.c.pointer as C\neffect Ask : state {{\n  operation ask : Unit -> int\n}}\nfn work() -> int = perform Ask::ask(())\nfn make() -> fn() -> int = () => perform Ask::ask(())\nfn main() -> int = {{\n  {body}\n  (unsafe C.take_held(state))()\n}}\n"
            ),
            &["--experimental-effects"],
        )
    };
    let handled = run(
        "let state = C.hold(() => handle { perform Ask::ask(()) } with\n    handler Ask {\n      operation ask(resume) { resume(0) }\n      return value { value }\n    })",
    );
    assert!(handled.status.success(), "{handled:?}");
    for body in [
        "let state = C.hold(work)",
        "let state = C.hold(make())",
        "let state = C.hold(() => work() + 1)",
        "let ask = () => perform Ask::ask(())\n  let state = C.hold(ask)",
    ] {
        let output = run(body);
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && error.contains("ffi.contract.held_function_effect"),
            "{body}: {output:?}"
        );
    }
}
