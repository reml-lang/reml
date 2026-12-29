//! 伝播と保持を公開コマンドから実行し、戻り値と後始末を比較する。
use std::process::Command;

const BEFORE: &str = include_str!("../../../spec/control/cases/try/block-current.reml");
const MANUAL: &str = include_str!("../../../spec/control/cases/try/block-expanded.reml");
const AUTO: &str =
    include_str!("../../../tests/conformance/documents/spec/1-1-syntax/propagate_block.reml");
const CONTROL: &str =
    include_str!("../../../tests/conformance/documents/spec/1-1-syntax/propagate_control.reml");
const PIPE: &str =
    include_str!("../../../tests/conformance/documents/spec/1-1-syntax/propagate_pipe.reml");
const LOOP: &str = include_str!("../../../spec/control/cases/try/loop-result.reml");
const RELATED: &str = include_str!("../../../spec/control/cases/try/related-check.reml");

fn run(engine: &str, source: &str, status: i32, expected: &str) -> String {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("check.reml"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(tmp.path())
        .args(["run", "--engine", engine, "check.reml"])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(
        output.status.code(),
        Some(status),
        "{engine} {log}\n{source}"
    );
    let stdout = String::from_utf8(output.stdout)
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(stdout, expected, "{engine} {log}");
    log
}

fn compare(engine: &str) {
    let calls = include_str!("../../../spec/values/cases/calls/calls.reml");
    let units = include_str!("../../../spec/values/cases/calls/units.reml");
    run(
        engine,
        calls,
        0,
        "入力 3\n後段 9\n入力 3\n後段 9\n入力 3\n入力 3\n",
    );
    run(engine, units, 0, "");
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../../../tests/parity/propagation.json")).unwrap();
    let inputs = [
        ("try.expanded", MANUAL),
        ("try.block", AUTO),
        ("try.pipe", PIPE),
        ("try.loop", LOOP),
        ("try.cleanup", BEFORE),
        ("try.control", CONTROL),
        ("try.unsafe", RELATED),
    ];
    assert_eq!(cases.len(), inputs.len());
    for (id, source) in inputs {
        let case = cases.iter().find(|case| case["id"] == id).unwrap();
        let refusal = if engine == "mir" {
            case["mir_rejection"].as_str()
        } else {
            None
        };
        let (status, expected) = if refusal.is_some() {
            (1, "")
        } else {
            (
                i32::try_from(case["status"].as_i64().unwrap()).unwrap(),
                case["stdout"].as_str().unwrap(),
            )
        };
        let log = run(engine, source, status, expected);
        if let Some(code) = refusal.or(case["diagnostic"].as_str()) {
            assert!(log.contains(code), "{id} {log}");
        }
    }
    assert_eq!(RELATED.matches("unsafe {").count(), 1);
    run(engine, &RELATED.replace("unsafe {", "{"), 42, "引数 2\n");
}

#[test]
fn propagation_mir() {
    compare("mir");
}

#[test]
#[ignore = "LLVM とネイティブランタイムが必要"]
fn propagation_aot() {
    compare("aot");
}

/// `Option` の中身が `Result` や、`Result` を返す関数でも、外側の `Option` だけを開く。
#[test]
fn an_option_keeps_the_result_inside_it() {
    run(
        "aot",
        r#"fn work(n: int) -> Result<int, string> = if n > 0 { Ok(n) } else { Err("bad{n}") }
fn value(given: Option<Result<int, string>>) -> Option<int> = {
  match try given with
  | Ok(n) -> Some(n)
  | Err(text) -> Some(text.len())
}
fn called(given: Option<fn(int) -> Result<int, string>>) -> Option<int> = {
  let action = try given
  match action(4) with
  | Ok(n) -> Some(n)
  | Err(_) -> None
}
fn main() -> int = {
  if value(Some(work(5))) != Some(5) || value(Some(work(0))) != Some(4) || value(None) != None { return 1 }
  if called(Some(work)) != Some(4) || called(None) != None { return 2 }
  0
}
"#,
        0,
        "",
    );
}
