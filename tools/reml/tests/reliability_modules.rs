use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const LONG_ARRAY_COPIES: &str = concat!(
    "0 100\n",
    "0.5 100 0.5 19\n",
    "0.5 7 7\n",
    "false 8 true false\n",
    "0 101 101 8 8 291\n",
    "1 1 2 101 1 21\n",
    "2 101 3 1 1 292\n",
    "3 3 4 101 3 61\n",
    "61 1000\n",
    "n2\n",
    "3 190\n",
    "n5\n",
    "n0\n",
    "0 5 19 17 18.5\n",
    "n1\n",
    "1 6 19 18 18.5\n",
    "n2\n",
    "2 7 19 19 18.5\n",
    "85 255 238 -4800 -inf -16.25\n",
    "0 190 50 1\n",
    "4 5 101\n",
    "9\n",
);

#[test]
fn list_items_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "list_items.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"0\nsource\n2\n5\n", "{engine}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn integer_bit_operations_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "integer_bit_operations.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn branch_operands_and_aggregates_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "branch_operands_and_aggregates.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            result.stdout, b"9 9 5\n1.5 0 1.5 1.5\n10 n=a n=b 2\n1 2 7 0.5 z 200\n3 4 250 6 3\n",
            "{engine}"
        );
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn float_remainder_and_tangent_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "float_remainder_and_tangent.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            result.stdout,
            b"1.5 1.5 -1.5 1.5 3\n5.5 0.5 1.5 1.5 0.5 2.75\ntrue false false 5.5\n0 true true\nfalse\n",
            "{engine}"
        );
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

/// 恒等式と、Python の倍精度で計算した値との比較。許容差は fixture に書いた 1e-12。
#[test]
fn linear_algebra_identities_hold_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "linear_algebra.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        let output = String::from_utf8_lossy(&result.stdout);
        assert_eq!(output.lines().count(), 42, "{engine}: {output}");
        assert!(
            output.lines().all(|line| line.starts_with("ok ")),
            "{engine}: {output}"
        );
    }
}

/// 再公開した標準モジュールの関数と、既定の引数の中だけで使う関数は、除かれずに動く。
#[test]
fn reexported_and_default_argument_uses_of_standard_modules_run() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "linear_reexport", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"10\n", "{engine}: {result:?}");
    }
}

/// 標準モジュールの使わない関数は `build` の MIR に残らず、利用者の関数は使わなくても残る。
#[test]
fn unused_standard_module_functions_are_left_out_of_builds() {
    let cases = [
        ("toml_import", "use std.encode.toml\nfn main() -> int { 0 }\n", "", 0..=0),
        (
            "toml_and_own_values",
            "use std.encode.toml\nlet first: string = \"a\" + \"b\"\nlet second: string = first + \"c\"\nfn unused() -> int { 1 }\nfn main() -> int { println(second); 0 }\n",
            "abc\n",
            0..=0,
        ),
        (
            "operators",
            "use std.math.linear.vec3\nfn main() -> int { println(format(\"{}\", (vec3(0, 1, 2) * 2.0 + vec3(0, 1, 0)).length)); 0 }\n",
            "5\n",
            4..=12,
        ),
    ];
    std::thread::scope(|scope| {
        for (name, source, stdout, expected) in &cases {
            for optimization in ["0", "2"] {
                scope.spawn(move || {
                    let folder = tempfile::tempdir().expect("temporary folder");
                    let program = folder.path().join("main.reml");
                    std::fs::write(&program, source).expect("write program");
                    let artifacts = folder.path().join("artifacts");
                    let build = Command::new(env!("CARGO_BIN_EXE_reml"))
                        .args(["build", "--optimization", optimization, "--keep-artifacts"])
                        .args([&artifacts, &program])
                        .output()
                        .expect("build program");
                    assert!(build.status.success(), "{name} {optimization}: {build:?}");
                    let run = Command::new(artifacts.join("program"))
                        .output()
                        .expect("run program");
                    assert_eq!(run.status.code(), Some(0), "{name} {optimization}: {run:?}");
                    assert_eq!(String::from_utf8_lossy(&run.stdout), *stdout, "{name}");
                    let mir: serde_json::Value = serde_json::from_slice(
                        &std::fs::read(artifacts.join("module.mir.json")).expect("read MIR"),
                    )
                    .expect("parse MIR");
                    let functions = mir["functions"].as_array().expect("MIR functions");
                    let names = functions
                        .iter()
                        .filter_map(|function| function["name"].as_str())
                        .collect::<Vec<_>>();
                    let standard = names.iter().filter(|name| name.contains("root.std.")).count();
                    assert!(expected.contains(&standard), "{name}: {names:?}");
                    assert_eq!(
                        source.contains("fn unused"),
                        names.iter().any(|name| name.ends_with("unused")),
                        "{name}: {names:?}"
                    );
                });
            }
        }
    });
}

/// 既定の本体と既定式は、書いたモジュールの非公開の名前を使える。
#[test]
fn default_bodies_use_private_names_of_their_module() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "default_bodies", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            "main q1~q1 <q1~q1> <(q1,q1)~(q1,q1)> (i6,i6)~(i6,i6)\n42 83 <i9> <q1> <z>\n<b(q1,q1)~b(q1,q1)> <b(i3,i3)~b(i3,i3)> bi1~bi1 ~10 ~2\n",
            "{engine}"
        );
    }
}

/// メソッド自身の制約は、宣言したモジュールの名前で解決し、辞書で渡す。
#[test]
fn bounds_of_trait_methods_cross_project_modules() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "method_bounds", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            "1003 1007 1996 256\n7 -24 -712 519\n2036 3952 732 1672\n-21 44 853 -8 11\n",
            "{engine}"
        );
    }
}

/// 型引数ごとの辞書と、辞書で選んだ値へ続けて使う辞書が、別々の小さい `struct` を指す。
#[test]
fn method_bounds_select_implementations_on_aot() {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot"])
        .arg(repository_root().join("spec/values/cases/core/runtime/method-bound-ok.reml"))
        .output()
        .expect("AOT を起動する");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "24 84 49 189\n420 2104 421 7 50\n"
    );
}

/// `Vec3` をフィールドに持つ型を、モジュールをまたいで使う。
#[test]
fn linear_types_cross_project_modules_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "linear_scene", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            "57 2 1 5\n",
            "{engine}"
        );
    }
}

#[test]
fn math_float_functions_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "math_float_functions.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            concat!(
                "2 3 3 0.5\n",
                "-3 -2 -3 0.5\n",
                "0 1 0 0.25\n",
                "-1 -0 -0 0.75\n",
                "3 3 3 0\n",
                "true true true true\n",
                "true true false false\n",
                "true true\n",
                "true true true true\n",
                "false false false\n",
                "true true true\n",
                "1 3 -3 -1\n",
                "0 true true true\n",
                "true true 1\n",
                "true 180 -1.5707963267948966 true\n",
                "1.5 5 true 1\n",
                "2 1 0 1\n",
                "1000\n",
            ),
            "{engine}"
        );
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn math_functions_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "math_functions.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            "1 2.718281828459045 0 true\n\
             3 nonpositive base base\n\
             nonfinite nonfinite nonpositive\n\
             3 0.5 -8 true 4\n\
             -0+ -0+\n\
             true true -2\n\
             18446744073709551615 0\n\
             true 0\n",
            "{engine}"
        );
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn math_pow_failures_panic_after_cleanup_on_mir_and_aot() {
    let directory = tempfile::tempdir().expect("べき乗の失敗を試験する領域");
    for (index, (ty, base, exponent, message)) in [
        ("int", "2", "64", "integer overflow"),
        ("uint", "2", "64", "integer overflow"),
        ("int", "2", "-1", "negative integer exponent"),
        ("int", "1", "4294967296", "integer overflow"),
    ]
    .into_iter()
    .enumerate()
    {
        let source = directory.path().join(format!("pow_failure_{index}.reml"));
        std::fs::write(
            &source,
            format!(
                r#"use std.math as Math
fn power(base: {ty}, exponent: {ty}) -> {ty} = Math.pow(base, exponent)
fn main() -> int {{
  defer println("cleanup")
  let _ = println("{{power({base}, {exponent})}}")
  let _ = println("after")
  0
}}
"#
            ),
        )
        .expect("べき乗の失敗入力");
        for engine in ["mir", "aot"] {
            let result = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine])
                .arg(&source)
                .output()
                .expect("reml の起動");
            assert!(!result.status.success(), "{engine}: {result:?}");
            assert_eq!(result.stdout, b"cleanup\n", "{engine}: {result:?}");
            assert!(
                String::from_utf8_lossy(&result.stderr).contains(message),
                "{engine}: {result:?}"
            );
        }
    }
}

#[test]
fn complex_numbers_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "complex_numbers.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            result.stdout, b"im\nre\nleft\nright\n-6 + 22i\nsamples\n",
            "{engine}"
        );
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn complex_mixed_arithmetic_and_math_scalars_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "math_scalars.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"complex\nreal\nreal\ncomplex\n", "{engine}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn math_abs_minimum_integer_panics_on_mir_and_aot() {
    let directory = tempfile::tempdir().expect("絶対値の失敗を試験する領域");
    let source = directory.path().join("abs_overflow.reml");
    std::fs::write(
        &source,
        r#"use std.math as Math
fn magnitude(value: int) -> int = Math.abs(value)
fn main() -> int {
  defer println("cleanup")
  let _ = magnitude(-9223372036854775808)
  let _ = println("after")
  0
}
"#,
    )
    .expect("最小整数の試験入力を書き込む");
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("最小整数の絶対値を実行する");
        assert!(!result.status.success(), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"cleanup\n", "{engine}: {result:?}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            stderr.contains("execution.program.panic"),
            "{engine}: {stderr}"
        );
        assert!(stderr.contains("integer overflow"), "{engine}: {stderr}");
    }
}

#[test]
fn argument_principle_counts_zeros_on_mir_and_aot() {
    let example = repository_root().join("docs/examples/numerics/argument_principle/main.reml");
    let expected = concat!(
        "半径 0.5 の零点数 = 0\n",
        "半径 1.0 の零点数は判定できません\n",
        "半径 1.7 の零点数 = 2\n",
        "半径 2.0 の零点数は判定できません\n",
        "半径 3.5 の零点数 = 3\n",
    );
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&example)
            .output()
            .expect("偏角の原理の例を実行する");
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, expected.as_bytes(), "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn user_operators_keep_order_and_ownership_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "operators", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"-20 -20 -10\n", "{engine}: {result:?}");

        let result = run_project(&repository, "operator_branches.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            result.stdout,
            concat!(
                "eval 1\neval 2\nadd 2 1\n",
                "eval 3\neval 4\nadd 3 4\neval 5\nadd 7 5\n",
                "3 3 12 1 2 ab ab!\n",
            )
            .as_bytes(),
            "{engine}: {result:?}"
        );
    }
}

#[test]
fn generic_operators_match_on_mir_and_aot() {
    let repository = repository_root();
    for (project, stdout) in [
        // 別のモジュールの汎用関数に、呼び出し側で宣言した型を渡す。
        ("generic_operators", "3 3 aa 6 aa\n3 1.5 9 3\n"),
        (
            "generic_operator_control.reml",
            "120\n2 2.25 -2\nxx xxx 5\n15 xx\nxx xx x\n",
        ),
        (
            "generic_operator_complex.reml",
            "4 + 1i 3 + 8i -11 - 2i 5 + 3i 5 3.375\n",
        ),
        ("trait_dictionary_types.reml", "3 3 3.5 abc\n"),
        (
            "../../../../../../spec/values/cases/core/runtime/operator-bound-ok.reml",
            "3 3.5 ab 4\n10 abab 4\n1.5 3\n-3 -2.5 -2 2 2.25\n42 aa 4\n3 2 30\n6 aab 6\n6 aab 6\n8 aa 3 2\n3 ab 7 ba\n2\n",
        ),
    ] {
        for engine in ["mir", "aot"] {
            let result = run_project(&repository, project, engine);
            assert_eq!(result.status.code(), Some(0), "{project} {engine}: {result:?}");
            assert_eq!(
                String::from_utf8_lossy(&result.stdout),
                stdout,
                "{project} {engine}: {result:?}"
            );
        }
    }
}

