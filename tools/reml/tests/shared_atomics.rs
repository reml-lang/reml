//! `Atomic<T>` を、値、タスクからの同時の変更、生成される命令、メモリの使用量で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/shared_atomics")
        .join(name)
}

/// MIR は一つのスレッドで動く。値を箱に入れない C のポインタは使えない。
fn check_on_mir(name: &str, expected: &str) {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "mir", "--mir-max-steps", "20000000"])
        .arg(fixture(name))
        .output()
        .expect("Reml のプログラムを実行する");
    assert_eq!(output.status.code(), Some(0), "{name}: {output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected, "{name}");
}

fn check(name: &str, optimization: &str, extra: &[&str], expected: &str) {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", "--optimization", optimization])
        .args(["--capability", "ffi", "--capability", "native"])
        .args(extra)
        .arg(fixture(name))
        .output()
        .expect("Reml のプログラムを実行する");
    assert_eq!(
        output.status.code(),
        Some(0),
        "O{optimization} {name}: {output:?}"
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
}

fn build(name: &str, artifacts: &Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--optimization", "0", "--keep-artifacts"])
        .arg(artifacts)
        .arg(fixture(name))
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn every_kind_of_value_can_be_shared() {
    for optimization in ["0", "2"] {
        check("values.reml", optimization, &[], "");
    }
}

#[test]
fn generic_functions_work_across_modules() {
    let cache = tempfile::tempdir().expect("キャッシュ用ディレクトリ");
    let cache = ["--cache-dir", cache.path().to_str().unwrap()];
    check("modules", "0", &[], "");
    check("modules", "2", &cache, "");
    check("modules", "2", &cache, "");
}

/// 加算、交換、比較交換、ロックで守った変更が、タスクの間で失われない。
#[test]
fn updates_from_tasks_are_not_lost() {
    for optimization in ["0", "2"] {
        check(
            "tasks.reml",
            optimization,
            &[],
            "4 240000 80000 80000 80000\n",
        );
    }
}

/// 読んだ値を変数に束ねても、変数のデバッグ情報が正しい型になる。
#[test]
fn captured_atomics_can_be_read_into_variables() {
    for optimization in ["0", "2"] {
        check("captured.reml", optimization, &[], "3 6 true\n");
    }
}

/// 総称関数の中でも整数を型の幅で折り返し、待つループの間にほかのタスクが進む。
#[test]
fn the_mir_engine_reads_and_updates_shared_values() {
    let expected = "250 4 250 | -128 127 -128\n-9223372036854775808 1 6\n200 true\n";
    check_on_mir("engines.reml", expected);
    for optimization in ["0", "2"] {
        check("engines.reml", optimization, &[], expected);
    }
    check_on_mir("captured.reml", "3 6 true\n");
}

/// 値と順序を箱に入れず、`Atomic<T>` の箱を直接読み書きする。
#[test]
fn operations_become_instructions() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let artifacts = directory.path().join("artifacts");
    build("tasks.reml", &artifacts);
    let ir = std::fs::read_to_string(artifacts.join("module.ll")).expect("LLVM IR を読む");
    let work = ir
        .split("\ndefine ")
        .find(|part| part.lines().next().unwrap_or_default().contains("@work("))
        .and_then(|part| part.split("\n}").next())
        .unwrap_or_else(|| panic!("work の定義がない:\n{ir}"));
    for instruction in [
        "atomicrmw add ptr",
        "atomicrmw xchg ptr",
        " monotonic monotonic, align 8",
        " acquire monotonic, align 1",
        "store atomic i8 %",
        " release, align 1",
    ] {
        assert!(work.contains(instruction), "{instruction}:\n{work}");
    }
    for allocation in ["@mem_alloc", "@reml_adt_new"] {
        assert!(!work.contains(allocation), "{allocation}:\n{work}");
    }
}

/// 漏れがなければ、終了時にどこからも指されない領域は残らない。
#[test]
fn dropping_shared_values_releases_everything() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let artifacts = directory.path().join("artifacts");
    build("repeat.reml", &artifacts);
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
