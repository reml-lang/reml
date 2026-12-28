//! 総称関数の中で調べた型引数の大きさが、具体的な型で調べた値と一致することを公開 CLI で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

fn run(engine: &str, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", engine])
        .args(["--capability", "ffi", "--capability", "native"])
        .args(arguments)
        .output()
        .expect("Reml のプログラムを実行する")
}

/// 複製できない `unsafe`、`T: Copy`、関数値、再帰、ループも、表から読んだ大きさで一致させる。
const FORWARDED: &str = r#"
struct Large { a: i64, b: i64, c: i64, d: i64, e: i64 }
fn plain<T>(value: T) -> MemorySize = type(MemoryLayout<T>).size
fn copied<T: Copy>(value: T) -> MemorySize = type(MemoryLayout<T>).stride
fn through_value<T>(value: T) -> MemorySize { let measure: (T) -> MemorySize = plain; measure(value) }
fn returned<T>() -> (T) -> MemorySize = value => type(MemoryLayout<T>).size
fn second<A, B>(a: A, b: B) -> (MemorySize, MemorySize) = (type(MemoryLayout<A>).size, type(MemoryLayout<B>).size)
fn swapped<A, B>(a: A, b: B) -> (MemorySize, MemorySize) = second(b, a)
fn count<T>(value: T, left: int) -> MemorySize = if left == 0 { type(MemoryLayout<T>).size } else { count(value, left - 1) }
unsafe fn probe<T: Copy>(value: T) -> MemorySize {
  let _ = std.interop.c.raw.addr_of(value)
  type(MemoryLayout<T>).size
}
unsafe fn measured<T>(value: T) -> MemorySize = type(MemoryLayout<T>).stride
unsafe fn repeated<T: Copy>(value: T) -> MemorySize {
  var last = type(MemoryLayout<T>).size
  var n = 0
  while n < 1000000 { last = type(MemoryLayout<T>).stride; n = n + 1 }
  last
}
fn main() -> int {
  let small: i16 = 1
  let real: f32 = 1.0
  let large = Large { a: 1, b: 2, c: 3, d: 4, e: 5 }
  let two = type(MemoryLayout<i16>).size
  let four = type(MemoryLayout<f32>).size
  if plain(large) != type(MemoryLayout<Large>).size { return 1 }
  if copied(small) != two { return 2 }
  if through_value(real) != four { return 3 }
  if returned()(small) != two { return 4 }
  if swapped(small, real) != (four, two) { return 5 }
  if count(real, 3) != four { return 6 }
  if unsafe probe(large) != type(MemoryLayout<Large>).size { return 7 }
  if unsafe repeated(small) != two { return 8 }
  let pointer: Option<CPtr<i64>> = std.interop.c.pointer.null()
  if unsafe measured(pointer) != type(MemoryLayout<CPtr<i64>>).stride { return 9 }
  if returned()(pointer) != type(MemoryLayout<CPtr<i64>>).size { return 10 }
  if unsafe measured("text") != type(MemoryLayout<string>).stride { return 11 }
  0
}
"#;

#[test]
fn type_parameter_layouts_match_concrete_types() {
    let case = path("../../spec/values/cases/core/runtime/generic-memory-layout-ok.reml");
    let modules = path("tests/fixtures/memory_layout/modules");
    for optimization in ["0", "2"] {
        for input in [
            vec![case.to_str().unwrap()],
            vec![modules.to_str().unwrap()],
            vec!["-c", FORWARDED],
        ] {
            let mut arguments = vec!["--optimization", optimization];
            arguments.extend(&input);
            let output = run("aot", &arguments);
            assert_eq!(
                output.status.code(),
                Some(0),
                "O{optimization} {input:?}: {output:?}"
            );
        }
    }
}

#[test]
fn types_without_a_memory_layout_are_not_measured_as_pointers() {
    for (body, message) in [
        (
            "fn plain<T>(value: T) -> MemorySize = type(MemoryLayout<T>).size\n\
             fn relay<T>(value: T) -> MemorySize = plain(value)\n\
             fn main() -> int = if relay((1, 2)) == type(MemoryLayout<i64>).size { 0 } else { 3 }",
            "backend.memory_layout.type_unsupported",
        ),
        (
            "fn width<T>() -> MemorySize = type(MemoryLayout<T>).size\n\
             fn main() -> int = if width() == type(MemoryLayout<i64>).size { 0 } else { 3 }",
            "型引数が決まりません",
        ),
        (
            "fn returned<T>() -> (T) -> MemorySize = value => type(MemoryLayout<T>).size\n\
             fn main() -> int {\n  let measure = returned()\n  \
             if measure((1, 2)) == type(MemoryLayout<i64>).size { 0 } else { 3 }\n}",
            "the type argument has no memory layout to measure",
        ),
    ] {
        let output = run("aot", &["-c", body]);
        assert_eq!(output.status.code(), Some(1), "{body}: {output:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn mir_execution_explains_that_type_parameter_layouts_need_aot() {
    let source = "fn width<T>(value: T) -> MemorySize = type(MemoryLayout<T>).size\n\
                  fn main() -> int = if width(1) == type(MemoryLayout<i64>).size { 0 } else { 3 }";
    let output = run("mir", &["-c", source]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains("execution.mir.layout_type_unsupported"),
        "{error}"
    );
    assert!(error.contains("型引数の大きさは MIR 実行では"), "{error}");
}