#[test]
fn inclusive_integer_ranges_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "inclusive_integer_ranges.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"start\nend\nlast\n", "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn nested_match_payloads_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "nested_match_payloads.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn complex_newton_matches_on_mir_and_aot() {
    let example = repository_root().join("docs/examples/numerics/complex_newton/main.reml");
    let expected = concat!(
        "2 + 0i → (1.0000000000, 0.0000000000)（6 回）\n",
        "-0.5 + 1i → (-0.5000000000, 0.8660254038)（4 回）\n",
        "-0.5 - 1i → (-0.5000000000, -0.8660254038)（4 回）\n",
        "0 + 0i（上限 30 回）→ 導関数がゼロです\n",
        "2 + 0i（上限 1 回）→ 反復上限に達しました\n",
    );
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&example)
            .output()
            .expect("複素数のニュートン法の例を実行する");
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, expected.as_bytes(), "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn discrete_fourier_transform_matches_on_mir_and_aot() {
    let example =
        repository_root().join("docs/examples/numerics/discrete_fourier_transform/main.reml");
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&example)
            .output()
            .expect("離散フーリエ変換の例を実行する");
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
        let stdout = std::str::from_utf8(&result.stdout).expect("DFT の出力");
        let expected = [(10.0, 0.0), (-2.0, 2.0), (-2.0, 0.0), (-2.0, -2.0)];
        assert_eq!(stdout.lines().count(), expected.len(), "{engine}");
        for (k, (line, (re, im))) in stdout.lines().zip(expected).enumerate() {
            let (actual_re, actual_im) = line
                .strip_prefix(&format!("X[{k}] = ("))
                .and_then(|tail| tail.strip_suffix(')'))
                .and_then(|parts| parts.split_once(", "))
                .expect("添字・実部・虚部を含む DFT の出力");
            assert_eq!(actual_re.parse::<f64>().unwrap(), re, "{engine}: {line}");
            assert_eq!(actual_im.parse::<f64>().unwrap(), im, "{engine}: {line}");
        }
    }
}

#[test]
fn borrowed_tuple_slices_and_copy_tuples_work_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "borrowed_tuple_slice.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

/// 文や呼び出しが多い関数でも、AOT のラベル名が LLVM の上限を超えない。
#[test]
fn long_functions_build_and_match_on_mir_and_aot() {
    const STATEMENTS: usize = 400;
    const CALLS: usize = 150;
    const DEFERS: usize = 12;
    let mut source =
        String::from("fn inc(x: int) -> int = x + 1\n\nfn steps() -> int {\n  var s = 0\n");
    for i in 0..DEFERS {
        source += &format!(
            "  defer println(\"d{i}\")\n  if s % 2 == 0 {{ s += {i} }} else {{ s += 1 }}\n"
        );
        source += "  for j in 0..3 {\n    if j == 1 { continue }\n    s += inc(j)\n  }\n";
    }
    source += "  s\n}\n\nfn main() -> int {\n  let x0 = 1\n";
    for i in 1..STATEMENTS {
        source += &format!("  let x{i} = x{} + 1\n", i - 1);
    }
    let calls = (0..CALLS).map(|i| format!("inc({i})")).collect::<Vec<_>>();
    source += &format!("  let list = [{}]\n", calls.join(", "));
    source += &format!("  let total = {}\n", calls.join(" + "));
    source += &format!(
        "  let last = list[{}]\n  let r = steps()\n  let _ = println(\"{{x{}}} {{last}} {{total}} {{r}}\")\n  0\n}}\n",
        CALLS - 1,
        STATEMENTS - 1,
    );
    let steps = (0..DEFERS as i64).fold(0, |s, i| s + if s % 2 == 0 { i } else { 1 } + 4);
    let mut expected = (0..DEFERS)
        .rev()
        .map(|i| format!("d{i}\n"))
        .collect::<String>();
    expected += &format!("{STATEMENTS} {CALLS} {} {steps}\n", CALLS * (CALLS + 1) / 2);

    let temporary = tempfile::tempdir().expect("長い関数の試験領域");
    let file = temporary.path().join("long_function.reml");
    std::fs::write(&file, source).expect("長い関数の入力を書き込む");
    let file = file.to_str().expect("UTF-8 の試験用パス");
    for engine in ["mir", "aot"] {
        let result = run_project(&repository_root(), file, engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            expected,
            "{engine}"
        );
    }
}

/// 括弧と `if` の入れ子で処理時間が倍々に増えず、深い式でもスタックを使い切らない。
#[test]
fn deeply_nested_expressions_match_on_mir_and_aot() {
    const NESTING: usize = 40;
    const CALLS: usize = 200;
    let nest = |core: &str, wrap: &dyn Fn(usize, String) -> String| {
        (0..NESTING).fold(core.to_owned(), |inner, i| wrap(i, inner))
    };
    let source = format!(
        "fn inc(x: int) -> int = x + 1\n\nfn main() -> int {{\n  let a = {}\n  let b = {}\n  let c = {}{}{}\n  var d = 0\n  {}\n  let _ = println(\"{{a}} {{b}} {{c}} {{d}}\")\n  0\n}}\n",
        nest("1", &|i, inner| format!("({i} + {inner})")),
        nest("1", &|i, inner| format!("(if a > {i} then {inner} else 0)")),
        "inc(".repeat(CALLS),
        "0",
        ")".repeat(CALLS),
        nest("d += 1", &|_, inner| format!("if d >= 0 {{ d += 1\n {inner} }}")),
    );
    let expected = format!(
        "{} 1 {CALLS} {}\n",
        NESTING * (NESTING - 1) / 2 + 1,
        NESTING + 1
    );
    let temporary = tempfile::tempdir().expect("深い式の試験領域");
    let file = temporary.path().join("deep_expression.reml");
    std::fs::write(&file, source).expect("深い式の入力を書き込む");
    let file = file.to_str().expect("UTF-8 の試験用パス");
    for engine in ["mir", "aot"] {
        let result = run_project(&repository_root(), file, engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            expected,
            "{engine}"
        );
    }
}

/// 操作ごとに標準 API の契約データを読み直すと、MIR の実行時間の上限を超える回数を繰り返す。
#[test]
fn buffer_access_loop_finishes_on_mir_and_aot() {
    let expected = (0..12000).map(|i| i % 7 + 2).sum::<i64>();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository_root(), "buffer_access_loop.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout),
            format!("{expected}\n"),
            "{engine}"
        );
    }
}

#[test]
fn copy_aggregates_stay_independent_on_mir_and_aot() {
    let repository = repository_root();
    for (fixture, stdout) in [
        (
            "aggregate_copy_storage.reml",
            "14 4002\n2 1 1 -1\n1 2\n3 -2\n3 6 1\n6 3\n3 0\n",
        ),
        // 同じフィールドを繰り返し返しても、元の値が中身を失わない。
        (
            "aggregate_field_return.reml",
            concat!(
                "1 3.5 1.5 4 7 3 11\n1.5 4.5 6 2 9 plain0\n",
                "1 3.5 1.5 4 7 3 11\n1.5 4.5 6 2 9 plain1\n",
                "1 3.5 1.5 4 7 3 11\n1.5 4.5 6 2 9 plain2\n",
            ),
        ),
        (
            "../../../../../../spec/values/cases/core/runtime/aggregate-copy-ok.reml",
            "1 11 11\n14\n7 2 2\n4 4\n3\n",
        ),
        (
            "../../../../../../spec/values/cases/core/runtime/integer-literal-as-float-ok.reml",
            "1,1,2 -1,2,3 3 1\n1 -0.5 2 true false 0.25\n1 2 1 2 5 6\n1 4 -inf 0\n3 6 int float\n0 4503599627370496\n",
        ),
        (
            "../../../../../../spec/values/cases/core/runtime/array-repeat-ok.reml",
            "1 1 0 2\n0 5 0\n1.5 2.5 255 7 true\n60.5 6 3.5 q true\n",
        ),
        (
            "../../../../../../spec/values/cases/core/runtime/float-grid-write-ok.reml",
            "0.5 4.25 42 1\n3 4 6\n",
        ),
        (
            "../../../../../../spec/source/cases/core/lines/leading-variant-ok.reml",
            "3 7 4 3\n",
        ),
        (
            // 途中の `return` の値は、外側の期待型に合わせない。
            "literal_expected_type.reml",
            "300 2\n7 8\n",
        ),
        // 長い配列でもビルドが終わる。値のまま渡すと LLVM が落ちていた長さ。
        ("array_repeat_long.reml", "2.5 true\n"),
        ("long_array_literal.reml", "8386560 4095\n"),
        ("long_array_copies.reml", LONG_ARRAY_COPIES),
        // 写しを4つ置くとスタックを使い切る長さ。右辺が左辺の変数を書き換える比較も含む。
        (
            "long_array_equality.reml",
            "same true\nchanged on the right false\nafter false\ncall true\nmixed true\n\
             floats true\nlast true\n",
        ),
        (
            "series_statistics.reml",
            include_str!("fixtures/reliability/modules/series_statistics.stdout"),
        ),
        (
            "tuple_bindings.reml",
            "left\nright\n2.5 1.5\n6 false\n1 5\ndropped\nz 7 nested 0.25 4\n9 4 -1\n",
        ),
        (
            "member_defaults.reml",
            "n7/3 n7 <3> mesh/2 n5/2\n3 1 0\n3\n",
        ),
        ("tuple_results.reml", "500 1.5 7 0 1 3 w500 4\n"),
        ("long_array_parameters.reml", "1.5 1.5 0.5 0.5 1.5 2.5\n"),
        (
            "small_struct_values.reml",
            concat!(
                "V(3) <-3,-4> <9,8> <2,2> <1,0>\n3 11 12\n<12,16>\n<21,4>\n",
                "<-3,-4>\nnone\ntrue false\n<-1.125,-1>\n<-3.125,-1>\n",
            ),
        ),
        (
            "small_struct_nesting.reml",
            concat!(
                "<1,2>\n<0,2> 4 <2,2> <2,2>\nnm <1,2> nm <2,2>\n255 200 -3 true 1.5\n",
                "<2,2> <1,2> 2 true true\ntrue false\n<1,2><1,2><2,2><1,2>\n",
            ),
        ),
        ("small_struct_tasks.reml", "<8,4>\n<3,4>\n"),
        ("small_struct_modules", "3 7/0.5\n5 3.5\n21/0.5 6\n"),
        ("same_struct_names", "211 3 2 2\n"),
        (
            "struct_array_fields.reml",
            "21 42 12 8\n7 4 4 6\ntrue false\n1 6\n9 3\n",
        ),
        ("destructured_ownership.reml", "571 0\n"),
        (
            "generic_sum_ownership.reml",
            concat!(
                "7 b5 a5c5b5b5 01230123x b5a5b5ma5 w7v7w5v5 a5l5z5z5ra5a5 a5b5a5b5a5u true\n",
                "4 b2 a2a2b2t 01230123x b2a2b2ma2 e2e2 a2l2z2z2ra2a2 a2b2a2b2a2u true\n",
                "0\n",
            ),
        ),
        (
            "standard_name_sums.reml",
            "p5p5p5p6p8 c5c7c5c7c9 6 r5r5r6i5i5h5h5 0\n",
        ),
        ("standard_name_modules", "i1i1 b2b2 r3r3 p4p4 i1i1r3 b2b2b2b2\n"),
        ("imported_record_fields", "i1 3 i78 i45 i67\n"),
        (
            "destructured_closures.reml",
            include_str!("fixtures/reliability/modules/destructured_closures.stdout"),
        ),
    ] {
        for engine in ["mir", "aot"] {
            let result = run_project(&repository, fixture, engine);
            assert_eq!(
                result.status.code(),
                Some(0),
                "{fixture} {engine}: {result:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&result.stdout),
                stdout,
                "{fixture} {engine}: {result:?}"
            );
        }
    }
}

#[test]
fn struct_array_field_index_is_checked_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "struct_array_bounds.reml", engine);
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"6\n", "{engine}: {result:?}");
        assert!(
            stderr.contains("array index is out of range"),
            "{engine}: {stderr}"
        );
    }
}

#[test]
fn capability_functions_link_with_standard_modules_on_mir_and_aot() {
    let fixture = repository_root()
        .join("tools/reml/tests/fixtures/reliability/modules/linked_capability.reml");
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--capability", "io.fs.read"])
            .arg(&fixture)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"14\n", "{engine}: {result:?}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn destructured_values_are_released_on_aot() {
    assert_resident_memory_is_bounded("destructured_ownership");
}

#[cfg(target_os = "macos")]
#[test]
fn generic_sum_values_are_released_on_aot() {
    assert_resident_memory_is_bounded("generic_sum_ownership");
}

#[cfg(target_os = "macos")]
#[test]
fn sums_named_like_standard_owners_are_released_on_aot() {
    assert_resident_memory_is_bounded("standard_name_sums");
}

#[cfg(target_os = "macos")]
#[test]
fn records_named_by_an_alias_are_released_on_aot() {
    assert_resident_memory_is_bounded("record_alias_ownership");
}

#[cfg(target_os = "macos")]
#[test]
fn functions_lent_to_shared_receivers_are_released_on_aot() {
    assert_resident_memory_is_bounded("function_receiver_ownership");
}

