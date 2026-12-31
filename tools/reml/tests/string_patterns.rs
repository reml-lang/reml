//! String literal patterns and comparisons give the same results on every engine.
use std::process::{Command, Output};

const LITERAL: &str = r#"fn main() -> int = match "abc" with | "abc" -> 42 | _ -> 1"#;

/// Exits with 42 when every case matches as expected, otherwise with the number of the case.
const CASES: &str = r#"
fn text(value: string) -> int =
  match value with
  | "" -> 1
  | "ab" -> 2
  | "abc" -> 3
  | "票" -> 4
  | _ -> 0

fn boxed(value: Option<string>) -> int =
  match value with
  | Some("abc") -> 1
  | Some(_) -> 2
  | None -> 3

fn main() -> int {
  if text("") != 1 { return 1 }
  if text("ab") != 2 { return 2 }
  if text("a" + "bc") != 3 { return 3 }
  if text("票") != 4 { return 4 }
  if text("abd") != 0 { return 5 }
  if text("abcd") != 0 { return 6 }
  if boxed(Some("ab" + "c")) != 1 { return 7 }
  if boxed(Some("abd")) != 2 { return 8 }
  if boxed(None) != 3 { return 9 }
  42
}
"#;

/// Strings compare by their UTF-8 bytes, and a prefix sorts first.
const COMPARISONS: &str = r#"
fn order(left: string, right: string) -> int =
  if left < right then 1 else if left > right then 3 else 2

fn main() -> int {
  if order("abc", "ab" + "c") != 2 { return 1 }
  if order("", "") != 2 { return 2 }
  if order("", "a") != 1 { return 3 }
  if order("abc", "ab") != 3 { return 4 }
  if order("abc", "abd") != 1 { return 5 }
  if order("b", "abc") != 3 { return 6 }
  if order("z", "票") != 1 { return 7 }
  if order("票", "a") != 3 { return 8 }
  if "abc" == "abd" { return 9 }
  if "abc" != "ab" + "c" { return 10 }
  if !("ab" <= "ab") || !("ab" >= "ab") { return 11 }
  if "b" <= "a" || "a" >= "b" { return 12 }
  42
}
"#;

fn assert_matches(options: &[&str]) {
    for code in [LITERAL, CASES, COMPARISONS] {
        let output: Output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .arg("run")
            .args(options)
            .args(["--code", code])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(42), "{options:?}: {output:?}");
    }
}

#[test]
fn strings_match_on_the_interpreter() {
    assert_matches(&["--engine", "mir"]);
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn strings_match_in_native_programs() {
    assert_matches(&["--engine", "aot"]);
}

#[test]
#[ignore = "LLVM 19とwasm-ldが必要"]
fn strings_match_on_webassembly() {
    assert_matches(&["--engine", "aot", "--target", "wasm32-unknown-unknown"]);
    assert_matches(&[
        "--engine",
        "aot",
        "--target",
        "wasm32-wasip2",
        "--entry",
        "command",
    ]);
}
