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
