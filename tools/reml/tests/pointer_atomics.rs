//! C の領域のアトミック操作を、値、スレッドの競合、総称関数、生成した命令で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/pointer_atomics")
        .join(name)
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

#[test]
fn every_supported_type_keeps_its_value() {
    for optimization in ["0", "2"] {
        check("values.reml", optimization, &[], "");
    }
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

/// 加算、交換、比較交換、ロックで守った普通の加算が失われず、受け渡した値も見える。
#[test]
fn concurrent_updates_are_not_lost() {
    for optimization in ["0", "2"] {
        check(
            "threads.reml",
            optimization,
            &[],
            "480000 160000 160000 160000\n",
        );
    }
}

/// 値と順序を箱に入れず、メモリ順序を命令に反映する。
#[test]
fn operations_become_instructions_without_allocation() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let artifacts = directory.path().join("artifacts");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--optimization", "0", "--keep-artifacts"])
        .arg(&artifacts)
        .arg(fixture("values.reml"))
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
    let ir = std::fs::read_to_string(artifacts.join("module.ll")).expect("LLVM IR を読む");
    for (function, instructions) in [
        (
            "@check_i64(",
            [
                " release, align 8",
                "atomicrmw add ptr",
                " acq_rel, align 8",
                "atomicrmw xchg ptr",
                " acq_rel acquire, align 8",
                " seq_cst monotonic, align 8",
            ]
            .as_slice(),
        ),
        ("@check_bool(", &["load atomic i8", " monotonic, align 1"]),
        (
            "@check_addresses(",
            &["atomicrmw xchg ptr", "load atomic ptr"],
        ),
    ] {
        let body = ir
            .split("\ndefine ")
            .find(|part| part.lines().next().unwrap_or_default().contains(function))
            .and_then(|part| part.split("\n}").next())
            .unwrap_or_else(|| panic!("{function} の定義がない"));
        for instruction in instructions {
            assert!(body.contains(instruction), "{instruction}:\n{body}");
        }
        for allocation in ["@mem_alloc", "@reml_adt_new"] {
            assert!(!body.contains(allocation), "{function}:\n{body}");
        }
    }
}
