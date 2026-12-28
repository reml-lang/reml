//! 総称関数で C の領域を読み書きした値が、具体的な型の値と一致することを公開 CLI で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot"])
        .args(["--capability", "ffi", "--capability", "native"])
        .args(arguments)
        .output()
        .expect("Reml のプログラムを実行する")
}

/// `unsafe`、外部関数、ほかの制約、クロージャ、関数値、メソッド、再帰を含む関数も型ごとに複製する。
const FORMS: &str = r#"
use std.interop.c.pointer as C
extern "C" {
  @link_name("calloc") fn ints(count: u64, size: u64) -> CMutPtr<i64>;
  @link_name("calloc") fn reals(count: u64, size: u64) -> CMutPtr<f64>;
  fn abs(value: i32) -> i32;
}
trait Score { fn score(self) -> int }
impl Score for i64 { fn score(self) -> int = (self as int) * 2 }
trait Source { fn take<T: CValue>(self, address: CMutPtr<T>) -> T }
impl Source for i64 { fn take<T: CValue>(self, address: CMutPtr<T>) -> T = read(address) }
type Wrapped<T> = new { item: T }
impl<T> Score for Wrapped<T> where T: Score { fn score(self) -> int = self.item.score() + 1 }
type Held<T> = new { at: CMutPtr<T> }
impl<T> Held<T> where T: CValue { fn get(self) -> T = unsafe C.load_unchecked(self.at) }

type Counted<T> = new { at: CMutPtr<T>, count: int }
impl<T> Counted<T> where T: CValue { fn last(self) -> T = unsafe C.load_unchecked(C.offset(self.at, self.count - 1)) }

fn read<T: CValue>(address: CMutPtr<T>) -> T = unsafe C.load_unchecked(address)
unsafe fn external<T: CValue>(address: CMutPtr<T>) -> T = unsafe { let _ = abs(-1); C.load_unchecked(address) }
unsafe fn twice<T: CValue>(address: CMutPtr<T>, value: T) -> (T, T) = unsafe {
  C.store_unchecked(address, value)
  C.store_unchecked(address, value)
  (value, C.load_unchecked(address))
}
fn delayed<T: CValue>(address: CMutPtr<T>) -> () -> T = () => read(address)
fn reader<T: CValue>() -> (CMutPtr<T>) -> T = address => unsafe C.load_unchecked(address)
fn many<T: CValue>(address: CMutPtr<T>, left: int) -> T = if left == 0 { read(address) } else { many(address, left - 1) }
fn total<T: Score + CValue>(address: CMutPtr<T>) -> int = read(address).score()
fn score<S: Score>(value: S) -> int = value.score()
fn wrapped<T: Score + CValue>(address: CMutPtr<T>) -> int = score(Wrapped({ item: read(address) }))
fn taken<S: Source>(source: S, address: CMutPtr<f64>) -> f64 = source.take(address)
fn change<T: CValue>(address: CMutPtr<T>, by: (T) -> T) -> () = unsafe C.store_unchecked(address, by(read(address)))
fn doubled<T: Add + CValue>(address: CMutPtr<T>) -> T = read(address) + read(address)

fn main() -> int = unsafe {
  let whole = ints(1, 8)
  let real = reals(1, 8)
  if twice(whole, 21) != (21, 21) { return 1 }
  if twice(real, 1.5) != (1.5, 1.5) { return 2 }
  if external(whole) != 21 || external(real) != 1.5 { return 3 }
  if delayed(whole)() != 21 || delayed(real)() != 1.5 { return 4 }
  let get: (CMutPtr<i64>) -> i64 = reader()
  if get(whole) != 21 { return 5 }
  let value: (CMutPtr<f64>) -> f64 = read
  if value(real) != 1.5 { return 6 }
  if Held({ at: whole }).get() != 21 || Held({ at: real }).get() != 1.5 { return 7 }
  if Counted({ at: whole, count: 1 }).last() != 21 || Counted({ at: real, count: 1 }).last() != 1.5 { return 14 }
  if many(whole, 3) != 21 || many(real, 3) != 1.5 { return 8 }
  if total(whole) != 42 { return 9 }
  if doubled(whole) != 42 || doubled(real) != 3.0 { return 10 }
  if wrapped(whole) != 43 { return 11 }
  let source: i64 = 0
  if taken(source, real) != 1.5 { return 12 }
  change(whole, x => x + 1)
  if read(whole) != 22 { return 13 }
  0
}
"#;

