//! `std.math.array` の7操作を AOT で動かし、計算の結果、失敗の種類、使い終わった値の解放を確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::Path;
use std::process::Command;

const EXPECTED: &str = "\
2 3 err non-finite err insufficient err insufficient err empty err shape err limit
1 2 err insufficient err unstable close close
0.9999999999999999 err length err shape err zero variance err non-finite
10 20 10 15 12.5 err probability 0
2,3,:1,1,1,2,2,2, 2,3,:10,20,30,10,20,30,
err dimension
err rank
err count
err limit
<abc err zero variance
1,2,:v1.5,v2.5, err shape
";
/// フィクスチャが同じ内容を繰り返す回数。
const ROUNDS: usize = 200;
/// 1回に1個でも残れば超える数。何も残らなければ、回数によらず約200個になる。
const LIVE_ALLOCATIONS: usize = 300;

#[test]
fn arrays_compute_and_release_their_values() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/std_math_array.reml");
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    for optimization in ["0", "2"] {
        let artifacts = directory.path().join(optimization);
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["build", "--optimization", optimization, "--keep-artifacts"])
            .arg(&artifacts)
            .arg(&fixture)
            .output()
            .expect("Reml のプログラムをビルドする");
        assert!(output.status.success(), "{output:?}");
        let output = Command::new("leaks")
            .args(["--atExit", "--"])
            .arg(artifacts.join("program"))
            // 解放した領域を塗りつぶし、早すぎる解放を出力の違いとして見つける。
            .env("MallocScribble", "1")
            .output()
            .expect("leaks を実行する");
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(report.contains(&EXPECTED.repeat(ROUNDS)), "{report}");
        // ランタイムの登録表から届く値は漏れに数えられないので、残った確保の数で調べる。
        let live = report
            .lines()
            .find_map(|line| line.split_once(" nodes malloced")?.0.rsplit(' ').next())
            .and_then(|count| count.parse::<usize>().ok())
            .expect("残った確保の数");
        assert!(live < LIVE_ALLOCATIONS, "{optimization}: {live}");
    }
}

/// 欄を書く順番が宣言と違っても同じ値を渡し、関数の中の panic はそのまま伝える。
#[test]
fn field_order_and_panics_reach_the_operations() {
    let source = r#"use std.math.array as Array
fn show(result: Result<float, StatsError>) -> string = match result with | Ok(value) -> "{value}" | Err(_) -> "err"
fn main() -> int {
  let values: NdArray<float> = { values: [1.0, 3.0], shape: [2] }
  println(show(Array.variance(values, { min_count: 1, ignore_nan: false, delta_degrees: 1 })))
  println(show(Array.variance(values, { delta_degrees: 1, min_count: 1, ignore_nan: false })))
  let bias = 10.0
  let reducer: Reducer<float, float> = { step: (left, right) => Ok(left + right + bias), initial: 0.0 }
  println(show(Array.reduce(values, reducer)))
  println(show(Array.reduce(values, reducer)))
  let mean = Array.mean
  println(show(mean(values, { min_count: 3, ignore_nan: false })))
  let nested: NdArray<NdArray<float>> = { shape: [1], values: [values] }
  match Array.map(nested, inner => show(Array.mean(inner, { min_count: 1, ignore_nan: false }))) with
  | Ok(result) -> { for text in result.values { println(text) } }
  | Err(_) -> println("err")
  match Array.map(values, value => if value > 2.0 then panic("boom") else value) with
  | Ok(_) -> println("ok")
  | Err(_) -> println("err")
  0
}
"#;
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let path = directory.path().join("main.reml");
    std::fs::write(&path, source).expect("ソースを書く");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot"])
        .arg(&path)
        .output()
        .expect("Reml のプログラムを動かす");
    assert!(!output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("2\n2\n24\n24\nerr\n2\n"), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("boom") || stdout.contains("boom"),
        "{output:?}"
    );
}

#[test]
fn unsupported_targets_report_the_operation() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let path = directory.path().join("main.reml");
    std::fs::write(
        &path,
        r#"use std.math.array as Array
fn main() -> int {
  let options: StatsOptions = { ignore_nan: false, min_count: 1 }
  match Array.mean({ shape: [1], values: [1.0] }, options) with | Ok(_) -> 0 | Err(_) -> 1
}
"#,
    )
    .expect("ソースを書く");
    for (arguments, code) in [
        (
            &["run", "--engine", "mir"][..],
            "execution.mir.operation_unsupported",
        ),
        (
            &["build", "--target", "wasm32-wasip2", "--entry", "command"][..],
            "target.wasm.runtime_symbol_unavailable",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(arguments)
            .arg(&path)
            .output()
            .expect("Reml のプログラムを渡す");
        assert!(!output.status.success(), "{output:?}");
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains(code), "{message}");
    }
}
