//! Reml の関数を C の関数ポインタとして渡し、C から正しい値で呼び出せることを公開 CLI で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

const PRELUDE: &str = r#"use std.interop.c.function.FnPtr
extern "C" {
  fn apply(f: FnPtr<(i64,), i64>, value: i64) -> i64;
  fn on_threads(f: FnPtr<(i64,), i64>, threads: i64, count: i64, rounds: i64) -> i64;
  fn pass_null(f: FnPtr<(CMutPtr<i64>,), ()>);
  @link_name("call_of")
  fn required(s: Small, found: bool) -> FnPtr<(i64,), i64>;
}
struct Small { call: FnPtr<(i64,), i64>, data: i32 }
fn call(f: FnPtr<(i64,), i64>) -> i64 = unsafe f(21)
fn twice(value: i64) -> i64 = value * 2
fn fails(n: i64) -> i64 { if n > 2 { panic("callback failed") }; n + 1 }
fn store(target: CMutPtr<i64>) -> () { () }
"#;

struct Project(TempDir);

impl Project {
    fn new() -> Self {
        Self::with_main("src/main.reml")
    }

    fn with_main(main: &str) -> Self {
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extern_function_addresses");
        let project = tempfile::tempdir().expect("作業フォルダを作る");
        std::fs::create_dir(project.path().join("src")).expect("ソースの置き場所を作る");
        for (from, to) in [
            ("reml.toml", "reml.toml"),
            (main, "src/main.reml"),
            ("src/functions.reml", "src/functions.reml"),
        ] {
            std::fs::copy(fixture.join(from), project.path().join(to)).expect("例を写す");
        }
        let compiled = Command::new("clang")
            .arg("-c")
            .arg(fixture.join("probe.c"))
            .arg("-o")
            .arg(project.path().join("probe.o"))
            .status()
            .expect("clang を実行する");
        assert!(compiled.success());
        Self(project)
    }

    fn write(&self, file: &str, source: &str) {
        std::fs::write(self.0.path().join("src").join(file), source).expect("ソースを書く");
    }

    fn main(&self, body: &str) {
        self.write("main.reml", &format!("module main\n{PRELUDE}{body}"));
    }

    fn run(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(self.0.path())
            .args(["run", "--engine", "aot"])
            .args(["--capability", "ffi", "--capability", "native"])
            .args(arguments)
            .arg(".")
            .output()
            .expect("Reml のプログラムを実行する")
    }
}

/// 最適化の強さと、モジュールごとの分割コンパイルを組み合わせて、成功することを確かめる。
fn succeeds_with_every_build(project: &Project) {
    for optimization in ["0", "1", "2"] {
        // 保存先を指定すると、モジュールごとに分割してコンパイルする。
        for cache in [&[][..], &["--cache-dir", "cache"]] {
            let mut arguments = vec!["--optimization", optimization];
            arguments.extend(cache);
            let output = project.run(&arguments);
            assert_eq!(
                output.status.code(),
                Some(0),
                "O{optimization} {cache:?}: {output:?}"
            );
        }
    }
}

/// 全部の C の型、レジスタに入りきらない引数、再帰、番地の一致、別スレッドからの呼び出しを確かめる。
#[test]
fn c_calls_reml_functions_with_every_type() {
    succeeds_with_every_build(&Project::new());
}

/// `Option` と NULL、構造体の欄、C の領域、レコードやリスト、クロージャの捕捉と、メモリの量を確かめる。
#[test]
fn function_pointers_are_stored_like_c_pointers() {
    succeeds_with_every_build(&Project::with_main("src/storage.reml"));
}

/// 実行時に作った Objective-C のクラスのメソッドとして、`objc_msgSend` と通知センターから呼ぶ。
#[test]
fn objective_c_calls_reml_functions_as_methods() {
    succeeds_with_every_build(&Project::with_main("src/objective_c.reml"));
}

/// C にパニックを伝えることはできないので、理由を表示してプロセスを終える。
#[test]
fn a_panic_never_returns_to_c() {
    for (body, before, reason) in [
        ("let _ = unsafe apply(fails, 3)", "", "callback failed"),
        (
            "let _ = unsafe on_threads(fails, 1, 5, 1)",
            "",
            "callback failed",
        ),
        (
            "unsafe pass_null(store)",
            "",
            "C が関数 `main.store` の第1引数に NULL を渡しました",
        ),
        (
            "let _ = unsafe required(Small { call: fails, data: 1 as i32 }, false)",
            "",
            "FFI function pointer is null",
        ),
        // 外側のパニックの後始末からも、パニックしない関数は最後まで呼べる。
        (
            "defer { printf(\"defer {}\\n\", unsafe apply(fails, 1)) }; panic(\"outer\")",
            "defer 2\n",
            "outer",
        ),
    ] {
        let project = Project::new();
        project.main(&format!(
            "fn main() -> int {{ {body}; println(\"not reached\"); 0 }}"
        ));
        for optimization in ["0", "2"] {
            let output = project.run(&["--optimization", optimization]);
            assert_eq!(
                output.status.code(),
                Some(1),
                "O{optimization} {body}: {output:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                before,
                "{output:?}"
            );
            assert!(
                String::from_utf8_lossy(&output.stderr).contains(reason),
                "O{optimization} {body}: {output:?}"
            );
        }
    }
}

