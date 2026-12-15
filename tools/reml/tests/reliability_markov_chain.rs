use std::{path::Path, process::Command};

#[test]
fn markov_chain_and_its_primitives_match_on_mir_and_aot() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let example = root.join("docs/examples/numerics/markov_chain");
    let expected = std::fs::read(example.join("expected.stdout")).expect("マルコフ連鎖の期待出力");
    let thresholds =
        std::fs::read(example.join("thresholds.stdout")).expect("累積重み版の期待出力");
    let fixture =
        root.join("tools/reml/tests/fixtures/reliability/modules/markov_chain_features.reml");
    for (source, stdout) in [
        (fixture, "整数 3\n検索 0 0\n検索 1 1\n検索 2 2\n".as_bytes()),
        (example.join("main.reml"), expected.as_slice()),
        (example.join("typed.reml"), expected.as_slice()),
        (example.join("thresholds.reml"), thresholds.as_slice()),
    ] {
        for engine in ["mir", "aot"] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--timeout-ms", "90000"])
                .arg(&source)
                .output()
                .expect("マルコフ連鎖の回帰例を実行する");
            assert!(output.status.success(), "{engine} {source:?}: {output:?}");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(stdout),
                "{engine} {source:?}"
            );
            assert!(output.stderr.is_empty(), "{engine} {source:?}: {output:?}");
        }
    }
}

#[test]
fn projected_row_checks_bounds_before_entering_the_callee() {
    let directory = tempfile::tempdir().expect("行借用テストの一時領域");
    let source = directory.path().join("row_borrow_out_of_bounds.reml");
    std::fs::write(
        &source,
        r#"
fn choose_row() -> int {
  let _ = println("添字の評価")
  2
}

fn read_row(row: &int[]) -> int {
  let _ = println("行を読む")
  row[0]
}

fn main() -> int {
  let table: int[2][3] = [[1, 2, 3], [4, 5, 6]]
  read_row(table[choose_row()])
}
"#,
    )
    .expect("範囲外の行を借用する入力");

    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--timeout-ms", "90000"])
            .arg(&source)
            .output()
            .expect("範囲外の行借用を実行する");
        assert!(!output.status.success(), "{engine}: {output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("execution.program.panic"),
            "{engine}: {output:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "添字の評価\n",
            "{engine}"
        );
    }
}
