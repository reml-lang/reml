//! Constructors that carry named records behave the same on every engine.
use std::process::Command;

const RECORD: &str = r#"
type Message = { code: string, text: string }
type T = | Ready(Message) | Empty
fn f(m: T) -> int = match m with | Ready(x) -> 42 | _ -> 1
fn main() -> int = f(Ready(Message { code: "a", text: "b" }))
"#;

const TUPLE: &str = r#"
type Message = { code: string, text: string }
type T = | Ready((Message, int)) | Empty
fn f(m: T) -> int = match m with | Ready((_, n)) -> n | _ -> 1
fn main() -> int = f(Ready((Message { code: "a", text: "b" }, 42)))
"#;

/// Exits with 42 when every case matches as expected, otherwise with the number of the case.
const FIELDS: &str = r#"
type Message = { text: string, code: string }
type Pair<A> = { left: A, right: A }
type Envelope = { message: Message, size: int }
type Event<T> =
  | One(Message)
  | Tagged((Message, Option<string>))
  | Nested(Envelope, int)
  | Both(Pair<T>)
  | Empty

fn read(event: Event<int>) -> string =
  match event with
  | One({ code: "skip", text }) -> "skipped"
  | One({ code, text }) -> code + text
  | Tagged(({ code, text }, Some(tag))) when text != "" -> code + tag
  | Tagged((message, _)) -> message.text + "!"
  | Nested({ message: { text, .. }, size: 2 }, 3) -> text
  | Nested(envelope, _) -> envelope.message.code
  | Both({ left: 1, right: 2 }) -> "both"
  | _ -> "-"

fn message(code: string, text: string) -> Message = Message { code: code, text: text }

fn main() -> int {
  if read(One(message("a" + "b", "c"))) != "abc" { return 1 }
  if read(One(message("sk" + "ip", "c"))) != "skipped" { return 2 }
  if read(Tagged((message("a", "b"), Some("t" + "g")))) != "atg" { return 3 }
  if read(Tagged((message("a", ""), Some("t")))) != "!" { return 4 }
  if read(Tagged((message("a", "b" + "c"), None))) != "bc!" { return 5 }
  if read(Nested(Envelope { message: message("a", "b" + "c"), size: 2 }, 3)) != "bc" { return 6 }
  if read(Nested(Envelope { message: message("a" + "d", "b"), size: 1 }, 3)) != "ad" { return 7 }
  if read(Both(Pair { left: 1, right: 2 })) != "both" { return 8 }
  if read(Empty) != "-" { return 9 }
  42
}
"#;

/// No expression builds the record, so its layout comes only from the declaration.
const UNBUILT: &str = r#"
type Message = { code: string, text: string }
type T = | Ready(Message) | Empty
fn f(m: T) -> int = match m with | Ready({ code, .. }) when code == "a" -> 1 | _ -> 42
fn main() -> int = f(Empty)
"#;

fn assert_runs(options: &[&str]) {
    for code in [RECORD, TUPLE, FIELDS, UNBUILT] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .arg("run")
            .args(options)
            .args(["--code", code])
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(42),
            "{options:?}: {code}\n{output:?}"
        );
    }
}

#[test]
fn record_payloads_match_on_the_interpreter() {
    assert_runs(&["--engine", "mir"]);
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn record_payloads_match_in_native_programs() {
    for backend in ["llvm", "cranelift"] {
        assert_runs(&["--engine", "aot", "--backend", backend]);
    }
}
