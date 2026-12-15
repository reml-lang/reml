//! 実際の Cargo が共有するワークスペース出力と別指定の中間出力を確認する。
use serde_json::Value;
use std::{fs, path::Path, process::Command};

#[test]
fn status_tracks_cargo_outputs_without_modifying_them() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().canonicalize().unwrap();
    let target = dir.join("output");
    let build = dir.join("build");
    fs::create_dir(&target).unwrap();
    fs::create_dir(&build).unwrap();
    fs::write(target.join("app"), b"app").unwrap();
    fs::write(build.join("object"), b"obj!").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .env("CARGO_TARGET_DIR", &target)
        .env("CARGO_BUILD_BUILD_DIR", &build)
        .args([
            "artifacts",
            "status",
            "--manifest-path",
            "Cargo.toml",
            "--manifest-path",
            "compiler/syntax/Cargo.toml",
            "--root",
            "run",
            "test",
        ])
        .arg(&target);
    let first = command.output().unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let doc: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(doc["measured_bytes"], 7);
    assert_eq!(doc["outputs"].as_array().unwrap().len(), 2);
    assert_eq!(doc["outputs"][1]["sources"].as_array().unwrap().len(), 3);
    let previous = dir.join("previous.json");
    fs::write(&previous, &first.stdout).unwrap();
    let second = command.arg("--previous").arg(&previous).output().unwrap();
    assert!(second.status.success());
    let doc: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert!(doc["outputs"]
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["delta_bytes"] == 0));
    assert_eq!(fs::read(&previous).unwrap(), first.stdout);
    assert_eq!(fs::read(target.join("app")).unwrap(), b"app");
    assert_eq!(fs::read(build.join("object")).unwrap(), b"obj!");
    assert_eq!(fs::read_dir(target).unwrap().count(), 1);
    assert_eq!(fs::read_dir(build).unwrap().count(), 1);
}