/// 渡す関数の中身や、渡す関数そのものを変えたら、保存した結果を使い回さない。
#[test]
fn cached_builds_follow_the_function() {
    let project = Project::new();
    let main = |name: &str| {
        project.write(
            "main.reml",
            &format!(
                "module main\nuse package.functions as Functions\n{PRELUDE}fn main() -> int {{ printf(\"{{}}\\n\", unsafe apply(Functions.{name}, 1)); 0 }}"
            ),
        );
    };
    for (added, name, expected) in [
        (1, "first", "2\n"),
        (2, "first", "3\n"),
        (2, "second", "101\n"),
        (1, "first", "2\n"),
    ] {
        project.write(
            "functions.reml",
            &format!(
                "module functions\npub fn first(value: i64) -> i64 = value + {added}\npub fn second(value: i64) -> i64 = value + 100\n"
            ),
        );
        main(name);
        let output = project.run(&["--cache-dir", "cache"]);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{name} + {added}: {output:?}"
        );
    }
}

/// 関数ポインタにできる位置と、できない値を確かめる。
#[test]
fn only_named_functions_become_pointers() {
    let project = Project::new();
    let cell = r#"@effect_stage("experimental")
@effect_realm("local")
effect Cell : state {
  operation take : () -> int
}
fn asks(value: i64) -> i64 = {
  let got = perform Cell::take(())
  value + (got as i64)
}
"#;
    for (body, expected) in [
        (
            r#"fn negate(value: i64) -> i64 = -value
fn pick(same: bool) -> FnPtr<(i64,), i64> = if same { twice } else { negate }
fn choose(n: int) -> FnPtr<(i64,), i64> {
  if n == 0 { return twice }
  match n with | 1 -> negate | _ -> twice
}
let shared: FnPtr<(i64,), i64> = twice
fn main() -> int {
  let block: FnPtr<(i64,), i64> = { twice }
  printf("{} {} {} {} {} {}\n", call(pick(true)), call(pick(false)), call(block), call(choose(0)), call(choose(1)), call(shared))
  0
}"#
            .to_owned(),
            Ok("42 -21 42 42 -21 42\n"),
        ),
        (
            format!(
                r#"{cell}fn handled(value: i64) -> i64 = {{
  let result = handle {{ let got = perform Cell::take(()); value + (got as i64) }} with
    handler Cell {{
      operation take(resume) {{ resume(100) }}
      return value {{ value }}
    }}
  result
}}
fn main() -> int {{ printf("{{}}\n", call(handled)); 0 }}"#
            ),
            Ok("121\n"),
        ),
        (
            format!("{cell}fn main() -> int = call(asks) as int"),
            Err("ffi.contract.function_pointer_effect"),
        ),
        (
            "fn main() -> int { let k: i64 = 3; call(v => v * k) as int }".into(),
            Err("ffi.contract.function_pointer_closure"),
        ),
        (
            "fn same<T>(value: T) -> T = value\nfn main() -> int = call(same) as int".into(),
            Err("ffi.contract.function_pointer_generic"),
        ),
        (
            r#"type Unary = FnPtr<(i64,), i64>
type Action = | Run(Unary) | Skip { fallback: Option<Unary> }
type Holder<T> = { value: T }
fn negate(value: i64) -> i64 = -value
fn same<T>(value: T) -> T = value
fn optional(f: Option<Unary>) -> i64 = match f with | Some(f) -> call(f) | .None -> 0
let table: List<Unary> = [twice, negate]
fn main() -> int {
  for action in [Run(twice), Skip { fallback: Some(negate) }, Skip { fallback: None }] {
    match action with | Run(f) -> printf("{} ", call(f)) | Skip { fallback } -> printf("{} ", optional(fallback))
  }
  let holder: Holder<Unary> = { value: negate }
  let names: Map<string, Unary> = {"twice": twice}
  let copy: List<Unary> = [twice, negate]
  let chosen: Option<Unary> = match table.len() with | 2 -> { Some(twice) } | _ -> None
  printf("{} {} {} {} {}\n", call(same(holder.value)), optional(names.get("twice")), optional(chosen), call(table[1]), table == copy)
  0
}"#
            .to_owned(),
            Ok("42 -21 0 -21 42 42 -21 true\n"),
        ),
        (
            "fn optional(f: Option<FnPtr<(i64,), i64>>) -> int = 0\nfn main() -> int { let k: i64 = 3; optional(Some(v => v * k)) }".into(),
            Err("ffi.contract.function_pointer_closure"),
        ),
        (
            "fn optional(f: Option<FnPtr<(i64,), i64>>) -> int = 0\nfn main() -> int { let f = Some(twice); optional(f) }".into(),
            Err("let f: FnPtr<...> = 関数名"),
        ),
        (
            "async fn later(value: i64) -> i64 = value\nfn main() -> int = call(later) as int".into(),
            Err("ffi.contract.function_pointer_async"),
        ),
        (
            "fn short(value: i32) -> i32 = value\nfn main() -> int = call(short) as int".into(),
            Err("type.mismatch"),
        ),
        (
            "fn text(value: string) -> i64 = 1\nfn main() -> int = call(text) as int".into(),
            Err("type.mismatch"),
        ),
        (
            "fn main() -> int { let f = twice; call(f) as int }".into(),
            Err("let f: FnPtr<...> = 関数名"),
        ),
        (
            "fn go(twice: fn(i64) -> i64) -> i64 = call(twice)\nfn main() -> int = go(v => v) as int"
                .into(),
            Err("type.mismatch"),
        ),
        (
            "fn noisy(value: i64) -> i64 { println(\"n\"); value }\nfn quiet() -> i64 !{ffi, unsafe} = call(noisy)\nfn main() -> int = quiet() as int"
                .into(),
            Err("effects.contract.mismatch"),
        ),
    ] {
        project.main(&body);
        let output = project.run(&["--experimental-effects"]);
        match expected {
            Ok(expected) => assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                expected,
                "{body}: {output:?}"
            ),
            Err(code) => {
                assert_ne!(output.status.code(), Some(0), "{body}: {output:?}");
                assert!(
                    String::from_utf8_lossy(&output.stderr).contains(code),
                    "{body}: {output:?}"
                );
            }
        }
    }
}

