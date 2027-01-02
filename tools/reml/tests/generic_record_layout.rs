use std::path::Path;
use std::process::Command;

/// 適合例の実行は MIR だけなので、型引数のレイアウト解決は AOT でも確かめる。
#[test]
fn generic_record_alias_in_list_runs_on_mir_and_aot() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/values/cases/core/runtime/generic-record-alias-nested-ok.reml");
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine])
            .arg(&source)
            .output()
            .expect("run generic record case");
        assert_eq!(result.status.code(), Some(42), "{engine}: {result:?}");
    }
}

/// 関数を持つレコードからも、ほかの総称関数へ渡すときに型引数を決める。
#[test]
fn records_with_functions_bind_type_arguments_in_nested_calls() {
    const SOURCE: &str = r#"
type Request<M> = { clip: int, on_end: M, on_error: (int) -> M }

fn begin<M>(n: int, request: Request<M>) -> int = n + request.clip

fn drive<M>(request: Request<M>) -> M = {
  let n = begin(1, request)
  if n == 3 then request.on_end else request.on_error(n)
}

fn main() -> int = {
  let text = drive({ clip: 2, on_end: "end", on_error: n => "error" })
  if text != "end" then return 1
  drive({ clip: 3, on_end: 1, on_error: n => n + 38 })
}
"#;
    let root = tempfile::tempdir().expect("temporary directory");
    let source = root.path().join("main.reml");
    std::fs::write(&source, SOURCE).expect("write source");
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine])
            .arg(&source)
            .output()
            .expect("run generic record case");
        assert_eq!(result.status.code(), Some(42), "{engine}: {result:?}");
    }
}
