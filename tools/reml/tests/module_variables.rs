//! モジュール直下の `var` への代入が、その後の参照から見えることを公開 CLI で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::process::Command;

fn check(source: &str, status: i32, stdout: &str) {
    for engine in [
        &["mir"][..],
        &["aot", "--optimization", "0"],
        &["aot", "--optimization", "2"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--timeout-ms", "60000", "--engine"])
            .args(engine)
            .args(["-c", source])
            .output()
            .expect("Reml のプログラムを実行する");
        assert_eq!(
            output.status.code(),
            Some(status),
            "{engine:?} {source}: {output:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            stdout,
            "{engine:?} {source}"
        );
    }
}

#[test]
fn scalars_keep_assigned_values() {
    check(
        r#"
var left = 2
var small: i32 = 1
var byte: u8 = 250
var real: f64 = 1.5
var letter = 'a'
var ready = false
fn step() -> int { left = left - 1; left }
fn main() -> int {
  println("{step()} {step()} {left}")
  small = small * 3
  byte = byte + 5
  real = real * 2.0
  letter = 'b'
  ready = !ready
  println("{small} {byte} {real} {letter} {ready}")
  left
}
"#,
        0,
        "1 0 0\n3 255 3 b true\n",
    );
}

/// 代入の前に読んだ値は、読んだ側が使い終わるまで残る。
#[test]
fn values_read_before_an_assignment_stay_alive() {
    check(
        r#"
use std.collections.list
type Tree = | Leaf | Node(int, Tree)
struct Point { x: int, y: int }
var name = "a"
var items: List<int> = [1]
var pair = { a: 1, b: "s" }
var point = Point { x: 1, y: 2 }
var chosen: Option<string> = .None
var tree = Leaf
var change: (int) -> int = x => x + 1
var cells: int[3] = [1, 2, 3]
fn grow(before: string) -> string { name = name + "x"; before + name }
fn size(before: List<int>) -> int { items = list.push_back(items, 100); before.len() }
fn swap(before: { a: int, b: string }) -> string { pair = { a: 3, b: "u" }; before.b + pair.b }
fn main() -> int {
  println(grow(name))
  println(name + grow(name))
  let old = name
  name = name
  name = "z"
  println(old + name)
  println("{size(items)} {items.len()} {swap(pair)}")
  point = Point { x: 5, y: 6 }
  chosen = Some("v")
  tree = Node(1, tree)
  tree = Node(2, tree)
  change = x => x + 10
  cells = [4, 5, 6]
  println(match chosen with | Some(v) -> v | .None -> "none")
  println(match tree with | Node(a, Node(b, _)) -> "{a}{b}" | _ -> "?")
  println("{point.x} {change(1)} {cells[1]}")
  0
}
"#,
        0,
        "aax\naxaxaxx\naxxz\n1 2 su\nv\n21\n5 11 5\n",
    );
}

#[test]
fn closures_defers_and_shadowing_names() {
    check(
        r#"
var n = 0
var g = 10
fn add(n: int) -> int { g = g + n; g }
fn local() -> int { var n = 100; n = n + 1; n }
fn main() -> int {
  let raise = (k: int) => { n = n + k }
  raise(2)
  raise(3)
  defer { println("{n} {g}") }
  println("{local()} {add(2)}")
  n = n + 1
  n
}
"#,
        6,
        "101 12\n6 12\n",
    );
}

/// 複数のタスクが同じ変数を読み書きしても、解放した値を使わない。
#[test]
fn tasks_share_the_variable() {
    check(
        r#"
var text = "0"
var total = 0
fn main() -> int {
  let first = spawn async { var i = 0; while i < 5000 { text = "a{i}"; i = i + 1 }; 0 }
  let second = spawn async { var i = 0; while i < 5000 { let now = text; total = total + now.len() - now.len(); i = i + 1 }; 0 }
  let _ = join first
  let _ = join second
  println(text)
  total
}
"#,
        0,
        "a4999\n",
    );
}

/// 同じ関数の別のブロックに同名の局所変数があっても、クロージャはモジュールの宣言を指す。
#[test]
fn closures_refer_to_the_module_beside_same_named_locals() {
    check(
        r#"
var n = 0
var name = "a"
fn size() -> int { 3 }
fn main() -> int {
  let raise = (k: int) => { n = n + k }
  let twice = () => { let once = () => raise(1); once(); once() }
  let read = () => n
  let count = () => size()
  let task = spawn async { name = name + "b"; name }
  println(match join task with | Ok(text) -> text | Err(_) -> "failed")
  raise(2)
  twice()
  { var n = 100; let shown = () => n; n = n + 1; println("{shown()} {n}") }
  { let size = 7; let name = "inner"; println("{size} {name}") }
  println("{read()} {n} {count()} {name}")
  let n = 40
  let last = () => n
  println("{last()} {read()}")
  0
}
"#,
        0,
        "ab\n100 101\n7 inner\n4 4 3 ab\n40 4\n",
    );
}

/// 局所の `var` への代入は、同名のモジュール変数があっても拒否する。
#[test]
fn closures_cannot_assign_same_named_local_variables() {
    let source =
        "var n = 0\nfn main() -> int { { var n = 9; let set = () => { n = 2 }; set() }; n }";
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "mir", "-c", source])
        .output()
        .expect("Reml のプログラムを実行する");
    assert!(!output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("typeck.lambda.capture_mut_unsupported"),
        "{output:?}"
    );
}
