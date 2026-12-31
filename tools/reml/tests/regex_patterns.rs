//! Regular expression patterns match the same inputs on every engine.
use std::process::{Command, Output};

/// Exits with 42 when every case matches as expected, otherwise with the number of the case.
const CASES: &str = r##"
type Ticket = | Ready((string, Option<string>)) | Empty

fn text(value: string) -> int =
  match value with
  | r"." -> 1
  | r"\d+" -> 2
  | r"(a+)+b|a+" -> 3
  | r"[ぁ-ん]+" -> 4
  | r"\w+ \bx\b" -> 5
  | r"(?i)é+" -> 6
  | r"\p{Katakana}{2,3}" -> 7
  | r"(?s)前.後" -> 8
  | r"" -> 9
  | _ -> 0

fn ticket(value: Ticket) -> int =
  match value with
  | Ready((r"票[0-9]+", Some(r"ok|ok!"))) -> 1
  | _ -> 0

fn main() -> int {
  let cases = [
    ("か", 1), ("\n", 0), ("12", 2), ("１２", 0),
    ("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 3), ("aab", 3), ("aabc", 0),
    ("ひらがな", 4), ("ひらガナ", 0), ("a_1 x", 5), ("か x", 0),
    ("éÉ", 6), ("カナ", 7), ("カナカナ", 0), ("前\n後", 8), ("前後ろ", 0), ("", 9)
  ]
  var index = 0
  while index < 17 {
    let (value, expected) = cases[index]
    if text(value) != expected { return index + 1 }
    index = index + 1
  }
  if ticket(Ready(("票12", Some("ok!")))) != 1 { return 30 }
  if ticket(Ready(("前票12", Some("ok")))) != 0 { return 31 }
  if ticket(Ready(("票12", None))) != 0 { return 32 }
  42
}
"##;

/// Patterns for `bytes` read single bytes. Patterns also apply to the fields of a record.
const BYTES_AND_RECORDS: &str = r##"
type Message = { code: string, text: string }

fn title(value: Option<Message>) -> string =
  match value with
  | Some({ code: r"票[0-9]+", text }) when text != "" -> text
  | _ -> "-"

fn raw(value: bytes) -> int =
  match value with
  | r"." -> 1
  | r"か|..." -> 2
  | r"\xE3.{5}" -> 3
  | _ -> 0

fn main() -> int {
  if raw(std.text.utf8.encode("a")) != 1 { return 1 }
  if raw(std.text.utf8.encode("か")) != 2 { return 2 }
  if raw(std.text.utf8.encode("かな")) != 3 { return 3 }
  if raw(std.text.utf8.encode("éé")) != 0 { return 4 }
  if title(Some(Message { code: "票12", text: "他" })) != "他" { return 5 }
  if title(Some(Message { code: "前票12", text: "他" })) != "-" { return 6 }
  42
}
"##;

fn run(options: &[&str], code: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .arg("run")
        .args(options)
        .args(["--code", code])
        .output()
        .unwrap()
}

#[test]
fn patterns_match_on_the_interpreter() {
    for code in [CASES, BYTES_AND_RECORDS] {
        let output = run(&["--engine", "mir"], code);
        assert_eq!(output.status.code(), Some(42), "{output:?}");
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn patterns_match_in_native_programs() {
    for (backend, code) in [
        ("llvm", CASES),
        ("llvm", BYTES_AND_RECORDS),
        ("cranelift", CASES),
    ] {
        let output = run(&["--engine", "aot", "--backend", backend], code);
        assert_eq!(output.status.code(), Some(42), "{backend}: {output:?}");
    }
}

#[test]
#[ignore = "LLVM 19とwasm-ldが必要"]
fn patterns_match_on_webassembly() {
    let code = r##"
fn text(value: string) -> int = match value with | r"(a+)+b|a+" -> 1 | r"[ぁ-ん]+" -> 2 | _ -> 0
fn main() -> int = text("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa") * 10 + text("ひらがな") + text("x")
"##;
    for target in [
        &["wasm32-unknown-unknown"][..],
        &["wasm32-wasip2", "--entry", "command"],
    ] {
        let mut options = vec!["--engine", "aot", "--target"];
        options.extend(target);
        let output = run(&options, code);
        assert_eq!(output.status.code(), Some(12), "{target:?}: {output:?}");
    }
}

#[test]
fn unusable_patterns_are_rejected_before_running() {
    for (pattern, code) in [
        ("[a-z", "pattern.regex.invalid_syntax"),
        ("a{3,2}", "pattern.regex.invalid_syntax"),
        (r"(a)\1", "pattern.regex.unsupported_feature"),
        ("a(?=b)", "pattern.regex.unsupported_feature"),
        ("(?<!a)b", "pattern.regex.unsupported_feature"),
        ("a{70000}", "pattern.regex.too_large"),
        (r"\p{L}{1,16}", "pattern.regex.too_large"),
    ] {
        let program =
            format!("fn main() -> int = match \"abc\" with | r\"{pattern}\" -> 1 | _ -> 0\n");
        for engine in ["mir", "aot"] {
            let output = run(&["--engine", engine], &program);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{pattern}: {stderr}");
            assert!(stderr.contains(code), "{pattern}: {stderr}");
        }
    }
}
