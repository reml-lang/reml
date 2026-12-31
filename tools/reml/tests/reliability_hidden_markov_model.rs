use std::{path::Path, process::Command};

fn run(engine: &str, source: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", engine, "--timeout-ms", "90000"])
        .arg(source)
        .output()
        .expect("Reml を実行する")
}

#[test]
fn max_with_key_and_hidden_markov_model_match_on_mir_and_aot() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture = root.join("tools/reml/tests/fixtures/reliability/modules/iter_max_with_key.reml");
    let example = root.join("docs/examples/numerics/hidden_markov_model");
    let expected = std::fs::read(example.join("expected.stdout")).expect("ビタビ法の期待出力");
    for engine in ["mir", "aot"] {
        for (source, stdout) in [
            (fixture.clone(), "コピー -2.0 更新 -0.5\n評価 0\n評価 1\n評価 2\n評価 3\n最大 1 -0.5\n空\nバッファ 1 0.50\nタプル 1\n入れ子の Option 2\n".as_bytes()),
            (example.join("main.reml"), expected.as_slice()),
        ] {
            let output = run(engine, &source);
            assert!(output.status.success(), "{engine} {source:?}: {output:?}");
            assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(stdout), "{engine} {source:?}");
            assert!(output.stderr.is_empty(), "{engine} {source:?}: {output:?}");
        }
    }
}

#[test]
fn max_with_key_stops_after_panic() {
    let directory = tempfile::tempdir().expect("一時ディレクトリ");
    let source = directory.path().join("key_panic.reml");
    std::fs::write(
        &source,
        r#"
use base.builtin.iter as Iter
use std.collections.iter as StdIter

fn main() -> int {
  let _ = StdIter.max_with_key(Iter.range(0, 3), index => {
    let _ = printf("{}\n", index)
    if index == 1 then panic("評価失敗")
    index
  })
  0
}
"#,
    )
    .expect("キー関数が失敗する入力");

    for engine in ["mir", "aot"] {
        let output = run(engine, &source);
        assert!(!output.status.success(), "{engine}: {output:?}");
        assert_eq!(output.stdout, b"0\n1\n", "{engine}: {output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("execution.program.panic"),
            "{engine}: {output:?}"
        );
    }
}

#[test]
fn scoped_keys_and_float_array_writes_keep_their_type_checks() {
    let directory = tempfile::tempdir().expect("一時ディレクトリ");
    let source = directory.path().join("invalid.reml");
    for (input, diagnostic) in [
        (
            "fn main() -> int { let a = [1.0, 2.0]\n a[0] = 3.0\n 0 }",
            "language.collection.immutable_assignment",
        ),
        (
            "fn main() -> int { var a = [1.0, 2.0]\n a[2] = 3.0\n 0 }",
            "language.collection.index_out_of_bounds",
        ),
        (
            r#"
use base.builtin.iter as Iter
use std.collections.iter as StdIter
fn rejected(a: &float[2]) -> Option<(int, float)> {
  let key = fn(index: int) = a[index]
  StdIter.max_with_key(Iter.range(0, 2), key)
}
fn main() -> int = 0
"#,
            "ownership.storage.borrow_escape",
        ),
        (
            r#"
use base.builtin.iter as Iter
use std.collections.iter as StdIter
fn rejected(a: &write float[2]) -> Option<(int, float)> =
  StdIter.max_with_key(Iter.range(0, 2), index => a[index])
fn main() -> int = 0
"#,
            "ownership.storage.borrow_escape",
        ),
    ] {
        std::fs::write(&source, input).expect("型検査で拒否する入力");
        let output = run("mir", &source);
        assert!(!output.status.success(), "{output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(diagnostic),
            "{diagnostic}: {output:?}"
        );
    }
}