/// 値が残ると、繰り返しの回数に比例して常駐メモリが増える。
#[cfg(target_os = "macos")]
fn assert_resident_memory_is_bounded(name: &str) {
    let fixtures = repository_root().join("tools/reml/tests/fixtures/reliability/modules");
    let source = std::fs::read_to_string(fixtures.join(format!("{name}.reml"))).unwrap();
    assert_eq!(source.matches("0..200 ").count(), 1);
    let work = std::env::temp_dir().join(format!("reml-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let app = work.join(format!("{name}.reml"));
    std::fs::write(&app, source.replace("0..200 ", "0..50000 ")).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--engine", "aot"])
        .arg(&app)
        .current_dir(&work)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let result = Command::new("/usr/bin/time")
        .arg("-l")
        .arg(work.join(format!("build/reml/{name}/native/program")))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
    std::fs::remove_dir_all(work).unwrap();
    assert_eq!(result.status.code(), Some(0), "{stderr}");
    let resident: usize = stderr
        .lines()
        .find(|line| line.contains("maximum resident set size"))
        .and_then(|line| line.split_whitespace().next()?.parse().ok())
        .unwrap();
    // 1回に1個の文字列が残るだけでも、2 MiB を超えて増える。
    assert!(resident < 16 << 20, "常駐メモリ {resident} バイト");
}

#[test]
fn borrowed_tuple_slice_rejects_non_copy_members() {
    let temporary = tempfile::tempdir().expect("タプルの型検査領域");
    for ty in [
        "(float, string)",
        "(float, (int, Buffer<int>))",
        "{ x: float, name: string }",
        "{ inner: { items: List<int> } }",
        "{ run: fn(int) -> int }",
        "[string; 2]",
        "Option<int>",
    ] {
        let source = temporary.path().join("non_copy.reml");
        std::fs::write(
            &source,
            format!("type alias Item = {ty}\nfn inspect(items: &Item[]) {{\n  for _ in items do ()\n}}\n"),
        )
        .expect("Copy の型検査入力を書く");
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(&source)
            .output()
            .expect("コピーできないタプルの診断を得る");
        assert!(!result.status.success(), "{ty}: {result:?}");
        let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("診断 JSON");
        let codes = report["diagnostics"].as_array().expect("診断の一覧");
        assert!(
            codes
                .iter()
                .any(|entry| entry["code"] == "typeclass.obligation.missing"),
            "{ty}: {codes:?}"
        );
    }
}

#[test]
fn gradient_descent_line_fit_matches_on_mir_and_aot() {
    let example =
        repository_root().join("docs/examples/numerics/gradient_descent_line_fit/main.reml");
    let expected = "初期 MSE = 32.6520\ny = 1.9500x + 1.1000\n最終 MSE = 0.0470\n";
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&example)
            .output()
            .expect("勾配降下法で直線を当てはめる例を実行する");
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, expected.as_bytes(), "{engine}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn arrays_that_cannot_fit_on_the_stack_are_reported_by_aot() {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", "-c"])
        .arg("fn main() -> int {\n  let a = [1; 1200000]\n  a[0] - 1\n}\n")
        .output()
        .expect("Reml のプログラムを実行する");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{output:?}");
    assert!(
        stderr.contains("backend.stack.arrays_too_large"),
        "{stderr}"
    );
    assert!(stderr.contains("関数 `main`"), "{stderr}");
}

#[test]
fn fixed_array_map_and_callback_arguments_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "fixed_array_map.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"1\n2\n3\n", "{engine}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn fixed_array_map_stops_at_a_panicking_callback() {
    let directory = tempfile::tempdir().expect("固定長配列の試験領域");
    let source = directory.path().join("map_panic.reml");
    std::fs::write(
        &source,
        r#"use std.collections.array as Array

fn convert(n: int) -> int {
  defer println("callback")
  let _ = println("{n}")
  4 / (n - 2)
}

fn main() -> int {
  defer println("caller")
  let values = Array.map([1, 2, 3], convert)
  let _ = println("after")
  values[0]
}
"#,
    )
    .expect("変換中に停止する試験入力を書き込む");
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("変換中に停止する Array.map を実行する");
        assert!(!result.status.success(), "{engine}: {result:?}");
        assert_eq!(
            result.stdout, b"1\ncallback\n2\ncallback\ncaller\n",
            "{engine}"
        );
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            stderr.contains("execution.program.panic"),
            "{engine}: {stderr}"
        );
        assert!(stderr.contains("division by zero"), "{engine}: {stderr}");
    }
}

#[test]
fn fixed_array_map_rejects_invalid_types() {
    let directory = tempfile::tempdir().expect("固定長配列の型検査領域");
    for (name, body, diagnostic) in [
        (
            "buffer",
            "let _ = Array.map([1, *], value => value)",
            "type.array_map.argument",
        ),
        (
            "length",
            "let _: int[3] = Array.map([1, 2], value => value)",
            "type.mismatch",
        ),
        (
            "callback",
            "let _ = Array.map([1, 2], fn(value: char) = value)",
            "type.mismatch",
        ),
        (
            "unapplied",
            "let transform = Array.map",
            "type.array_map.requires_call",
        ),
    ] {
        let source = directory.path().join(format!("{name}.reml"));
        std::fs::write(
            &source,
            format!("use std.collections.array as Array\nfn main() -> int {{\n  {body}\n  0\n}}\n"),
        )
        .expect("配列変換の型検査入力を書き込む");
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(&source)
            .output()
            .expect("配列変換への不正な入力を型検査する");
        assert!(!result.status.success(), "{name}: {result:?}");
        let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("診断 JSON");
        let diagnostics = report["diagnostics"].as_array().expect("診断の一覧");
        let codes = diagnostics
            .iter()
            .filter_map(|entry| entry["code"].as_str())
            .collect::<Vec<_>>();
        assert!(codes.contains(&diagnostic), "{name}: {codes:?}");
    }
}

#[test]
fn constant_range_patterns_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        for fixture in ["constant_range_patterns.reml", "imported_range_bound"] {
            let result = run_project(&repository, fixture, engine);
            assert_eq!(
                result.status.code(),
                Some(0),
                "{engine} {fixture}: {result:?}"
            );
            assert!(result.stdout.is_empty(), "{engine} {fixture}: {result:?}");
            assert!(result.stderr.is_empty(), "{engine} {fixture}: {result:?}");
        }
    }
}

#[test]
fn constant_range_patterns_reject_invalid_bounds() {
    let directory = tempfile::tempdir().expect("範囲パターンの試験領域");
    for (name, declaration, local, bound, diagnostic) in [
        (
            "runtime",
            "const limit: int = 3",
            "  let limit = 3\n",
            "1..=limit",
            "pattern.range.bound_not_constant",
        ),
        (
            "type",
            "const LIMIT: char = 'z'",
            "",
            "1..=LIMIT",
            "pattern.range.type_mismatch",
        ),
        (
            "inverted",
            "const LIMIT: int = 3",
            "",
            "4..=LIMIT",
            "pattern.range.bound_inverted",
        ),
        (
            "unresolved",
            "",
            "",
            "1..=MISSING",
            "pattern.range.bound_not_constant",
        ),
    ] {
        let source = directory.path().join(format!("{name}.reml"));
        std::fs::write(&source, format!(
            "{declaration}\nfn main() -> int {{\n{local}  match 2 with\n  | {bound} -> 1\n  | _ -> 0\n}}\n"
        )).expect("範囲パターンの試験入力を書き込む");
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(&source)
            .output()
            .expect("範囲パターンの境界を型検査する");
        assert!(!result.status.success(), "{name}: {result:?}");
        let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("診断 JSON");
        let diagnostics = report["diagnostics"].as_array().expect("診断の一覧");
        let codes = diagnostics
            .iter()
            .filter_map(|entry| entry["code"].as_str())
            .collect::<Vec<_>>();
        assert!(codes.contains(&diagnostic), "{name}: {codes:?}");
    }
}

#[test]
fn fibonacci_matrix_matches_on_mir_and_aot() {
    let example = repository_root().join("docs/examples/numerics/fibonacci_matrix/main.reml");
    let expected = concat!(
        "F(0) = 0\nF(1) = 1\nF(2) = 1\nF(10) = 55\nF(20) = 6765\n",
        "F(50) = 12586269025\nF(92) = 7540113804746346429\n",
        "F(93) は int の計算範囲外です\n",
    );
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&example)
            .output()
            .expect("行列累乗でフィボナッチ数を求める例を実行する");
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, expected.as_bytes(), "{engine}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn integral_image_matches_on_mir_and_llvm_aot() {
    let repository = repository_root();
    let example = repository.join("docs/examples/numerics/integral_image/main.reml");
    let expected = concat!(
        "画像全体 = 78\n",
        "中央下の 2×2 = 34\n",
        "左上の 2×2 = 14\n",
        "空の範囲 = 0\n",
        "画像外の範囲 = 無効\n",
    );
    for engine in ["mir", "aot"] {
        let record = run_project(&repository, "borrowed_integral_record.reml", engine);
        assert_eq!(record.status.code(), Some(0), "{engine}: {record:?}");
        assert!(
            record.stdout.is_empty() && record.stderr.is_empty(),
            "{engine}: {record:?}"
        );

        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&example)
            .output()
            .expect("積分画像の例を実行する");
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, expected.as_bytes(), "{engine}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn integral_image_fixed_matrix_assignment_matches_on_mir_and_llvm_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "fixed_matrix_assignment.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"row\ncolumn\nvalue\n", "{engine}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn integral_image_fixed_matrix_rejects_out_of_bounds_writes_on_mir_and_llvm_aot() {
    let directory = tempfile::tempdir().expect("二次元配列の実行時範囲検査の試験領域");
    let source = directory.path().join("matrix_bounds.reml");
    let program = r#"
fn log(value: int) -> int {
  let _ = println("{value}")
  value
}

fn update(y: int, x: int) {
  var matrix = [[1, 2, 3], [4, 5, 6]]
  defer println("{matrix[0][0]} {matrix[1][2]}")
  matrix[log(y)][log(x)] = log(42)
}
"#;
    for (row, column) in [(2, 0), (0, 3), (-1, 1), (1, -1)] {
        std::fs::write(
            &source,
            format!("{program}\nfn main() -> int {{ update({row}, {column}); 0 }}\n"),
        )
        .expect("範囲外の添字の試験入力を書き込む");
        for engine in ["mir", "aot"] {
            let result = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug"])
                .arg(&source)
                .output()
                .expect("範囲外の添字で実行する");
            assert!(
                !result.status.success(),
                "{engine} ({row}, {column}): {result:?}"
            );
            assert_eq!(
                result.stdout,
                format!("{row}\n{column}\n42\n1 6\n").as_bytes(),
                "{engine}"
            );
            assert!(
                String::from_utf8_lossy(&result.stderr).contains("execution.program.panic"),
                "{engine}: {result:?}",
            );
        }
    }
}

#[test]
fn float_matrix_checks_runtime_bounds_before_writing() {
    let directory = tempfile::tempdir().expect("二次元の小数配列の試験領域");
    let source = directory.path().join("float_matrix.reml");
    for (row, column) in [(2, 0), (0, 3), (-1, 1), (1, -1)] {
        std::fs::write(
            &source,
            format!(
                "fn update(y: int, x: int) {{\n  var grid = [[1.5; 3]; 2]\n  \
                 defer println(\"{{grid[0][0]}} {{grid[1][2]}}\")\n  grid[y][x] = 9\n}}\n\
                 fn main() -> int {{ update({row}, {column}); 0 }}\n"
            ),
        )
        .expect("範囲外の添字の試験入力を書き込む");
        for engine in ["mir", "aot"] {
            let result = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug"])
                .arg(&source)
                .output()
                .expect("範囲外の添字で実行する");
            assert_eq!(result.stdout, b"1.5 1.5\n", "{engine}: {result:?}");
            assert!(
                String::from_utf8_lossy(&result.stderr).contains("execution.program.panic"),
                "{engine}: {result:?}",
            );
        }
    }
}

#[test]
fn array_repeat_and_integer_literals_reject_unsupported_forms() {
    let directory = tempfile::tempdir().expect("書き味の改善の型検査の試験領域");
    let source = directory.path().join("invalid.reml");
    for (input, expected) in [
        (
            "let a = [[\"x\"]; 2]",
            "language.collection.repeat_requires_copy",
        ),
        ("let a: List<int> = [0; 3]", "type.mismatch"),
        ("let a: int[4] = [0; 3]", "type.mismatch"),
        ("let a: float[2] = [n; 2]", "type.mismatch"),
        ("let a = [0; 1 + 2]", "parser.syntax.expected_tokens"),
        ("let a = [0; 3, 4]", "parser.syntax.expected_tokens"),
        ("let a = [0, 1; 3]", "parser.syntax.expected_tokens"),
        (
            "let a = [when true then 1; 3]",
            "parser.syntax.expected_tokens",
        ),
        ("let x: f32 = 16777217", "language.literal.integer_inexact"),
        (
            "let x: float = -9007199254740993",
            "language.literal.integer_inexact",
        ),
        ("let x: float = n", "type.mismatch"),
        ("let x: float = 2 ** 3", "type.mismatch"),
        ("let x = 2 * 3 * 0.5", "type.mismatch"),
        ("let x = [1, 1.0]", "type.mismatch"),
        ("let x: int = 1.0", "type.mismatch"),
        (
            "let m: float[2][2] = [[1; 2]; 2]; m[0][0] = 1",
            "language.collection.immutable_assignment",
        ),
    ] {
        std::fs::write(
            &source,
            format!("fn main() -> int {{ let n = 3; {input}; 0 }}\n"),
        )
        .expect("型検査の試験入力を書き込む");
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(&source)
            .output()
            .expect("型エラーを確認する");
        assert!(!result.status.success(), "{input}: {result:?}");
        let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("診断 JSON");
        let diagnostics = report["diagnostics"].as_array().expect("診断の一覧");
        assert!(
            diagnostics.iter().any(|entry| entry["code"] == expected),
            "{input}: {diagnostics:?}",
        );
    }
}

