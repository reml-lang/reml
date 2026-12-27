use std::{path::Path, process::Command};

#[test]
fn genetic_algorithm_and_buffer_selection_match_on_mir_and_aot() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let example = repository.join("docs/examples/numerics/genetic_algorithm");
    let expected_example = std::fs::read(example.join("expected.stdout")).unwrap();
    let expected_fixture = concat!(
        "交換 2 1\n交換 1 2\n",
        "評価 -3\n評価 2\n評価 3\n",
        "0000000000000101 1001 000011 0000001f 00001F 18446744073709551615\n",
        "0011 ffffffffffffffff\n",
    );
    let fixture =
        repository.join("tools/reml/tests/fixtures/reliability/collections/buffer_max_by_key.reml");
    for (source, expected) in [
        (fixture, expected_fixture.as_bytes()),
        (example.join("main.reml"), expected_example.as_slice()),
    ] {
        for engine in ["mir", "aot"] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--timeout-ms", "90000"])
                .arg(&source)
                .output()
                .expect("遺伝的アルゴリズムの回帰例を実行する");
            assert!(output.status.success(), "{engine} {source:?}: {output:?}");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(expected),
                "{engine} {source:?}"
            );
            assert!(output.stderr.is_empty(), "{engine} {source:?}: {output:?}");
        }
    }
}

#[test]
fn selection_and_radix_padding_require_the_documented_types() {
    let temporary = tempfile::tempdir().expect("型検査用の一時領域を作る");
    for (name, source, expected) in [
        (
            "non_integer_key",
            "fn select(buffer: &int[*]) -> Option<int> = Buffer.max_by_key(buffer, n => n > 0)",
            "typeclass.obligation.missing",
        ),
        (
            "non_copy_element",
            "fn select(buffer: &Option<int>[*]) -> Option<Option<int>> = Buffer.max_by_key(buffer, _ => 0)",
            "typeclass.obligation.missing",
        ),
        (
            "non_integer_format",
            "fn render() -> string = format(\"{:016b}\", \"5\")",
            "language.format.type_mismatch",
        ),
    ] {
        let file = temporary.path().join(format!("{name}.reml"));
        std::fs::write(&file, format!("use std.collections.buffer as Buffer\n{source}\nfn main() -> int = 0\n"))
            .expect("型検査用の入力を書き込む");
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["check", "--output", "json"])
            .arg(file)
            .output()
            .expect("整数キーと書式の制約を確認する");
        assert!(!output.status.success(), "{name}: {output:?}");
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("診断 JSON を解析する");
        assert!(
            report["diagnostics"].as_array().unwrap().iter()
                .any(|diagnostic| diagnostic["code"] == expected),
            "{name}: {report}"
        );
    }
}
