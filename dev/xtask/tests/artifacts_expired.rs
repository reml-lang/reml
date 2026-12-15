//! 期限試行をバイナリから実行し、従来の整理経路との分離を検査する。
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

const PREVIEW: &[&str] = &[
    "clean-artifacts",
    "--expired",
    "--dry-run",
    "--ledger",
    "ledger.json",
    "--as-of",
    "2026-02-01T00:00:00Z",
];

fn entry(name: &str) -> Value {
    json!({"id":"test","path":name,"purpose":"temporary","state":"idle",
        "events":{"temporary":"2026-01-01T00:00:00Z"},"last_used":"2026-01-02T00:00:00Z",
        "evidence":["completed","results_saved","dedicated_output"]})
}

fn ledger(root: &Path, items: Vec<Value>) {
    let data = json!({"schema":"reml.artifacts.ledger/1","entries":items});
    fs::write(root.join("ledger.json"), serde_json::to_vec(&data).unwrap()).unwrap();
}

#[test]
fn no_ledger_is_empty_and_unsafe_arguments_never_run_cleanup() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let result = run(root, &PREVIEW[..3]);
    assert!(result.status.success());
    let doc: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(doc["candidates"], 0);
    assert_eq!(doc["ledger_supplied"], false);
    for args in [
        &PREVIEW[..2],
        &[
            "clean-artifacts",
            "--dry-run",
            "--expired",
            "--sweep-days",
            "0",
        ][..],
        &[
            "clean-artifacts",
            "--expired",
            "--dry-run",
            "--as-of",
            "invalid",
        ][..],
    ] {
        assert!(!run(root, args).status.success());
    }
    for path in ["../escape", "/absolute", "ledger.json", ".", ""] {
        ledger(root, vec![entry(path)]);
        assert!(!run(root, PREVIEW).status.success());
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn only_exclusive_verified_outputs_contribute_to_the_estimate() {
    use std::os::unix::fs::{symlink, MetadataExt};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for dir in [
        "eligible", "child", "mixed", "shared", "archive", "current", "special",
    ] {
        fs::create_dir(root.join(dir)).unwrap();
        fs::write(root.join(dir).join("file"), b"data").unwrap();
    }
    fs::hard_link(root.join("eligible/file"), root.join("eligible/copy")).unwrap();
    fs::hard_link(root.join("shared/file"), root.join("outside")).unwrap();
    symlink("..", root.join("special/link")).unwrap();
    symlink("child", root.join("alias")).unwrap();
    let mut keep = entry("current");
    keep["keep"] = json!(true);
    let mut log = entry("archive");
    log["events"] = json!({"log":"2026-01-01T00:00:00Z"});
    ledger(
        root,
        vec![
            entry("mixed"),
            entry("shared"),
            entry("alias/file"),
            entry("eligible"),
            keep,
            log,
            entry("special"),
            json!({"path":"mixed/file","id":"control","purpose":"protected"}),
            entry("absent"),
        ],
    );
    let first = run(root, PREVIEW);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(first.stdout, run(root, PREVIEW).stdout);
    let d: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(d["candidates"], 1);
    assert_eq!(
        d["estimated_reclaim_bytes"],
        root.join("eligible/file").metadata().unwrap().blocks() * 512
    );
    assert_eq!(d["protected_bytes"], 4);
    let rows = d["items"].as_array().unwrap();
    assert_eq!(rows.len(), 9);
    for (path, outcome, reason) in [
        ("eligible", "candidate", "expired_and_verified"),
        ("mixed", "undetermined", "overlapping_registration"),
        ("mixed/file", "protected", "explicit_protection"),
        ("alias/file", "undetermined", "unverified_path"),
        ("absent", "undetermined", "unverified_path"),
        ("special", "undetermined", "shared_or_special"),
        ("shared", "undetermined", "shared_or_special"),
        ("archive", "archive", "archive_only"),
        ("current", "protected", "explicit_protection"),
    ] {
        let row = rows.iter().find(|v| v["path"] == path).unwrap();
        assert_eq!(row["outcome"], outcome, "{path}");
        assert_eq!(row["reason"], reason, "{path}");
    }
    ledger(
        root,
        vec![
            entry("child"),
            json!({"path":"alias","purpose":"protected","id":"protected"}),
        ],
    );
    let held: Value = serde_json::from_slice(&run(root, PREVIEW).stdout).unwrap();
    assert_eq!(held["candidates"], 0);
    assert_eq!(held["items"][1]["reason"], "unresolved_protection");
    assert_eq!(fs::read(root.join("eligible/file")).unwrap(), b"data");
    assert!(!root.join("reports").exists());
}