#[test]
fn integral_image_rejects_invalid_borrows_and_fixed_matrix_writes() {
    let directory = tempfile::tempdir().expect("積分画像の型検査の試験領域");
    let source = directory.path().join("invalid.reml");
    for (input, expected) in [
        (
            "fn f(image: &Image) -> &int[*] = image.sums",
            "ownership.storage.borrow_escape",
        ),
        (
            "fn f(image: &Image) { let read = fn(i: int) = image.sums[i] }",
            "ownership.storage.borrow_escape",
        ),
        (
            "fn f(image: &Image) { match image with | {sums} -> { let _ = sums } }",
            "ownership.storage.borrow_escape",
        ),
        (
            "fn f({sums}: &Image) { let _ = sums }",
            "ownership.storage.borrow_escape",
        ),
        (
            "fn f(image: &Image) { image.sums[0] = 42 }",
            "type.mismatch",
        ),
        (
            "fn f() { let a = [[1, 2], [3, 4]]; a[0][1] = 42 }",
            "language.collection.immutable_assignment",
        ),
        (
            "fn f(a: &int[2][2]) { a[0][1] = 42 }",
            "language.collection.immutable_assignment",
        ),
        (
            "fn f() { var a = [[1, 2], [3, 4]]; a[2][0] = 42 }",
            "language.collection.index_out_of_bounds",
        ),
        (
            "fn f() { var a = [[1, 2], [3, 4]]; a[0][2] = 42 }",
            "language.collection.index_out_of_bounds",
        ),
    ] {
        std::fs::write(
            &source,
            format!("type Image = {{ sums: int[*] }}\n{input}\nfn main() -> int = 0\n"),
        )
        .expect("型検査の試験入力を書き込む");
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(&source)
            .output()
            .expect("型エラーを確認する");
        assert!(!result.status.success(), "{input}: {result:?}");
        let report: serde_json::Value = serde_json::from_slice(&result.stdout).expect("診断 JSON");
        let diagnostics = report["diagnostics"].as_array().expect("診断の一覧");
        assert!(
            diagnostics.iter().any(|entry| entry["code"] == expected),
            "{input}: {diagnostics:?}",
        );
    }
}

#[test]
fn miller_rabin_matches_on_mir_and_llvm_aot() {
    let example = repository_root().join("docs/examples/numerics/miller_rabin/main.reml");
    let expected = concat!(
        "0: false\n1: false\n2: true\n37: true\n561: false\n341550071728321: false\n",
        "18446744073709551557: true\n18446744073709551615: false\n",
    );
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&example)
            .output()
            .expect("ミラー・ラビンの例を実行する");
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, expected.as_bytes(), "{engine}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn miller_rabin_modular_boundaries_match_on_mir_and_llvm_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "modular_arithmetic.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert!(
            result.stdout.is_empty() && result.stderr.is_empty(),
            "{engine}: {result:?}"
        );
    }
}

#[test]
fn miller_rabin_zero_modulus_panics_on_mir_and_llvm_aot() {
    let directory = tempfile::tempdir().expect("剰余演算の失敗を試験する領域");
    for operation in ["mul", "pow"] {
        let source = directory
            .path()
            .join(format!("zero_modulus_{operation}.reml"));
        std::fs::write(
            &source,
            format!(
                r#"use std.math.modular as Mod
fn calculate(modulus: u64) -> u64 = Mod.{operation}(3, 0, modulus)
fn main() -> int {{
  defer println("cleanup")
  let _ = calculate(0)
  let _ = println("after")
  0
}}
"#,
            ),
        )
        .expect("法が0の試験入力を書き込む");
        for engine in ["mir", "aot"] {
            let result = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug"])
                .arg(&source)
                .output()
                .expect("法が0の剰余演算を実行する");
            assert!(!result.status.success(), "{engine}/{operation}: {result:?}");
            assert_eq!(
                result.stdout, b"cleanup\n",
                "{engine}/{operation}: {result:?}"
            );
            let stderr = String::from_utf8_lossy(&result.stderr);
            assert!(
                stderr.contains("execution.program.panic"),
                "{engine}/{operation}: {stderr}"
            );
            assert!(
                stderr.contains("division by zero"),
                "{engine}/{operation}: {stderr}"
            );
        }
    }
}

#[test]
fn arrow_lambdas_untuple_one_argument_on_mir_and_llvm_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "tuple_lambdas.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"a3b7 14 130\n", "{engine}: {result:?}");
    }
}

#[test]
fn miller_rabin_iter_all_short_circuits_on_mir_and_llvm_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "iter_all.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"0 3\n1 5\n", "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn miller_rabin_integer_formatting_keeps_width_and_signedness_on_mir_and_llvm_aot() {
    let repository = repository_root();
    let decimal =
        "255 65535 65 4294967295 -2147483648 9223372036854775808 18446744073709551615 -1 A\n";
    let expected = format!("{decimal}{decimal}{decimal}ffffffffffffffff 0018446744073709551615\n");
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "integer_formatting.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, expected.as_bytes(), "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn text_generation_and_square_root_match_on_mir_and_aot() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "text_generation.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"0\n1\n2\n", "{engine}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn text_generation_stops_at_a_panicking_initializer() {
    let directory = tempfile::tempdir().expect("文字列生成の試験領域");
    let source = directory.path().join("initializer_panic.reml");
    std::fs::write(
        &source,
        r#"use std.text as Text

fn glyph(index: int, fail_at: int) -> char {
  defer println("init")
  let _ = println("{index}")
  if index == fail_at { let _ = 1 / (index - fail_at) }
  'x'
}

fn main() -> int {
  defer println("caller")
  let _ = Text.generate(4, index => glyph(index, 1))
  let _ = println("after")
  0
}
"#,
    )
    .expect("初期化中に停止する試験入力を書き込む");
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("初期化中に停止する文字列生成を実行する");
        assert!(!result.status.success(), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"0\ninit\n1\ninit\ncaller\n", "{engine}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            stderr.contains("execution.program.panic"),
            "{engine}: {stderr}"
        );
        assert!(stderr.contains("division by zero"), "{engine}: {stderr}");
    }
}

#[test]
fn sphere_shading_matches_on_mir_and_aot() {
    let example = repository_root().join("docs/examples/numerics/sphere_shading/main.reml");
    let mut pictures = Vec::new();
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&example)
            .output()
            .expect("球の陰影の例を実行する");
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
        let picture = String::from_utf8(result.stdout).expect("球の陰影の出力");
        let rows: Vec<_> = picture.lines().collect();
        assert_eq!(rows.len(), 21, "{engine}");
        assert!(rows.iter().all(|row| row.len() == 41), "{engine}");
        assert_eq!(rows[0].trim(), "=", "{engine}");
        assert_eq!(
            rows[10], "*%%%%@@@%%%%%%%#####***+++===---::.......",
            "{engine}"
        );
        assert_eq!(rows[20].trim(), ".", "{engine}");
        pictures.push(picture);
    }
    assert_eq!(pictures[0], pictures[1]);
}

#[test]
fn complex_numbers_reject_other_numeric_types_and_unchecked_division() {
    let directory = tempfile::tempdir().expect("複素数の試験領域");
    for (name, body) in [
        ("integer", "z + 1"),
        ("single_precision", "(1.0 as f32) * z"),
        ("unchecked_division", "z / z"),
        ("mixed_division", "z / 1.0"),
        ("structural_operand", "C.add(z, { re: 1.0, im: 0.0 })"),
    ] {
        let source = directory.path().join(format!("{name}.reml"));
        std::fs::write(
            &source,
            format!("use std.math.complex as C\nfn wrong(z: std.math.complex.Complex) -> std.math.complex.Complex = {body}\nfn main() -> int = 0\n"),
        ).expect("型検査の試験入力を書き込む");
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(&source)
            .output()
            .expect("複素数の入力を型検査する");
        assert!(!output.status.success(), "{name}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("診断 JSON");
        let diagnostics = report["diagnostics"].as_array().expect("診断の一覧");
        assert!(
            diagnostics
                .iter()
                .any(|entry| entry["code"] == "type.mismatch"),
            "{name}: {diagnostics:?}"
        );
    }
}

#[test]
fn compound_assignment_evaluates_places_once_and_short_circuits() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "compound_assignment.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(
            result.stdout, b"index\ndelta\nindex\ndelta\nreceiver\nindex\ndelta\nand\nor\n",
            "{engine}"
        );
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
    }
}

#[test]
fn compound_assignment_does_not_store_after_arithmetic_panic() {
    let directory = tempfile::tempdir().expect("複合代入の試験領域");
    for (name, ty, start, operator, operand, diagnostic) in [
        ("overflow", "i8", 127, "+=", 1, "integer overflow"),
        ("divide", "int", 42, "/=", 0, "division by zero"),
        ("shift", "int", 1, "<<=", 64, "shift count out of range"),
        ("power", "int", 2, "**=", -1, "negative integer exponent"),
    ] {
        let source = directory.path().join(format!("{name}.reml"));
        std::fs::write(
            &source,
            format!(
                "fn update(amount: {ty}) -> int {{\n  var value: {ty} = {start}\n  defer println(\"{{value}}\")\n  value {operator} amount\n  0\n}}\nfn main() -> int = update({operand})\n"
            ),
        )
        .expect("失敗する複合代入の試験入力を書き込む");
        for engine in ["mir", "aot"] {
            let result = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug"])
                .arg(&source)
                .output()
                .expect("失敗する複合代入を実行する");
            assert!(!result.status.success(), "{engine} {name}: {result:?}");
            assert_eq!(
                result.stdout,
                format!("{start}\n").as_bytes(),
                "{engine} {name}"
            );
            let stderr = String::from_utf8_lossy(&result.stderr);
            assert!(
                stderr.contains("execution.program.panic"),
                "{engine} {name}: {stderr}"
            );
            assert!(stderr.contains(diagnostic), "{engine} {name}: {stderr}");
        }
    }
}

#[test]
fn bit_queries_and_enumerate_match_on_mir_and_aot() {
    let repository = repository_root();
    let example = repository.join("docs/examples/collections/combinations/main.reml");
    for engine in ["mir", "aot"] {
        let result = run_project(&repository, "bit_queries_and_enumerate.reml", engine);
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert!(result.stderr.is_empty(), "{engine}: {result:?}");
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&example)
            .output()
            .expect("ビットマスクによる組み合わせの例を実行する");
        assert_eq!(output.status.code(), Some(0), "{engine}: {output:?}");
        assert_eq!(
            output.stdout, b"[A, B]\n[A, C]\n[B, C]\n[A, D]\n[B, D]\n[C, D]\n",
            "{engine}"
        );
        assert!(output.stderr.is_empty(), "{engine}: {output:?}");
    }
}

#[test]
fn bit_queries_reject_out_of_range_indices_on_mir_and_aot() {
    let directory = tempfile::tempdir().expect("ビット照会の試験領域");
    for index in [-1, 8] {
        let source = directory.path().join(format!("bit_index_{index}.reml"));
        std::fs::write(
            &source,
            format!(
                "use std.math.bits as Bits\nfn test(i: int) -> bool {{\n  let value: u8 = 1\n  Bits.is_set(value, i)\n}}\nfn main() -> int = if test({index}) then 1 else 0\n"
            ),
        )
        .expect("範囲外のビット照会の入力を書き込む");
        for engine in ["mir", "aot"] {
            let result = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug"])
                .arg(&source)
                .output()
                .expect("範囲外のビット照会を実行する");
            assert!(!result.status.success(), "{engine} {index}: {result:?}");
            let stderr = String::from_utf8_lossy(&result.stderr);
            assert!(
                stderr.contains("execution.program.panic"),
                "{engine} {index}: {stderr}"
            );
            assert!(
                stderr.contains("shift count out of range"),
                "{engine} {index}: {stderr}"
            );
        }
    }
}

