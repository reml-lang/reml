//! 型引数やコレクションを通した `i32`、`u32`、`char` が、AOT の最適化段階によらず MIR 実行と一致することを公開 CLI で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::process::Command;

fn run(engine: &[&str], source: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine"])
        .args(engine)
        .args(["-c", source])
        .output()
        .expect("Reml のプログラムを実行する");
    assert!(output.status.success(), "{engine:?}: {output:?}");
    String::from_utf8(output.stdout).expect("標準出力は UTF-8")
}

fn assert_engines_agree(source: &str, expected: &str) {
    assert_eq!(run(&["mir"], source), expected, "mir");
    for optimization in ["0", "2"] {
        assert_eq!(
            run(&["aot", "--optimization", optimization], source),
            expected,
            "O{optimization}"
        );
    }
}

#[test]
fn generic_calls_and_closures_keep_the_value() {
    let mut expected = String::new();
    for value in ["-5", "2000000", "-2147483648", "2147483647"] {
        for _ in 0..2 {
            expected += &format!("i32 {value} {value} {value} {value}\n");
        }
    }
    for value in ["2000000", "4294967295"] {
        expected += &format!("u32 {value} {value} {value} {value} {value}\n");
    }
    for value in ["a", "λ", "😀"] {
        for _ in 0..2 {
            expected += &format!("char {value} {value} {value} {value}\n");
        }
    }
    assert_engines_agree(
        include_str!("fixtures/fixed_width_boxes/generic.reml"),
        &expected,
    );
}

#[test]
fn collections_display_and_equality_keep_the_value() {
    let mut expected = String::new();
    for value in ["-5", "2000000", "-2147483648", "2147483647"] {
        expected += &format!(
            "item {value}\nitem 7\nmapped {value}\n{value} {value} {value} b {value}\n\
             true false true false\nok {value}\nerr λ\n"
        );
    }
    for value in ["a", "λ", "😀"] {
        expected += &format!(
            "item {value}\nitem z\nmapped {value}\n{value} {value} {value}\n\
             true false true false\n"
        );
    }
    assert_engines_agree(
        include_str!("fixtures/fixed_width_boxes/collections.reml"),
        &expected,
    );
}
