//! 実際に子プロセスを起動し、記録作成から期限試行までを照合する。
#![cfg(unix)]
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use time::{format_description::well_known::Rfc3339, Duration, OffsetDateTime};

fn command() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
    cmd.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    cmd
}

fn start(root: &Path, script: &str, extra: &[&str]) -> Output {
    command()
        .args(["artifacts", "run", "--runs"])
        .arg(root)
        .args(["--input", "Cargo.lock"])
        .args(extra)
        .args(["--", "sh", "-ec", script])
        .output()
        .unwrap()
}

fn json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn preview(dir: &Path, at: &str) -> Value {
    let out = command()
        .args(["clean-artifacts", "--expired", "--dry-run", "--ledger"])
        .arg(dir.join("ledger.json"))
        .args(["--as-of", at])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let rows = report["items"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["path"], "target");
    rows[0].clone()
}

const LATER: &str = "2099-01-01T00:00:00Z";

#[test]
fn dedicated_output_only_after_verified_completion_and_deadline() {
    let runs = tempfile::tempdir().unwrap();
    let parent = runs.path().canonicalize().unwrap();
    fs::write(parent.join("sibling"), b"other").unwrap();
    let out = start(
        &parent,
        r#"
        test -s "$REML_RUN_DIR/ledger.json"
        test ! -e "$REML_RUN_DIR/result.json"
        test "$CARGO_TARGET_DIR" = "$REML_RUN_DIR/target"
        test "$CARGO_BUILD_TARGET_DIR" = "$CARGO_BUILD_BUILD_DIR"
        test "$CARGO_BUILD_BUILD_DIR" = "$CARGO_TARGET_DIR"
        printf data > "$CARGO_TARGET_DIR/app"
        printf proof > "$REML_RUN_DIR/bin/saved"
        printf input > "$REML_RUN_DIR/input"
        echo stdout
        echo stderr >&2
    "#,
        &["--require", "bin/saved"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let dir = PathBuf::from(String::from_utf8(out.stdout).unwrap().trim());
    assert_eq!(dir.parent().unwrap(), parent);
    let record = json(&dir.join("ledger.json"));
    assert_eq!(
        record["run"]["output"]["path"],
        dir.join("target").to_str().unwrap()
    );
    assert_eq!(
        record["run"]["inputs_sha256"]["Cargo.lock"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    let completion = json(&dir.join("result.json"));
    let end = OffsetDateTime::parse(completion["ended_at"].as_str().unwrap(), &Rfc3339).unwrap();
    let due = end + Duration::hours(24);
    let at = |instant: OffsetDateTime| preview(&dir, &instant.format(&Rfc3339).unwrap());
    assert_eq!(at(due - Duration::NANOSECOND)["outcome"], "retain");
    assert_eq!(at(due)["outcome"], "candidate");
    assert_eq!(at(due)["measurement"]["logical_bytes"], 4);
    assert_eq!(fs::read(parent.join("sibling")).unwrap(), b"other");
    assert_eq!(fs::read(dir.join("input")).unwrap(), b"input");
    let log = fs::read_to_string(dir.join("transcript.log")).unwrap();
    assert!(log.contains("stdout") && log.contains("stderr"));
    fs::write(dir.join("bin/saved"), b"changed").unwrap();
    assert_eq!(at(due)["reason"], "invalid_evidence");
    fs::write(dir.join("bin/saved"), b"proof").unwrap();
    fs::write(dir.join("transcript.log"), b"changed").unwrap();
    assert_eq!(at(due)["reason"], "invalid_evidence");
    fs::write(dir.join("transcript.log"), log).unwrap();
    fs::rename(dir.join("target"), dir.join("original")).unwrap();
    fs::create_dir(dir.join("target")).unwrap();
    assert_eq!(at(due)["reason"], "invalid_evidence");
}

#[test]
fn failures_signals_and_unsaved_results_never_expire() {
    for (script, extra, reason) in [
        ("exit 5", &[][..], "run_failed"),
        ("kill -TERM $$", &[][..], "interrupted"),
        (
            "mkdir \"$REML_RUN_DIR/result.json\"",
            &[][..],
            "invalid_evidence",
        ),
        ("true", &["--require", "missing"][..], "unfinished"),
        (
            "touch \"$REML_RUN_DIR/empty\"",
            &["--require", "empty"][..],
            "unfinished",
        ),
        (
            "ln -s target \"$REML_RUN_DIR/link\"",
            &["--require", "link/file"][..],
            "unfinished",
        ),
        (
            "mv \"$REML_RUN_DIR/transcript.log\" \"$REML_RUN_DIR/moved\"",
            &[][..],
            "unfinished",
        ),
    ] {
        let parent = tempfile::tempdir().unwrap();
        let out = start(parent.path(), script, extra);
        assert!(!out.status.success(), "{script}");
        let dir = fs::read_dir(parent.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let item = preview(&dir, LATER);
        assert_eq!(item["reason"], reason, "{script}");
        assert_eq!(item["outcome"], "undetermined");
        assert!(dir.join("target").is_dir());
    }
}

#[test]
fn keep_wins_and_out_of_scope_evidence_is_rejected() {
    let parent = tempfile::tempdir().unwrap();
    for file in [
        "target/app",
        "tmp/output",
        "../other",
        "/absolute",
        "ledger.json",
    ] {
        assert!(!start(parent.path(), "true", &["--require", file])
            .status
            .success());
    }
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 0);
    let out = start(parent.path(), "true", &["--keep"]);
    assert!(out.status.success());
    let dir = PathBuf::from(String::from_utf8(out.stdout).unwrap().trim());
    assert_eq!(preview(&dir, LATER)["outcome"], "protected");
}