/// `CallbackHandle` に登録した関数の効果も、登録した側に数える。
#[test]
fn registered_callbacks_count_their_effects() {
    let project = Project::new();
    for (callback, accepted) in [("calm", true), ("noisy", false)] {
        project.write(
            "main.reml",
            &format!(
                r#"module main
use std.interop.c.function.{{bind_fn_ptr, free_callback}}
use std.interop.c.dsl as Dsl
fn calm(value: f64) -> f64 = value
fn noisy(value: f64) -> f64 {{ println("n"); value }}
fn register() -> int !{{ffi, unsafe}} {{
  let signature = Dsl.fn_sig([Dsl.double], Dsl.double, false)
  match (unsafe bind_fn_ptr({callback}, signature, 0.0)) with
    | Ok(bound) -> {{ let _ = unsafe free_callback(bound); 0 }}
    | Err(_) -> 1
}}
fn main() -> int = register()
"#
            ),
        );
        let output = project.run(&[]);
        assert_eq!(output.status.code(), Some(!accepted as i32), "{output:?}");
        assert_eq!(
            !accepted,
            String::from_utf8_lossy(&output.stderr).contains("effects.contract.mismatch"),
            "{output:?}"
        );
    }
}

/// 中継を作れない経路では、理由を示して拒否する。
#[test]
fn unsupported_routes_are_diagnosed() {
    let project = Project::new();
    let source = project.0.path().join("address.reml");
    std::fs::write(
        &source,
        "use std.interop.c.function.FnPtr\nfn twice(value: i64) -> i64 = value * 2\nfn pointer() -> FnPtr<(i64,), i64> = twice\nfn main() -> int { let _ = pointer(); 0 }\n",
    )
    .expect("ソースを書く");
    let stored = project.0.path().join("stored.reml");
    let captured = project.0.path().join("captured.reml");
    for (path, body) in [
        (
            &stored,
            "let values: List<FnPtr<(i64,), i64>> = [labs]; values.len()",
        ),
        (
            &captured,
            "let f: FnPtr<(i64,), i64> = labs; let g = (n: i64) => unsafe f(n); g(0) as int",
        ),
    ] {
        std::fs::write(
            path,
            format!("use std.interop.c.function.FnPtr\nextern \"C\" {{ fn labs(value: i64) -> i64; }}\nfn main() -> int {{ {body} }}\n"),
        )
        .expect("ソースを書く");
    }
    let cranelift = &["run", "--engine", "aot", "--backend", "cranelift"][..];
    for (source, arguments, code) in [
        (
            &stored,
            cranelift,
            "集約値に入れた C の関数ポインタには LLVM AOT を指定してください",
        ),
        (
            &captured,
            cranelift,
            "クロージャに捕まえた C の関数ポインタには LLVM AOT を指定してください",
        ),
        (
            &source,
            cranelift,
            "Reml の関数を C の関数ポインタにするには LLVM AOT を指定してください",
        ),
        (
            &source,
            &["build", "--entry", "command", "--target", "wasm32-wasip2"],
            "target.wasm.function_address_unsupported",
        ),
        (&source, &["run", "--engine", "mir"], "execution.mir."),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(project.0.path())
            .args(arguments)
            .args(["--capability", "ffi", "--capability", "native"])
            .arg(source)
            .output()
            .expect("Reml を実行する");
        assert_ne!(output.status.code(), Some(0), "{arguments:?}: {output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(code),
            "{arguments:?}: {output:?}"
        );
    }
}