#[test]
fn integer_count_errors_match_on_mir_and_aot() {
    let directory = tempfile::tempdir().expect("整数演算の試験領域");
    for (name, body, expected) in [
        ("negative_exponent", "2 ** n", "negative integer exponent"),
        ("negative_shift", "2 << n", "shift count out of range"),
        ("overflowing_power", "2 ** (n + 64)", "integer overflow"),
        ("wide_shift", "2 >> (n + 65)", "shift count out of range"),
    ] {
        let source = directory.path().join(format!("{name}.reml"));
        std::fs::write(
            &source,
            format!("fn evaluate(n: int) -> int = {body}\nfn main() -> int = evaluate(-1)\n"),
        )
        .expect("整数演算の試験入力を書き込む");
        for engine in ["mir", "aot"] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug"])
                .arg(&source)
                .output()
                .expect("失敗する整数演算を実行する");
            assert!(!output.status.success(), "{engine} {name}: {output:?}");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains("execution.program.panic"),
                "{engine} {name}: {stderr}"
            );
            assert!(stderr.contains(expected), "{engine} {name}: {stderr}");
        }
    }
}

#[test]
fn integer_bit_operations_report_static_errors() {
    let directory = tempfile::tempdir().expect("整数演算の型検査領域");
    for (name, input, expected) in [
        (
            "logical_not",
            "fn wrong(value: u8) -> bool = !value",
            "type.mismatch",
        ),
        (
            "different_widths",
            "fn wrong(a: u8, b: u16) -> u8 = a ^ b",
            "type.mismatch",
        ),
        (
            "wrong_count_type",
            "fn wrong(a: u8, b: u8) -> u8 = a << b",
            "type.mismatch",
        ),
        (
            "count_ones_on_bool",
            "use std.math.bits as Bits\nfn wrong(value: bool) -> int = Bits.count_ones(value)",
            "type.mismatch",
        ),
        (
            "lowest_one_mask_on_bool",
            "use std.math.bits as Bits\nfn wrong(value: bool) -> bool = Bits.lowest_one_mask(value)",
            "type.mismatch",
        ),
        (
            "compound_on_immutable",
            "fn wrong() -> () { let value = 1; value += 2 }",
            "language.binding.immutable_assignment",
        ),
        (
            "compound_shift_wrong_type",
            "fn wrong(amount: u8) -> () { var value: u8 = 1; value <<= amount }",
            "type.mismatch",
        ),
        (
            "compound_logical_wrong_type",
            "fn wrong() -> () { var value = false; value &&= 1 }",
            "type.mismatch",
        ),
        (
            "compound_index_replaces_borrowed_buffer",
            "fn wrong() -> () { var buffer = [1, *]; buffer[{ buffer = [2, *]; 0 }] += 1 }",
            "ownership.storage.borrow_conflict",
        ),
        (
            "is_set_on_float",
            "use std.math.bits as Bits\nfn wrong(value: float) -> bool = Bits.is_set(value, 0)",
            "type.mismatch",
        ),
        (
            "is_set_with_unsigned_index",
            "use std.math.bits as Bits\nfn wrong(i: u8) -> bool = Bits.is_set(1, i)",
            "type.mismatch",
        ),
        (
            "constant_shift",
            "const bad: u8 = 1 << 8",
            "language.constant.invalid_shift_count",
        ),
        (
            "constant_power",
            "const bad: int = 2 ** -1",
            "language.constant.negative_exponent",
        ),
    ] {
        let source = directory.path().join(format!("{name}.reml"));
        std::fs::write(&source, format!("{input}\nfn main() -> int = 0\n"))
            .expect("型検査の試験入力を書き込む");
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(&source)
            .output()
            .expect("整数演算の入力を型検査する");
        assert!(!output.status.success(), "{name}: {output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("診断 JSON");
        let codes = report["diagnostics"].as_array().expect("診断の一覧");
        assert!(
            codes.iter().any(|entry| entry["code"] == expected),
            "{name}: {:?}",
            codes.iter().map(|entry| &entry["code"]).collect::<Vec<_>>()
        );
    }
}

fn run_project(repository: &Path, fixture: &str, engine: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", engine, "--profile", "debug"])
        .arg(
            repository
                .join("tools/reml/tests/fixtures/reliability/modules")
                .join(fixture),
        )
        .output()
        .expect("run module reliability fixture")
}

fn run_language_pipeline(repository: &Path, working_directory: &Path, engine: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(working_directory)
        .args([
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "--capability",
            "filesystem",
        ])
        .arg(repository.join("tools/reml/tests/fixtures/reliability/modules/language_pipeline"))
        .output()
        .expect("run language pipeline reliability fixture")
}

#[test]
fn project_modules_link_on_mir_and_aot() {
    let repository = repository_root();
    for (fixture, expected_status) in [
        ("alias", 0),
        ("static_import", 0),
        ("qualified", 0),
        ("relative", 0),
        ("workload12", 0),
        ("same_names", 42),
        ("local_shadow", 42),
        ("global_values", 42),
        ("global_owners", 42),
        ("initialization_module_dag", 42),
    ] {
        for engine in ["mir", "aot"] {
            let output = run_project(&repository, fixture, engine);
            assert_eq!(
                output.status.code(),
                Some(expected_status),
                "fixture={fixture} engine={engine} stdout={} stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn nested_loop_jumps_run_cleanup_before_transferring_control() {
    let source = repository_root()
        .join("tests/conformance/documents/spec/1-1-syntax/loop_control_cleanup.reml");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("run loop control example");
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn do_loop_bodies_and_loop_expression_run_on_mir_and_aot() {
    let source = repository_root().join("tests/conformance/documents/spec/1-1-syntax/loop_do.reml");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("do を使ったループを実行する");
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"items\n1\n2\n", "engine={engine}");
        assert!(output.stderr.is_empty(), "engine={engine}: {output:?}");
    }
}

#[test]
fn loop_values_are_committed_after_cleanup() {
    let temporary = tempfile::tempdir().expect("反復の試験領域");
    for (name, source, expected_stdout, succeeds) in [
        (
            "value",
            r#"
fn evaluated(value: int) -> int {
    let _ = println("value")
    value
}

fn main() -> int {
    let () = loop { break }
    let () = loop { break () }
    let text = loop {
        let local = "ans" + "wer"
        break local;
    }
    let result = loop {
        defer { let _ = println("outer") }
        while true { break }
        let inner = loop {
            defer { let _ = println("inner") }
            if text == "other" then { break 99 }
            break evaluated(42)
        }
        break inner
    }
    let _ = println(text)
    result
}
"#,
            "value\ninner\nouter\nanswer\n",
            true,
        ),
        (
            "cleanup_panic",
            r#"
fn evaluated() -> int {
    let _ = println("value")
    42
}

fn main() -> int {
    let result = loop {
        defer { let _ = println("remaining") }
        defer { panic("cleanup") }
        break evaluated()
    }
    let _ = println("unreachable")
    result
}
"#,
            "value\nremaining\n",
            false,
        ),
        (
            "operand_returns",
            r#"
fn spin() -> Never {
    loop { continue }
}

fn main() -> int {
    loop {
        defer { let _ = println("cleanup") }
        break { return 42 }
    }
}
"#,
            "cleanup\n",
            true,
        ),
    ] {
        let file = temporary.path().join(format!("{name}.reml"));
        std::fs::write(&file, source).expect("反復の試験入力を書き込む");
        for engine in ["mir", "aot"] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug"])
                .arg(&file)
                .output()
                .expect("値付き脱出を実行する");
            let stderr = String::from_utf8_lossy(&output.stderr);
            if succeeds {
                assert_eq!(
                    output.status.code(),
                    Some(42),
                    "case={name} engine={engine} {stderr}"
                );
            } else {
                assert!(!output.status.success(), "case={name} engine={engine}");
                assert!(
                    stderr.contains("execution.program.panic"),
                    "case={name} engine={engine} {stderr}"
                );
            }
            assert_eq!(
                output.stdout,
                expected_stdout.as_bytes(),
                "case={name} engine={engine} {stderr}"
            );
        }
    }
}

#[test]
fn loop_value_diagnostics_use_the_innermost_target() {
    let temporary = tempfile::tempdir().expect("反復の試験領域");
    for (index, source, code) in [
        (
            0,
            r#"fn choose(flag: bool) { loop { if flag then { break 1 }; break "no" } }"#,
            "type.mismatch",
        ),
        (
            1,
            "fn main() { loop { for _ in [1] { break 1 }; break } }",
            "language.control_flow.break_operand",
        ),
        (
            2,
            "fn main() { loop { let stop = fn(arg: int) { break arg }; break } }",
            "language.control_flow.loop_required",
        ),
    ] {
        let file = temporary.path().join(format!("loop_{index}.reml"));
        std::fs::write(&file, source).expect("反復の試験入力を書き込む");
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(file)
            .output()
            .expect("不正な脱出を型検査する");
        assert!(!output.status.success());
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("診断 JSON を解析する");
        assert!(
            report["diagnostics"]
                .as_array()
                .expect("診断の一覧")
                .iter()
                .any(|diagnostic| diagnostic["code"] == code),
            "{report}"
        );
    }
}

#[test]
fn while_let_distinguishes_mismatch_from_propagation() {
    let temporary = tempfile::tempdir().expect("反復の試験領域");
    let source = temporary.path().join("while_let.reml");
    std::fs::write(
        &source,
        r#"
fn next_value(index: int) -> Result<Option<int>, int> {
    let _ = println("next")
    if index == 3 then { Err(7) }
    else if index == 2 then { Ok(Option.None) }
    else { Ok(Some(index + 20)) }
}

fn total(start: int) -> Result<int, int> {
    var index = start
    var sum = 0
    while let Some(item) = try next_value(index) {
        defer { let _ = println("defer") }
        index = index + 1
        if item == 20 then { continue }
        sum = sum + item
    }
    Ok(sum)
}

fn main() -> int {
    let from_outer = loop {
        while let Some(_) = { break 21 } { return 91 }
    }
    match (total(2), total(0), total(3)) with
    | (Ok(0), Ok(21), Err(7)) -> from_outer + 21
    | _ -> 92
}
"#,
    )
    .expect("反復の試験入力を書き込む");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("パターン付き反復を実行する");
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            output.stdout, b"next\nnext\ndefer\nnext\ndefer\nnext\nnext\n",
            "engine={engine}"
        );
    }
}

#[test]
fn while_let_bindings_do_not_escape_the_body() {
    let temporary = tempfile::tempdir().expect("反復の試験領域");
    let source = temporary.path().join("while_let_scope.reml");
    std::fs::write(
        &source,
        "fn main() -> int { while let Some(item) = Option.None { break }; item }",
    )
    .expect("反復の試験入力を書き込む");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["check", "--output", "json"])
        .arg(&source)
        .output()
        .expect("束縛の参照を型検査する");
    assert!(!output.status.success());
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("診断 JSON を解析する");
    assert!(
        report["diagnostics"]
            .as_array()
            .expect("診断の一覧")
            .iter()
            .any(|diagnostic| diagnostic["code"] == "language.scope.unresolved_ident"),
        "{report}"
    );
}

#[test]
fn iterator_for_pulls_lazily_and_preserves_error_items() {
    let temporary = tempfile::tempdir().expect("反復の試験領域");
    let source = temporary.path().join("for_iter.reml");
    std::fs::write(
        &source,
        r#"
use std.collections.iter as Iter

fn checked_next(state: int) -> Result<Option<(int, int)>, int> {
    if state < 2 then { Ok(Some((state, state + 1))) }
    else { panic("for pulled one element too many") }
}

fn error_item(state: int) -> Result<Option<(int, int)>, int> {
    if state == 0 then { Ok(Some((20, 1))) }
    else { Err(21) }
}

fn acquire() -> Result<Iter<int>, int> {
    Err(9)
}

fn capture_acquisition_error() -> Result<int, int> {
    for _ in try acquire() { panic("acquisition failure entered the loop") }
    Ok(92)
}

fn main() -> int {
    var total = 0
    for step in Iter.try_unfold(0, checked_next) {
        defer { let _ = println("cleanup") }
        match step with
        | Ok(0) -> continue
        | Ok(1) -> break
        | _ -> return 93
    }
    for step in Iter.try_unfold(0, error_item) {
        match step with
        | Ok(value) -> { total = total + value }
        | Err(code) -> { total = total + code }
    }
    let empty: Iter<int> = Iter.empty()
    for _ in empty { return 94 }
    let none: Option<int> = Option.None
    for value in Iter.once(none) {
        match value with
        | Option.None -> { total = total + 1 }
        | Some(_) -> return 95
    }
    match capture_acquisition_error() with
    | Err(9) -> total
    | _ -> 96
}
"#,
    )
    .expect("反復の試験入力を書き込む");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("遅延列を走査する");
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"cleanup\ncleanup\n", "engine={engine}");
    }
}

