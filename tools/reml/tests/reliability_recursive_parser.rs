use std::path::{Path, PathBuf};
use std::process::Command;

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn mutual_recursive_parser_matches_on_mir_and_aot() {
    run_fixture("mutual_recursive.reml");
}

#[test]
fn recursive_precedence_and_char_ranges_match_on_mir_and_aot() {
    run_fixture("recursive_precedence.reml");
    run_fixture("char_ranges.reml");
}

#[test]
fn reversed_char_range_reports_its_bounds() {
    let directory = tempfile::tempdir().expect("文字範囲の試験領域");
    let source = directory.path().join("reversed.reml");
    std::fs::write(
        &source,
        "fn invalid(ch: char) -> int = match ch with | 'z'..='a' -> 1 | _ -> 0\nfn main() -> int = 0\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["check", "--output", "json"])
        .arg(source)
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let diagnostics = json["diagnostics"].as_array().unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|item| item["code"] == "pattern.range.bound_inverted"),
        "{diagnostics:?}"
    );
}

fn run_fixture(name: &str) {
    let repository = repository_root();
    let source = repository
        .join("tools/reml/tests/fixtures/reliability/parser")
        .join(name);
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(&repository)
            .args(["run", "--engine", engine, "--profile", "debug"])
            .arg(&source)
            .output()
            .expect("run recursive parser fixture");
        assert_eq!(
            output.status.code(),
            Some(0),
            "{name} engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
