//! 実際の Cargo が出力した構成を比較する。試行では時計だけを進める。
#![cfg(unix)]
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn xtask() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
    cmd.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    cmd
}

fn generate(root: &Path, debug: &str, feature: bool) -> PathBuf {
    let mut cmd = xtask();
    for key in [
        "RUSTC",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "CARGO_BUILD_TARGET",
    ] {
        cmd.env_remove(key);
    }
    cmd.env("CARGO_INCREMENTAL", "1")
        .env("CARGO_PROFILE_DEV_DEBUG", debug)
        .args(["artifacts", "run", "--cache", "--runs"])
        .arg(root)
        .arg("--input")
        .arg(root.join("Cargo.lock"))
        .args([
            "--",
            "cargo",
            "build",
            "--locked",
            "--message-format=json",
            "--offline",
            "--manifest-path",
        ])
        .arg(root.join("Cargo.toml"));
    if feature {
        cmd.args(["--features", "extra"]);
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    PathBuf::from(String::from_utf8(out.stdout).unwrap().trim())
}

fn preview(dir: &Path, catalog: &Value) -> Value {
    let file = dir.parent().unwrap().join("catalog.json");
    fs::write(&file, serde_json::to_vec(catalog).unwrap()).unwrap();
    let out = xtask()
        .args(["clean-artifacts", "--expired", "--ledger"])
        .arg(dir.join("ledger.json"))
        .arg("--catalog")
        .arg(file)
        .args(["--dry-run", "--as-of", "2099-01-01T00:00:00Z"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice::<Value>(&out.stdout).unwrap()["items"][0].clone()
}

#[test]
fn all_active_profiles_and_references_are_checked() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
    fs::write(
        root.join("Cargo.toml"),
        r#"[package]
name="example_cache"
version="0.1.0"
edition="2021"
[features]
extra=[]
"#,
    )
    .unwrap();
    fs::write(
        root.join("Cargo.lock"),
        "version = 4\n[[package]]\nname=\"example_cache\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    let old = generate(&root, "2", false);
    let different = generate(&root, "0", true);
    let same = generate(&root, "2", false);
    let id = |d: &Path| d.file_name().unwrap().to_str().unwrap().to_owned();
    let mut catalog = json!({"version":1,"complete":true,"active":[id(&different)],
        "retired":{(id(&old)):"2090-01-01T00:00:00Z"},"protected":[],"binaries":[]});
    let item = preview(&old, &catalog);
    assert_eq!(item["path"], "target");
    assert_eq!(item["rules"], json!(["obsolete"]));
    assert_eq!(item["outcome"], "candidate");
    catalog["active"] = json!([id(&different), id(&same)]);
    let item = preview(&old, &catalog);
    assert_eq!(item["rules"], json!(["incremental"]));
    assert_eq!(item["path"], "target/debug/incremental");
    assert_eq!(preview(&same, &catalog)["outcome"], "protected");
    catalog["complete"] = json!(false);
    assert_eq!(preview(&old, &catalog)["reason"], "incomplete_catalog");
    catalog["complete"] = json!(true);
    let binary = root.join("current");
    fs::write(&binary, old.join("target/debug").to_str().unwrap()).unwrap();
    catalog["binaries"] = json!([binary]);
    assert_eq!(preview(&old, &catalog)["reason"], "current_reference");
    fs::write(different.join("cargo.jsonl"), "unknown").unwrap();
    assert_eq!(preview(&old, &catalog)["outcome"], "undetermined");
    assert!(old.join("target/debug/example_cache").is_file());
}

#[test]
fn deletion_refuses_manual_ledger_and_synthetic_time() {
    use std::os::unix::fs::MetadataExt;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let d = root.join("reml-check.manual");
    fs::create_dir(&d).unwrap();
    fs::write(
        d.join("ledger.json"),
        r#"{"schema":"reml.artifacts.ledger/1","entries":[]}"#,
    )
    .unwrap();
    for extra in [&[][..], &["--as-of", "2099-01-01T00:00:00Z"][..]] {
        let out = xtask()
            .args(["clean-artifacts", "--expired", "--ledger"])
            .arg(d.join("ledger.json"))
            .arg("--allow-root")
            .arg(&root)
            .arg("--device")
            .arg(root.metadata().unwrap().dev().to_string())
            .args(extra)
            .output()
            .unwrap();
        assert!(!out.status.success());
    }
    assert_eq!(fs::read_dir(d).unwrap().count(), 1);
}