#[test]
fn linked_list_example_uses_generic_methods_and_into_iter() {
    let source = repository_root().join("docs/examples/collections/linked_list/main.reml");
    let temporary = tempfile::tempdir().expect("連結リストの試験領域");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temporary.path())
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("連結リストの例を実行する");
        assert_eq!(output.status.code(), Some(0), "{engine}: {output:?}");
        assert_eq!(output.stdout, b"3\n1\n2\n", "{engine}");
        assert!(output.stderr.is_empty(), "{engine}: {output:?}");
    }
}

#[test]
fn binary_search_tree_uses_contextual_variants_and_list_fold() {
    let source = repository_root().join("docs/examples/collections/binary_search_tree/main.reml");
    let temporary = tempfile::tempdir().expect("二分探索木の試験領域");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temporary.path())
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("二分探索木を実行する");
        assert_eq!(output.status.code(), Some(0), "{engine}: {output:?}");
        assert_eq!(
            output.stdout, b"contains(6) = true\ncontains(5) = false\n1\n3\n6\n8\n10\n14\n",
            "{engine}",
        );
        assert!(output.stderr.is_empty(), "{engine}: {output:?}");
    }
}

#[test]
fn binary_search_tree_updates_child_places_through_a_write_borrow() {
    let source =
        repository_root().join("docs/examples/collections/binary_search_tree_in_place/main.reml");
    let temporary = tempfile::tempdir().expect("二分探索木の試験領域");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temporary.path())
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("その場更新の二分探索木を実行する");
        assert_eq!(output.status.code(), Some(0), "{engine}: {output:?}");
        assert_eq!(
            output.stdout, b"contains(6) = true\ncontains(5) = false\n1\n3\n6\n8\n10\n14\n",
            "{engine}",
        );
        assert!(output.stderr.is_empty(), "{engine}: {output:?}");
    }
}

#[test]
fn queue_preserves_fifo_order_and_moves_owned_elements_on_mir_and_aot() {
    let example = repository_root().join("docs/examples/collections/queue/main.reml");
    let temporary = tempfile::tempdir().expect("キューの試験領域");
    let stress = temporary.path().join("queue_growth.reml");
    std::fs::write(
        &stress,
        r#"
use std.collections.queue as Queue

fn count<T>(queue: &Queue<T>) -> int = len(queue)

fn take(queue: &write Queue<int>) -> int =
  match Queue.pop_front(queue) with
  | Some(value) -> value
  | Option.None -> panic("空のキュー")

fn main() -> int {
  let queue: Queue<int> = Queue.new()
  if queue.pop_front().is_some() || len(queue) != 0 then return 1
  for value in 0..8 do queue.push_back(value)
  for expected in 0..5 {
    if take(queue) != expected then return 2
  }
  for value in 8..32 do Queue.push_back(queue, value)
  if queue.len() != 27 || Queue.len(queue) != 27 || count(queue) != 27 then return 3
  for expected in 5..32 {
    if take(queue) != expected then return 4
  }
  if queue.pop_front().is_some() || len(queue) != 0 then return 5
  for value in 0..100 {
    queue.push_back(value)
    if take(queue) != value then return 6
  }

  let owned: Queue<Box<int>> = Queue.new()
  owned.push_back(Box.of(42))
  match owned.pop_front() with
  | Some(boxed) -> {
    if Box.unbox(boxed) != 42 then return 7
  }
  | Option.None -> return 8
  owned.push_back(Box.of(99))

  let optional: Queue<Option<int>> = Queue.new()
  optional.push_back(Option.None)
  match (optional.pop_front(), optional.pop_front()) with
  | (Some(Option.None), Option.None) -> 0
  | _ -> 9
}
"#,
    )
    .expect("キューの試験入力を書き込む");
    for (source, expected) in [
        (example, b"10\n20\n30\n40\n".as_slice()),
        (stress, b"".as_slice()),
    ] {
        for engine in ["mir", "aot"] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug"])
                .arg(&source)
                .output()
                .expect("キューを実行する");
            assert_eq!(
                output.status.code(),
                Some(0),
                "{engine} {source:?}: {output:?}"
            );
            assert_eq!(output.stdout, expected, "{engine} {source:?}");
            assert!(output.stderr.is_empty(), "{engine} {source:?}: {output:?}");
        }
    }
}

#[test]
fn queue_rejects_use_after_move_and_writes_through_read_borrows() {
    let temporary = tempfile::tempdir().expect("キューの型検査領域");
    for (name, code, expected) in [
        (
            "move",
            "fn consume(queue: Queue<int>) -> int = len(queue)
             fn main() -> int {
               let queue: Queue<int> = Queue.new()
               let _ = consume(queue)
               len(queue)
             }",
            "ownership.unique.use_after_move",
        ),
        (
            "read",
            "fn change(queue: &Queue<int>) -> () = queue.push_back(1)
             fn main() -> int = 0",
            "type.mismatch",
        ),
    ] {
        let source = temporary.path().join(format!("{name}.reml"));
        std::fs::write(
            &source,
            format!("use std.collections.queue as Queue\n{code}\n"),
        )
        .expect("キューの型検査入力を書き込む");
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(&source)
            .output()
            .expect("キューの借用を型検査する");
        assert!(!output.status.success(), "{name}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("診断 JSON を解析する");
        assert!(
            report["diagnostics"]
                .as_array()
                .expect("診断の一覧")
                .iter()
                .any(|diagnostic| diagnostic["code"] == expected),
            "{name}: {report}"
        );
    }
}

#[test]
fn shortest_path_buffer_reads_and_text_join_match_on_mir_and_aot() {
    let repository = repository_root();
    let fixtures = repository.join("tools/reml/tests/fixtures/reliability/collections");
    for (source, expected) in [
        (
            repository.join("docs/examples/collections/shortest_path/main.reml"),
            "0 -> 2 -> 5\n0 から 4 への経路なし\n0\n",
        ),
        (fixtures.join("buffer_read_at.reml"), ""),
        (fixtures.join("text_join.reml"), ""),
    ] {
        for engine in ["mir", "aot"] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug"])
                .arg(&source)
                .output()
                .expect("経路探索と標準ライブラリの入力を実行する");
            assert_eq!(
                output.status.code(),
                Some(0),
                "{engine} {source:?}: {output:?}"
            );
            assert_eq!(output.stdout, expected.as_bytes(), "{engine} {source:?}");
            assert!(output.stderr.is_empty(), "{engine} {source:?}: {output:?}");
        }
    }
}

#[test]
fn buffer_read_at_enforces_element_constraints_and_reports_out_of_bounds() {
    let temporary = tempfile::tempdir().expect("Buffer 読み取りの試験領域");
    for (name, function, expected) in [
        (
            "unique_element",
            "fn read(buffer: &Box<int>[*]) -> Box<int> = buffer.read_at(0)",
            "type.shareable.requires_owned_transfer",
        ),
        (
            "non_copy_index",
            "fn read(buffer: &Option<int>[*]) -> Option<int> = buffer[0]",
            "typeclass.obligation.missing",
        ),
    ] {
        let source = temporary.path().join(format!("{name}.reml"));
        std::fs::write(&source, format!("{function}\nfn main() -> int = 0\n"))
            .expect("型制約の試験入力を書き込む");
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(&source)
            .output()
            .expect("Buffer の要素制約を型検査する");
        assert!(!output.status.success(), "{name}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("診断 JSON を解析する");
        assert!(
            report["diagnostics"]
                .as_array()
                .expect("診断の一覧")
                .iter()
                .any(|diagnostic| diagnostic["code"] == expected),
            "{name}: {}",
            report["diagnostics"][0]["message"]
        );
    }

    let source = temporary.path().join("buffer_bounds.reml");
    std::fs::write(
        &source,
        "fn main() -> int {\n  let buffer = [3, *]\n  buffer.read_at(-1)\n}\n",
    )
    .expect("範囲外の読み取りの試験入力を書き込む");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("範囲外の読み取りを実行する");
        assert!(!output.status.success(), "{engine}: {output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("execution.program.panic"),
            "{engine}: {stderr}"
        );
        assert!(
            stderr.contains("格納領域の添字が範囲外です"),
            "{engine}: {stderr}"
        );
    }
}

#[test]
fn writing_sibling_fields_preserves_the_shared_tree() {
    let temporary = tempfile::tempdir().expect("直和型の借用の試験領域");
    let source = temporary.path().join("write_tree.reml");
    std::fs::write(
        &source,
        r#"
type Tree = | Empty | Node { value: int, left: Tree = .Empty, right: Tree = .Empty }

fn replace_children(left: &write Tree, right: &write Tree) -> () !{write} {
  *left = .Node { value: 19 }
  *right = .Node { value: 23 }
}

fn update(tree: &write Tree) -> () !{write} {
  let _ = read(tree)
  match tree with
  | .Empty -> ()
  | .Node { right, left, .. } -> replace_children(left, right)
}

fn read(tree: &Tree) -> int =
  match tree with
  | .Empty -> 0
  | .Node { value, left, right } -> read(left) + value + read(right)

fn main() -> int {
  let original: Tree = .Node { value: 0, left: .Node { value: 2 } }
  var edited = original
  update(edited)
  if read(original) == 2 { read(edited) } else { 1 }
}
"#,
    )
    .expect("直和型の借用の入力を書く");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temporary.path())
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("共有と書き込み借用の例を実行する");
        assert_eq!(output.status.code(), Some(42), "{engine}: {output:?}");
        assert!(output.stderr.is_empty(), "{engine}: {output:?}");
    }
}

#[test]
fn record_update_and_generic_action_equality_agree_across_engines() {
    let temporary = tempfile::tempdir().expect("更新と比較の試験領域");
    let source = temporary.path().join("sound_actions.reml");
    std::fs::write(
        &source,
        r#"
type Bus = Music | Effects
type Sound = Star | Finish
type Action<A> = Play(A) | Duck(Bus) | Fade(Bus)
fn actions(points: int, finished: bool) -> List<Action<Sound>> = [
  for i in 0..points -> .Play(.Star),
  when points > 0 && !finished then .Duck(.Music),
  when finished then .Play(.Finish),
  when finished then .Fade(.Music),
]
fn base() -> { a: int, pan: int, z: int } {
  let _ = println("元")
  { a: 0, pan: 0, z: 0 }
}
fn mark(name: string, value: int) -> int {
  let _ = println(name)
  value
}
fn main() -> int {
  let pan = 4
  let changed = base().{ z: mark("先", 9), pan, a: mark("後", 2) }
  assert(changed.a == 2 && changed.z == 9 && changed.pan == pan)
  assert(changed.{ pan }.pan == changed.{ pan: pan }.pan)
  let twice = actions(2, false)
  assert(len(twice) == 3 && twice[2] == Action.Duck(.Music))
  assert(twice[0] == twice[1])
  assert(twice[0] != Action.Play(Sound.Finish))
  assert(twice[2] != Action.Duck(.Effects))
  assert(twice[2] != Action.Fade(.Music))
  match twice[2] with
  | Duck(bus) -> assert(bus == Bus.Music)
  | _ -> assert(false)
  0
}
"#,
    )
    .expect("比較の入力を書く");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temporary.path())
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .unwrap();
        assert!(output.status.success(), "{engine}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .collect::<Vec<_>>(),
            ["元", "先", "後"]
        );
    }
}

#[test]
fn compare_orders_concrete_keys_and_variant_defaults_use_declaration_scope() {
    let temporary = tempfile::tempdir().expect("比較と既定値の試験領域");
    let source = temporary.path().join("compare_defaults.reml");
    std::fs::write(
        &source,
        r#"
fn marker() -> int = 38
type Point = | Point { key: int = marker(), weight: int = 1 }

fn order<T>(left: T, right: T) -> Ordering where T: CollectionKey = compare(left, right)
fn forward<T>(left: T, right: T) -> Ordering where T: CollectionKey = order(left, right)

fn main() -> int {
  let marker = 0
  let point = Point.Point { weight: 4 }
  let present: Option<Option<int>> = .Some(.None)
  let absent: Option<Option<int>> = .None
  let ordered = match forward(absent, present) {
    | .Less -> true
    | _ -> false
  }
  let text_ordered = match compare("あ", "い") {
    | .Less -> true
    | _ -> false
  }
  let tuple_ordered = match compare((1, "z"), (2, "a")) {
    | .Less -> true
    | _ -> false
  }
  if ordered && text_ordered && tuple_ordered && marker == 0 {
    match point with | .Point { key, weight } -> key + weight
  } else { 1 }
}
"#,
    )
    .expect("比較と既定値の入力を書く");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temporary.path())
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("比較と既定値の例を実行する");
        assert_eq!(output.status.code(), Some(42), "{engine}: {output:?}");
        assert!(output.stderr.is_empty(), "{engine}: {output:?}");
    }
}