#[test]
fn generic_functions_access_c_memory_like_concrete_ones() {
    let case = path("../../spec/boundaries/cases/ffi/generic-pointer-access.reml");
    let offset = path("../../spec/boundaries/cases/ffi/pointer-offset-cast.reml");
    let moves = path("tests/fixtures/pointer_access/moves.reml");
    let modules = path("tests/fixtures/pointer_access/modules");
    for optimization in ["0", "2"] {
        for input in [
            vec![case.to_str().unwrap()],
            vec![offset.to_str().unwrap()],
            vec![moves.to_str().unwrap()],
            vec![modules.to_str().unwrap()],
            vec!["-c", FORMS],
        ] {
            let mut arguments = vec!["--optimization", optimization];
            arguments.extend(&input);
            let output = run(&arguments);
            assert_eq!(
                output.status.code(),
                Some(0),
                "O{optimization} {input:?}: {output:?}"
            );
        }
    }
}

/// 同じ番地を別々に求めても、値の中に入れても等しい。
#[test]
fn pointers_compare_by_address() {
    let case = path("../../spec/boundaries/cases/ffi/pointer-equality.reml");
    for optimization in ["0", "2"] {
        let output = run(&["--optimization", optimization, case.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
    }
}

/// 変数、引数、戻り値では番地のまま、値の中とクロージャでは箱に入れて、同じ番地を受け渡す。
#[test]
fn pointers_keep_their_address_across_boundaries() {
    for optimization in ["0", "2"] {
        for fixture in [
            "boundaries.reml",
            "nullable.reml",
            "tasks.reml",
            "loops.reml",
            "links.reml",
        ] {
            let case = path("tests/fixtures/pointer_access").join(fixture);
            let output = run(&["--optimization", optimization, case.to_str().unwrap()]);
            assert_eq!(
                output.status.code(),
                Some(0),
                "O{optimization} {fixture}: {output:?}"
            );
        }
    }
}

/// 移動と型変換を引数にする読み書きも、番地や `Option` に包んだ番地を受け渡すループも、箱を確保しない。
#[test]
fn computed_addresses_do_not_allocate() {
    // 型ごとに複製した関数は、最適化で呼び出し元に埋め込まれる前の IR で調べる。
    for (fixture, functions) in [
        (
            "moves.reml",
            [
                ("module.opt.ll", "@numbers("),
                ("module.opt.ll", "@fields("),
                ("module.opt.ll", "@bytes("),
                ("module.ll", "@__reml_specialized_"),
            ]
            .as_slice(),
        ),
        (
            "loops.reml",
            [("module.ll", "@walk("), ("module.ll", "@next(")].as_slice(),
        ),
        (
            "links.reml",
            [
                ("module.ll", "@following("),
                ("module.ll", "@link("),
                ("module.ll", "@walk("),
                ("module.ll", "@last("),
            ]
            .as_slice(),
        ),
    ] {
        let directory = tempfile::tempdir().expect("作業用ディレクトリ");
        let artifacts = directory.path().join("artifacts");
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["build", "--optimization", "2", "--keep-artifacts"])
            .arg(&artifacts)
            .arg(path("tests/fixtures/pointer_access").join(fixture))
            .output()
            .expect("Reml のプログラムをビルドする");
        assert!(output.status.success(), "{output:?}");
        for (file, function) in functions {
            let ir = std::fs::read_to_string(artifacts.join(file)).expect("LLVM IR を読む");
            let bodies = ir
                .split("\ndefine ")
                .filter(|part| {
                    let signature = part.lines().next().unwrap_or_default();
                    signature.contains(function)
                        && (*function != "@__reml_specialized_"
                            || signature.contains("double %value"))
                })
                .collect::<Vec<_>>();
            assert!(!bodies.is_empty(), "{function} の定義がない");
            for body in bodies {
                let body = body.split("\n}").next().unwrap_or(body);
                assert!(!body.contains("@mem_alloc"), "{function}:\n{body}");
                if fixture != "moves.reml" {
                    for counted in ["@inc_ref", "@dec_ref"] {
                        assert!(!body.contains(counted), "{function}:\n{body}");
                    }
                }
            }
        }
    }
}

#[test]
fn accesses_that_cannot_be_specialized_stop_the_build() {
    let source = r#"
extern "C" { fn calloc(count: u64, size: u64) -> CMutPtr<i64>; }
async fn read<T: CValue>(address: CMutPtr<T>) -> T = unsafe std.interop.c.pointer.load_unchecked(address)
async fn main() -> int = {
  let cell = unsafe calloc(1, 8)
  if await read(cell) == 0 { 0 } else { 3 }
}
"#;
    let offset = source
        .replace(
            ") -> T = unsafe std.interop.c.pointer.load_unchecked(address)",
            ") -> CMutPtr<T> = unsafe std.interop.c.pointer.offset_mut(address, 1)",
        )
        .replace(
            "if await read(cell) == 0 { 0 } else { 3 }",
            "let _ = await read(cell)\n  0",
        );
    assert_ne!(offset, source);
    for source in [source, &offset] {
        let output = run(&["-c", source]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("backend.c_pointer.generic_access_unsupported"),
            "{error}"
        );
    }
}
