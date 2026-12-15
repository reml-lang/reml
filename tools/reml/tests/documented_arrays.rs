//! 配列の規則と標準 API の本文にある完全な例を、公開 CLI で実行する。
use std::process::Command;

fn check(document: &str, source: &str, status: i32, stdout: &str) {
    let block = format!("```reml\n{source}```");
    assert!(document.contains(&block), "本文の例と入力が異なります");
    let result = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "mir", "--code", source])
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(status),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8(result.stdout)
            .unwrap()
            .replace("\r\n", "\n"),
        stdout
    );
}

#[test]
fn nested_array_write() {
    check(
        include_str!("../../../spec/values/values-and-types.md"),
        include_str!("../../../spec/values/cases/arrays/nested_write.reml"),
        42,
        "",
    );
}

#[test]
fn fixed_array_map() {
    check(
        include_str!("../../../libraries/std/collections/reference.md"),
        include_str!("../../../libraries/std/collections/tests/examples/fixed_map.reml"),
        0,
        "6\n",
    );
}