#[test]
fn variant_defaults_can_call_private_functions_in_the_defining_module() {
    let temporary = tempfile::tempdir().expect("複数モジュールの試験領域");
    for (name, text) in [
        (
            "reml.toml",
            "[package]\nname = 'variant-defaults'\nversion = '0.1.0'\n\
             [build]\nentry = 'main.reml'\nsource_root = '.'\n",
        ),
        (
            "left.reml",
            r#"module Left
pub type Entry = | Empty | Node { value: int, amount: int = hidden() }
fn hidden() -> int = 40
"#,
        ),
        (
            "main.reml",
            r#"module Main
use package.Left as Left
fn hidden() -> int = 0
fn main() -> int {
  let item: Left.Entry = .Node { value: 2 }
  match item with
  | .Empty -> hidden()
  | .Node { value, amount } -> value + amount
}
"#,
        ),
    ] {
        std::fs::write(temporary.path().join(name), text).expect("試験入力を書く");
    }
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(temporary.path())
            .output()
            .expect("別モジュールの既定式を実行する");
        assert_eq!(output.status.code(), Some(42), "{engine}: {output:?}");
        assert!(output.stderr.is_empty(), "{engine}: {output:?}");
    }
}

#[test]
fn list_fold_preserves_a_scalar_initial_value_and_visits_in_order() {
    let temporary = tempfile::tempdir().expect("List.fold の試験領域");
    let source = temporary.path().join("list_fold.reml");
    std::fs::write(
        &source,
        r#"
use std.collections.list as List
fn append_digit(acc: int, digit: int) -> int = acc * 10 + digit

fn main() -> int {
  let digits: List<int> = [1, 2, 3]
  let empty: List<int> = []
  let untouched = List.fold(empty, 4, append_digit)
  let folded = List.fold(digits, untouched, append_digit)
  if untouched == 4 && folded == 4123 then 42 else 1
}
"#,
    )
    .expect("List.fold の入力を書く");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temporary.path())
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("List.fold の例を実行する");
        assert_eq!(output.status.code(), Some(42), "{engine}: {output:?}");
        assert!(output.stderr.is_empty(), "{engine}: {output:?}");
    }
}

#[test]
fn list_fold_stops_at_a_panicking_callback() {
    let temporary = tempfile::tempdir().expect("List.fold の試験領域");
    let source = temporary.path().join("list_fold_panic.reml");
    std::fs::write(
        &source,
        r#"use std.collections.list as List

fn step(state: string, digit: int) -> string {
  defer println("callback")
  let _ = println("{digit}")
  if digit == 2 then panic("fold stopped")
  "{state}{digit}"
}

fn main() -> int {
  defer println("caller")
  let digits: List<int> = [1, 2, 3]
  let joined = List.fold(digits, "", step)
  let _ = println(joined)
  0
}
"#,
    )
    .expect("コールバックが失敗する入力を書く");
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("List.fold を実行する");
        assert!(!result.status.success(), "{engine}: {result:?}");
        assert_eq!(
            result.stdout, b"1\ncallback\n2\ncallback\ncaller\n",
            "{engine}"
        );
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            stderr.contains("execution.program.panic"),
            "{engine}: {stderr}"
        );
        assert!(stderr.contains("fold stopped"), "{engine}: {stderr}");
    }
}

#[test]
fn custom_for_acquires_once_and_unfold_only_pulls_requested_items() {
    let temporary = tempfile::tempdir().expect("自作型の走査の試験領域");
    let source = temporary.path().join("custom_for.reml");
    std::fs::write(
        &source,
        r#"
use std.collections.iter as Iter
use std.collections.iter.{IntoIter as Iterable}

type Sequence = | Sequence(int)
type Counter<T> = | Counter(T)

fn checked_next(position: int) -> Option<(int, int)> =
  if position < 2 then Some((20 + position, position + 1))
  else panic("走査が先読みした")

impl Iterable for Sequence {
  type Item = int

  fn into_iter(self) -> Iter<int> =
    match self with | Sequence(position) -> Iter.unfold(position, checked_next)
}

impl<T> Counter<T> where T: Copy {
  fn replace(self, value: T) -> Counter<T> {
    let _ = self
    Counter(value)
  }
}

fn acquire() -> Sequence {
  let _ = println("acquire")
  Sequence(0)
}

fn empty_step(_position: int) -> Option<(int, int)> = None

fn optional_step(position: int) -> Option<(Option<int>, int)> =
  if position == 0 then Some((None, 1)) else None

fn main() -> int {
  let replaced = type(Counter<int>).replace(Counter(0), 42)
  let replacement = match replaced with | Counter(value) -> value
  if replacement != 42 then return 96
  let base: List<int> = [1, 2]
  let prefixed = base.push_front(3)
  var original = 0
  var updated = 0
  var total = 0
  for value in prefixed { updated = updated * 10 + value }
  for value in base { original = original * 10 + value }
  if original != 12 || updated != 312 then return 99

  for value in acquire() {
    total = total + value
    if value == 21 then break else ()
  }
  for _ in Iter.unfold(0, empty_step) { return 98 }
  for item in Iter.unfold(0, optional_step) {
    match item with
    | Option.None -> { total = total + 1 }
    | Some(_) -> return 97
  }
  total
}
"#,
    )
    .expect("自作型の走査の試験入力を書き込む");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temporary.path())
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("自作型と unfold を走査する");
        assert_eq!(output.status.code(), Some(42), "{engine}: {output:?}");
        assert_eq!(output.stdout, b"acquire\n", "{engine}");
        assert!(output.stderr.is_empty(), "{engine}: {output:?}");
    }
}

#[test]
fn llvm_iterator_for_preserves_empty_list_items() {
    let temporary = tempfile::tempdir().expect("反復の試験領域");
    let source = temporary.path().join("iter_empty_list.reml");
    std::fs::write(
        &source,
        r#"
use std.collections.iter as Iter
use std.collections.list as List

fn main() -> i64 {
    let empty: List<i64> = []
    let numbers: List<i64> = [19, 20]
    let groups: List<List<i64>> = [empty, numbers]
    var total: i64 = 0
    for group in Iter.once(empty) {
        total = total + 1
        for value in group { total = total + value }
    }
    for group in List.to_iter(groups) {
        total = total + 1
        for value in group { total = total + value }
    }
    total
}
"#,
    )
    .expect("空のリストを要素に持つ入力を書き込む");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--backend",
            "llvm",
            "--profile",
            "debug",
        ])
        .arg(&source)
        .output()
        .expect("LLVM AOT で遅延列を走査する");
    assert_eq!(
        output.status.code(),
        Some(42),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn llvm_aot_borrowed_slice_for_preserves_control_and_writeback() {
    let source = include_str!("../../../tests/examples/execution/mlir_slice_for_control.reml");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--backend",
            "llvm",
            "--profile",
            "debug",
            "-c",
            source,
        ])
        .output()
        .expect("LLVM AOT で借用スライスを走査する");
    assert_eq!(
        output.status.code(),
        Some(42),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"continue\nbreak\nvisited 416\n");
}

#[test]
fn integer_for_ranges_capture_bounds_once_and_preserve_element_types() {
    let temporary = tempfile::tempdir().expect("反復の試験領域");
    let source = temporary.path().join("range_for.reml");
    std::fs::write(
        &source,
        r#"
fn bound(label: string, value: int) -> int {
    let _ = println(label)
    value
}

fn main() -> int {
    var sum = 0
    for value in bound("start", -1)..bound("end", 3) {
        if value == 0 then { continue }
        sum = sum + value
    }
    for _ in 0..0 { return 91 }
    for _ in 3..1 { return 92 }

    let start: u8 = 253
    let end: u8 = 255
    let range = start..end
    for value in range {
        if value == start then { continue }
        sum = sum + (value as int) - 250
    }

    let high: int = 9223372036854775807
    for _ in (high - 1)..high { sum = sum + 1 }

    let unsigned_high: u64 = 18446744073709551615
    for _ in (unsigned_high - 2)..unsigned_high { sum = sum + 1 }
    sum + 33
}
"#,
    )
    .expect("反復の試験入力を書き込む");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("整数範囲を走査する");
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"start\nend\n", "engine={engine}");
    }
}

#[test]
fn for_rejects_refutable_patterns_even_for_empty_ranges() {
    let temporary = tempfile::tempdir().expect("反復の試験領域");
    for (index, source, code) in [
        (
            0,
            "fn main() { for 1 in 0..0 { () } }",
            "pattern.binding.refutable",
        ),
        (
            1,
            "fn main() { for 1 in [2] { () } }",
            "pattern.binding.refutable",
        ),
        (
            2,
            "fn main() { for _ in 1.0..2.0 { () } }",
            "language.iterator.expected",
        ),
        (
            3,
            "use std.collections.iter as Iter\nfn main() { for 1 in Iter.once(2) { () } }",
            "pattern.binding.refutable",
        ),
        (
            4,
            "use std.collections.iter as Iter\nfn main() { let xs = Iter.once(2); for _ in xs { () }; for _ in xs { () } }",
            "ownership.unique.use_after_move",
        ),
    ] {
        let file = temporary.path().join(format!("for_{index}.reml"));
        std::fs::write(&file, source).expect("反復の試験入力を書き込む");
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(file)
            .output()
            .expect("不正な反復を型検査する");
        assert!(!output.status.success());
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("診断 JSON を解析する");
        assert!(
            report["diagnostics"]
                .as_array()
                .expect("診断の一覧")
                .iter()
                .any(|diagnostic| diagnostic["code"] == code),
            "{report}"
        );
    }
}

#[test]
fn generic_returns_keep_boxed_arguments_alive() {
    let temporary = tempfile::tempdir().expect("generic return workspace");
    let source = temporary.path().join("generic_returns.reml");
    std::fs::write(
        &source,
        r#"
fn identity<T>(value: T) -> T = value

fn choose<T>(condition: bool, left: T, right: T) -> T {
  let copy = left
  if condition { return copy; }
  identity(right)
}

fn main() -> i64 {
  if choose(true, true, false) {
    choose(false, 0, 19) + choose(true, 23, 0)
  } else {
    1
  }
}
"#,
    )
    .expect("write generic return fixture");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("run generic return fixture");
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn text_scalar_index_preserves_unicode_and_reports_bounds_failure() {
    let repository = repository_root();
    for engine in ["mir", "aot"] {
        let output = run_project(&repository, "text_scalar_index.reml", engine);
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let failure = run_project(&repository, "text_scalar_index_out_of_bounds.reml", "aot");
    let stdout = String::from_utf8_lossy(&failure.stdout);
    let stderr = String::from_utf8_lossy(&failure.stderr);
    assert_eq!(failure.status.code(), Some(1), "stderr={stderr}");
    assert_eq!(stdout.lines().collect::<Vec<_>>(), ["cleanup"]);
    assert!(
        stderr.contains("string character index is outside the string"),
        "stderr={stderr}"
    );
}

#[test]
fn json_number_rejects_nonfinite_values_at_construction() {
    let temporary = tempfile::tempdir().expect("JSON number workspace");
    let source = temporary.path().join("json_number.reml");
    let outcome_path = temporary.path().join("outcome.json");
    for (input, result) in [
        (
            r#"let _ = println(JsonApi.stringify(Some(JsonApi.number(1.0))))
  let _ = println(JsonApi.stringify(Some(JsonApi.null())))
  let largest: uint = 18446744073709551615
  let _ = println(JsonApi.stringify(Some(JsonApi.number(largest))))
  let construct: (uint) -> Json = JsonApi.number
  let _ = println(JsonApi.stringify(Some(construct(largest))))"#,
            Ok("1.0\nnull\n18446744073709551615\n18446744073709551615\ncleanup\n"),
        ),
        ("let _ = JsonApi.number(1.0 / zero)", Err("cleanup\n")),
        (
            "let construct: (float) -> Json = JsonApi.number\n  let _ = construct(zero / zero)",
            Err("cleanup\n"),
        ),
    ] {
        std::fs::write(
            &source,
            format!(
                "use std.encode.json as JsonApi\nfn main() -> int {{\n  defer {{ let _ = println(\"cleanup\") }}\n  let zero = 0.0\n  {input}\n  42\n}}"
            ),
        )
        .expect("write JSON number fixture");
        for (engine, code) in [
            ("mir", "execution.mir.type_contract_missing"),
            ("aot", "execution.program.panic"),
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--outcome"])
                .arg(&outcome_path)
                .arg(&source)
                .output()
                .expect("run JSON number fixture");
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = match result {
                Ok(stdout) => {
                    assert_eq!(output.status.code(), Some(42), "{engine}: {stderr}");
                    stdout
                }
                Err(stdout) => {
                    assert_eq!(output.status.code(), Some(1), "{engine}: {stderr}");
                    assert!(stderr.contains("Json.number requires a finite numeric value"));
                    let outcome: serde_json::Value = serde_json::from_slice(
                        &std::fs::read(&outcome_path).expect("read execution outcome"),
                    )
                    .expect("decode execution outcome");
                    assert_eq!(outcome["diagnostics"][0]["code"], code);
                    stdout
                }
            };
            assert_eq!(output.stdout, stdout.as_bytes(), "{engine}: {stderr}");
        }
    }
}

#[test]
fn http_configuration_error_exposes_its_public_fields() {
    let temporary = tempfile::tempdir().expect("HTTP error workspace");
    let source = temporary.path().join("invalid_http_client.reml");
    std::fs::write(
        &source,
        r#"
use std.collections.map as Map
use std.net.http as Http
use std.net.url as UrlApi
use std.text as Text

fn main() -> int !{net} {
  match UrlApi.parse("http://127.0.0.1:1/") {
  | Err(_) -> 6
  | Ok(url) -> {
    let headers = Map.empty_map()
    let client = Http.client({ timeout_ms: None, max_redirects: -1, default_headers: headers })
    let request: Request = { method: HttpMethod.Get, url: url, headers: headers, body: Text.utf8.encode("") }
    match Http.request(client, request) {
    | Ok(_) -> 7
    | Err(error) -> {
      let matches_kind = match error.kind { | HttpErrorKind.ProtocolViolation -> true | _ -> false }
      if matches_kind && error.message == "max_redirects must be between 0 and 20" && error.diagnostic_key == "net.http.invalid_client_config" then 42 else 8
    }
    }
  }
  }
}
"#,
    )
    .expect("write HTTP error fixture");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", "--capability", "net.http.client"])
        .arg(&source)
        .output()
        .expect("run HTTP error fixture");
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn invalid_module_edges_fail_before_execution() {
    let repository = repository_root();
    for fixture in [
        "private_item",
        "private_global",
        "unknown_module",
        "case_mismatch",
        "duplicate_header",
        "initialization_cycle",
        "initialization_through_calls",
    ] {
        for engine in ["mir", "aot"] {
            let output = run_project(&repository, fixture, engine);
            assert_ne!(
                output.status.code(),
                Some(0),
                "fixture={fixture} engine={engine}"
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains("language.module.item_unresolved")
                    || stderr.contains("language.module.duplicate")
                    || stderr.contains("language.module.initialization_cycle"),
                "fixture={fixture} engine={engine} stderr={stderr}"
            );
            assert!(!stderr.contains("panicked at"), "stderr={stderr}");
        }
    }
}

#[test]
fn language_pipeline_checks_file_provider_outputs_and_diagnostics() {
    let repository = repository_root();
    let temporary = tempfile::tempdir().expect("language pipeline workspace");
    let cases = [
        (
            "valid",
            "1 + 2 * 3; let 合計 = \"こんにちは\"; /* outer /* nested */ end */\n",
            0,
            Some("ast=7;symbols=2;unicode=5;recovery=1;collection=1;closure=5\n"),
            None,
        ),
        (
            "duplicate",
            "duplicate 合計; duplicate 合計;\n",
            21,
            None,
            Some("rrcr.duplicate_name@1:1-1:10\n"),
        ),
        (
            "type-error",
            "type-error 1 + true;\n",
            22,
            None,
            Some("rrcr.type_mismatch@1:1-1:11\n"),
        ),
        (
            "multi-error",
            "multi-error let = ;\nvalue + false;\n",
            23,
            None,
            Some("rrcr.expected_expression@1:1-1:12\nrrcr.type_mismatch@2:1-2:11\n"),
        ),
    ];

    for engine in ["mir", "aot"] {
        for (name, source, status, expected_output, expected_diagnostics) in cases {
            let (status, expected_output, expected_diagnostics) =
                if engine == "aot" && !cfg!(target_os = "macos") {
                    (82, None, None)
                } else {
                    (status, expected_output, expected_diagnostics)
                };
            let working = temporary.path().join(format!("{engine}-{name}"));
            std::fs::create_dir(&working).expect("create language pipeline workspace");
            std::fs::write(working.join("rrcr-language-input.txt"), source)
                .expect("write language pipeline input");
            let output = run_language_pipeline(&repository, &working, engine);
            assert_eq!(
                output.status.code(),
                Some(status),
                "case={name} engine={engine} stdout={} stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            match expected_output {
                Some(expected) => assert_eq!(
                    std::fs::read_to_string(working.join("rrcr-language-output.txt"))
                        .expect("read normalized output"),
                    expected
                ),
                None => assert!(!working.join("rrcr-language-output.txt").exists()),
            }
            match expected_diagnostics {
                Some(expected) => assert_eq!(
                    std::fs::read_to_string(working.join("rrcr-language-diagnostics.txt"))
                        .expect("read language diagnostic"),
                    expected
                ),
                None => assert!(!working.join("rrcr-language-diagnostics.txt").exists()),
            }
        }
    }
}

#[test]
fn parallel_collections_preserve_order_and_bounds_on_mir_and_aot() {
    let repository = repository_root();
    for name in ["parallel_collections.reml", "segmented_sieve_features.reml"] {
        for engine in ["mir", "aot"] {
            let result = run_project(&repository, name, engine);
            assert_eq!(
                result.status.code(),
                Some(0),
                "{name}, {engine}: {result:?}"
            );
            assert!(result.stderr.is_empty(), "{name}, {engine}: {result:?}");
        }
    }
}

#[test]
fn parallel_collections_propagate_panics_after_cleanup() {
    let input = tempfile::tempdir().expect("並列化テストの一時領域");
    let source = input.path().join("parallel_failure.reml");
    for call in [
        r#"Par.generate(16, i => {
    if i == 1 || i == 8 then panic("parallel generate")
    i
  })"#,
        r#"Par.reduce_chunks([0, 1, 2, 3], 1, 0, fail_on_chunk, add)"#,
        r#"Par.reduce_chunks([0, 1, 2, 3], 1, 0, first, fail_on_merge)"#,
        r#"Par.reduce_range(0..12, 1, 0, fail_on_range, unexpected_merge)"#,
        r#"Par.reduce_range(0..8, 2, 0, (lo, _) => lo, fail_on_merge)"#,
    ] {
        std::fs::write(
            &source,
            format!(
                r#"use std.concurrency.parallel as Par

fn add(a: int, b: int) -> int = a + b
fn first(chunk: &int[]) -> int = chunk[0]
fn fail_on_chunk(chunk: &int[]) -> int {{
  if chunk[0] == 1 || chunk[0] == 2 then panic("parallel chunk")
  chunk[0]
}}
fn fail_on_merge(acc: int, n: int) -> int {{
  if n == 2 then panic("parallel merge")
  acc + n
}}
fn fail_on_range(lo: int, _hi: int) -> int {{
  if lo == 1 then panic("parallel range first")
  if lo == 7 then panic("parallel range later")
  lo
}}
fn unexpected_merge(_acc: int, _n: int) -> int = panic("parallel unexpected merge")
fn main() -> int {{
  defer println("cleanup")
  let _ = {call}
  let _ = println("unreachable")
  0
}}
"#
            ),
        )
        .expect("並列化の失敗例を書き込む");

        for engine in ["mir", "aot"] {
            let result = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args([
                    "run",
                    "--engine",
                    engine,
                    "--env",
                    "REML_PARALLEL_WORKERS=2",
                ])
                .arg(&source)
                .output()
                .expect("並列化の失敗例を実行する");
            assert!(!result.status.success(), "{engine}: {result:?}");
            assert_eq!(
                result.stdout,
                b"cleanup
",
                "{engine}: {result:?}"
            );
            let stderr = String::from_utf8_lossy(&result.stderr);
            assert!(
                stderr.contains("execution.program.panic"),
                "{engine}: {stderr}"
            );
            assert!(stderr.contains("parallel "), "{engine}: {stderr}");
            if call.contains("fail_on_range") {
                assert!(
                    stderr.contains("parallel range first"),
                    "{engine}: {stderr}"
                );
            }
        }
    }
}

#[test]
fn native_parallel_examples_match_the_sequential_mir() {
    let directory = repository_root().join("docs/examples/parallel");
    for (name, expected) in [
        ("segmented_sieve", Some("10000 未満の素数は 1229 個\n")),
        (
            "prime_count",
            Some(
                "10000 未満の素数は 1229 個
",
            ),
        ),
        (
            "histogram",
            Some(
                "[2, 2, 1, 3]
",
            ),
        ),
        ("mandelbrot", None),
    ] {
        let source = directory.join(name).join("main.reml");
        let mir = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", "mir", "--mir-max-steps", "5000000"])
            .arg(&source)
            .output()
            .expect("並列処理の逐次対照を実行");
        assert!(mir.status.success(), "{name}: {mir:?}");
        if let Some(expected) = expected {
            assert_eq!(mir.stdout, expected.as_bytes(), "{name}");
        } else {
            let image = String::from_utf8_lossy(&mir.stdout);
            let rows = image.lines().collect::<Vec<_>>();
            assert_eq!(rows.len(), 16);
            assert!(rows.iter().all(|row| row.len() == 48));
            assert_eq!(rows[7].as_bytes()[29], b'#');
        }

        for cap in ["1", "4"] {
            let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args([
                    "run",
                    "--engine",
                    "aot",
                    "--env",
                    &format!("REML_PARALLEL_WORKERS={cap}"),
                ])
                .arg(&source)
                .output()
                .expect("並列処理の LLVM AOT を実行");
            assert!(aot.status.success(), "{name}, {cap}: {aot:?}");
            assert_eq!(aot.stdout, mir.stdout, "{name}, {cap}");
        }
    }
}

#[test]
fn parallel_sieve_arithmetic_reports_panics_on_mir_and_aot() {
    let directory = tempfile::tempdir().expect("区間篩の失敗対照の一時領域");
    let source = directory.path().join("failure.reml");
    for (expression, message) in [
        ("Iter.range(2, 7, 0)", "Iter.range の刻みは 0 にできません"),
        ("Math.div_ceil(1, 0)", "division by zero"),
        ("Math.div_ceil(-9223372036854775807 - 1, -1)", "overflow"),
    ] {
        std::fs::write(
            &source,
            format!(
                "use std.collections.iter as Iter\nuse std.math as Math\n\
                 fn main() -> int {{\n  defer println(\"cleanup\")\n  let _ = {expression}\n  0\n}}\n"
            ),
        )
        .expect("失敗対照を書き込む");
        for engine in ["mir", "aot"] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine])
                .arg(&source)
                .output()
                .expect("失敗対照を実行する");
            assert!(
                !output.status.success(),
                "{engine}, {expression}: {output:?}"
            );
            assert_eq!(
                output.stdout, b"cleanup\n",
                "{engine}, {expression}: {output:?}"
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains("execution.program.panic"),
                "{engine}: {stderr}"
            );
            assert!(stderr.contains(message), "{engine}: {stderr}");
        }
    }
}

#[test]
fn parallel_cpu_quota_is_applied_to_each_engine() {
    let directory = tempfile::tempdir().expect("並列実行の監査領域");
    let fixture = repository_root()
        .join("tools/reml/tests/fixtures/reliability/modules/parallel_collections.reml");
    for (engine, consumer) in [("mir", "mir"), ("aot", "native_parallel")] {
        let outcome_file = directory.path().join(format!("{engine}.json"));
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--cpu-quota", "25%", "--outcome"])
            .arg(&outcome_file)
            .arg(&fixture)
            .output()
            .expect("並列上限を指定して実行");
        assert!(result.status.success(), "{engine}: {result:?}");
        let outcome: serde_json::Value =
            serde_json::from_slice(&std::fs::read(outcome_file).expect("実行結果"))
                .expect("JSON 結果");
        let audit = outcome["audit"]
            .as_array()
            .and_then(|entries| entries.iter().find(|entry| entry["consumer"] == consumer))
            .expect("並列上限の監査");
        let resolved = audit["cpu"]["scheduler_slots"]
            .as_u64()
            .expect("正規化した実行枠");
        assert!(resolved > 0);
        let expected = if engine == "mir" { 1 } else { resolved };
        assert_eq!(audit["applied_scheduler_slots"].as_u64(), Some(expected));
    }
}

#[test]
fn records_that_outlive_their_function_stay_valid_on_mir_and_aot() {
    let directory = tempfile::tempdir().expect("レコードの寿命の試験領域");
    let source = directory.path().join("record_alias.reml");
    std::fs::write(
        &source,
        r#"
fn read(value: { a: int }) -> int = value.a
fn make() -> { a: int } {
  let first = { a: 42 }
  let second = first
  second
}
fn main() -> int {
  let kept = make()
  let other = read({ a: 7 })
  let local = { a: 1 }
  kept.a + other + local.a - 8
}
"#,
    )
    .expect("レコードの寿命の入力を書き込む");
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("レコードの寿命の入力を実行する");
        assert_eq!(output.status.code(), Some(42), "{engine}: {output:?}");
    }
}
