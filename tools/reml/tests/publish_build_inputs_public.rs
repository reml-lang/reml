//! 公開ビルドの入力と配布先へ送る内容の違いを CLI から照合する。

#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Project {
    root: PathBuf,
    metadata: PathBuf,
    artifacts: PathBuf,
}

impl Project {
    fn build(&self) -> Value {
        self.build_with(&[])
    }

    fn build_with(&self, extra: &[&str]) -> Value {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["build", "--profile", "dev"])
            .args(extra)
            .arg("--keep-artifacts")
            .arg(&self.artifacts)
            .arg("--emit-metadata")
            .arg(&self.metadata)
            .arg(&self.root)
            .output()
            .expect("公開ビルドを起動");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice(&fs::read(&self.metadata).unwrap()).expect("ビルド記録の JSON")
    }

    fn publish_command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
        command
            .arg("publish")
            .arg("--project")
            .arg(&self.root)
            .arg("--metadata")
            .arg(&self.metadata)
            .args(["--signing-key", &"11".repeat(32), "--output", "json"]);
        command
    }

    fn publish(&self) -> Output {
        self.publish_command()
            .arg("--dry-run")
            .output()
            .expect("公開ドライランを起動")
    }

    fn preview(&self) -> Value {
        let result = self.publish();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice(&result.stdout).expect("公開ドライランの JSON")
    }
}

fn denial(output: Output, reason: &str) {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(reason),
        "{output:?}"
    );
}

fn digest(path: &Path) -> String {
    format!("{:x}", Sha256::digest(fs::read(path).unwrap()))
}

fn verify_signature(plan: &Value) {
    fn decode<const N: usize>(hex: &str) -> [u8; N] {
        assert_eq!(hex.len(), N * 2);
        std::array::from_fn(|index| u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap())
    }
    let key =
        ed25519_dalek::VerifyingKey::from_bytes(&decode(plan["public_key"].as_str().unwrap()))
            .unwrap();
    let signature =
        ed25519_dalek::Signature::from_bytes(&decode(plan["signature"].as_str().unwrap()));
    let payload = serde_json::json!({
        "schema": plan["schema"],
        "package": plan["package"],
        "metadata": plan["metadata"],
        "distribution": plan["distribution"],
    });
    key.verify_strict(&serde_json::to_vec(&payload).unwrap(), &signature)
        .unwrap();
}

#[test]
fn publication_separates_build_inputs_and_distribution_contents() {
    let directory = tempfile::tempdir().unwrap();
    let project = Project {
        root: directory.path().join("package"),
        metadata: directory.path().join("build.json"),
        artifacts: directory.path().join("artifacts"),
    };
    let created = Command::new(env!("CARGO_BIN_EXE_reml"))
        .arg("new")
        .arg(&project.root)
        .output()
        .expect("新規プロジェクトを作成");
    assert!(created.status.success(), "{created:?}");

    let source_path = project.root.join("src/main.reml");
    let manifest_path = project.root.join("reml.toml");
    let source_manifest = fs::read_to_string(&manifest_path).unwrap();
    fs::write(
        &manifest_path,
        source_manifest.replace("[project]", "[project]\nlicense = \"MIT\""),
    )
    .unwrap();
    let program = project.artifacts.join("program");
    let source = fs::read_to_string(&source_path).unwrap();
    let dependency = directory.path().join("dependency.artifact");
    let index = directory.path().join("index.json");
    fs::write(&dependency, b"locked dependency").unwrap();
    fs::write(
        &index,
        serde_json::json!({
            "packages": {"fixture.asset": [{
                "version": "1.0.0",
                "checksum": format!("sha256:{}", digest(&dependency)),
                "artifact": "dependency.artifact"
            }]}
        })
        .to_string(),
    )
    .unwrap();
    let added = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["add", "fixture.asset@^1", "--project"])
        .arg(&project.root)
        .arg("--offline-index")
        .arg(index)
        .output()
        .unwrap();
    assert!(added.status.success(), "{added:?}");
    let lock_path = project.root.join("reml.lock");
    let locked_artifact = project
        .root
        .join(".reml/packages/fixture.asset/1.0.0/package.artifact");
    let manifest = fs::read_to_string(&manifest_path).unwrap();
    let build = project.build();
    let program_digest = digest(&program);
    assert!(build["digests"]
        .as_object()
        .unwrap()
        .values()
        .any(|value| value.as_str() == Some(program_digest.as_str())));
    let original = project.preview();
    assert_eq!(original["distribution"]["license"], "MIT");
    for (declaration, diagnostic) in [
        ("", "publish.license.missing"),
        ("license = 15\n", "publish.license.invalid"),
        ("license = \"MIT AND )\"\n", "publish.license.invalid"),
    ] {
        fs::write(
            &manifest_path,
            manifest.replace("license = \"MIT\"\n", declaration),
        )
        .unwrap();
        denial(project.publish(), diagnostic);
    }
    fs::write(
        &manifest_path,
        manifest.replace("license = \"MIT\"", "license = \"Apache-2.0 OR MIT\""),
    )
    .unwrap();
    let relicensed = project.preview();
    assert_eq!(relicensed["distribution"]["license"], "Apache-2.0 OR MIT");
    assert_eq!(
        relicensed["revalidation"]["changed_distribution_inputs"],
        serde_json::json!(["project.license"])
    );
    assert_eq!(
        relicensed["metadata"]["digests"],
        original["metadata"]["digests"]
    );
    verify_signature(&relicensed);
    fs::write(&manifest_path, &manifest).unwrap();

    let lock = fs::read(&lock_path).unwrap();
    let locked_bytes = fs::read(&locked_artifact).unwrap();
    fs::write(&locked_artifact, b"new dependency content").unwrap();
    denial(project.publish(), "resolver.artifact.checksum_mismatch");
    let mut replacement: Value = serde_json::from_slice(&lock).unwrap();
    replacement["packages"][0]["checksum"] =
        serde_json::json!(format!("sha256:{}", digest(&locked_artifact)));
    fs::write(&lock_path, replacement.to_string()).unwrap();
    denial(project.publish(), "fixture.asset/1.0.0/package.artifact");
    fs::write(&lock_path, lock).unwrap();
    fs::write(&locked_artifact, locked_bytes).unwrap();

    fs::write(
        &manifest_path,
        format!("{manifest}\n# コメントだけの変更\n"),
    )
    .unwrap();
    assert_eq!(project.preview()["signature"], original["signature"]);
    assert_eq!(digest(&program), program_digest);

    let readme = project.root.join("README.md");
    fs::write(&readme, "配布に添える説明\n").unwrap();
    let documented = project.preview();
    assert_ne!(documented["signature"], original["signature"]);
    assert_eq!(
        documented["revalidation"]["changed_distribution_inputs"],
        serde_json::json!(["README.md"])
    );
    assert_eq!(documented["revalidation"]["reused_binary"], true);
    assert_eq!(
        documented["distribution"]["files"]["README.md"]["contents"],
        "配布に添える説明\n"
    );
    assert_eq!(digest(&program), program_digest);
    assert_eq!(project.preview(), documented);

    let renamed = manifest.replacen("version = ", "description = \"配布の説明\"\nversion = ", 1);
    fs::write(&manifest_path, &renamed).unwrap();
    let described = project.preview();
    assert_ne!(described["signature"], documented["signature"]);
    verify_signature(&described);
    assert_eq!(digest(&program), program_digest);

    let registry = directory.path().join("registry");
    let policy = directory.path().join("policy.json");
    let token = "publish-fixture";
    fs::write(
        &policy,
        serde_json::json!({
            "schema":"reml.registry-policy/1",
            "publishers": {"fixture": {
                "token_sha256": format!("{:x}", Sha256::digest(token.as_bytes())),
                "namespaces": [],
                "unqualified": true
            }}
        })
        .to_string(),
    )
    .unwrap();
    let initialized = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["registry", "init", "--registry-dir"])
        .arg(&registry)
        .arg("--policy")
        .arg(policy)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    let published = project
        .publish_command()
        .args(["--token", token, "--registry-dir"])
        .arg(&registry)
        .output()
        .unwrap();
    assert!(published.status.success(), "{published:?}");
    let index: Value =
        serde_json::from_slice(&fs::read(registry.join("index.json")).unwrap()).unwrap();
    let release = &index["packages"]["package"][0];
    let packaged = registry.join(release["distribution"].as_str().unwrap());
    let bundled: Value = serde_json::from_slice(&fs::read(&packaged).unwrap()).unwrap();
    assert_eq!(bundled, described["distribution"]);
    assert_eq!(
        packaged.file_name().unwrap().to_str().unwrap(),
        digest(&packaged)
    );
    assert_eq!(
        digest(&registry.join(release["artifact"].as_str().unwrap())),
        program_digest
    );

    fs::write(&source_path, source.replace("  0", "  1")).unwrap();
    denial(project.publish(), "src/main.reml");
    project.build();
    assert_ne!(digest(&program), program_digest);
    project.preview();

    fs::write(
        &manifest_path,
        format!("{renamed}\n[execution]\ntarget = \"wasm32-unknown-unknown\"\n"),
    )
    .unwrap();
    denial(project.publish(), "target");
    fs::write(&manifest_path, renamed).unwrap();

    project.build_with(&["--dependency", readme.to_str().unwrap()]);
    fs::write(&readme, "ビルド入力にもなっている説明\n").unwrap();
    denial(project.publish(), "external:");
    fs::write(&readme, "配布に添える説明\n").unwrap();

    fs::write(&program, b"replaced artifact").unwrap();
    denial(project.publish(), "publish.artifact");
    fs::remove_file(&project.metadata).unwrap();
    denial(project.publish(), "publish.metadata");
}

#[test]
fn license_policy_uses_shipped_contents_and_matches_the_entire_exception_scope() {
    use serde_json::json;

    let dir = tempfile::tempdir().unwrap();
    let project = Project {
        root: dir.path().join("publication"),
        metadata: dir.path().join("build.json"),
        artifacts: dir.path().join("artifacts"),
    };
    let created = Command::new(env!("CARGO_BIN_EXE_reml"))
        .arg("new")
        .arg(&project.root)
        .output()
        .unwrap();
    assert!(created.status.success(), "{created:?}");
    let manifest = project.root.join("reml.toml");
    let source = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        source.replace("[project]", "[project]\nlicense = \"MIT\""),
    )
    .unwrap();
    let built = project.build();
    let artifact_hash = built["digests"]["program"].as_str().unwrap();
    fs::write(project.root.join("vendor.txt"), "同梱する試験用ファイル").unwrap();
    fs::write(
        project.root.join("test-only.txt"),
        "配布しない試験用ファイル",
    )
    .unwrap();
    let inventory = project.root.join("distribution-components.json");

    let registry = dir.path().join("registry");
    let registry_policy = dir.path().join("registry-policy.json");
    let token = "license-policy-test";
    fs::write(
        &registry_policy,
        serde_json::to_vec(&json!({
            "schema":"reml.registry-policy/1",
            "publishers":{"fixture":{
                "token_sha256":format!("{:x}", Sha256::digest(token.as_bytes())),
                "unqualified":true
            }}
        }))
        .unwrap(),
    )
    .unwrap();
    let initialized = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["registry", "init", "--registry-dir"])
        .arg(&registry)
        .arg("--policy")
        .arg(&registry_policy)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");

    let policy = registry.join("license-policy.json");
    let mut rules = json!({
        "version":"2026-12-fixture",
        "effective_from_unix":1,
        "rules":[{"id":"fixture-1","package_license":"MIT","bundled_license":"GPL-3.0-only"}],
        "reviewers":["fixture-reviewer"],
        "exceptions":[]
    });
    fs::write(&policy, serde_json::to_vec(&rules).unwrap()).unwrap();
    let mut contents = json!({
        "include":[],
        "components":[
            {"package":"fixture.vendor","version":"2.0.0","license":"GPL-3.0-only","files":["vendor.txt"]},
            {"package":"fixture.test","version":"1.0.0","license":"GPL-3.0-only","files":["test-only.txt"]}
        ]
    });
    let run = |dry_run: bool, expected| -> Value {
        let mut command = project.publish_command();
        command.arg("--registry-dir").arg(&registry);
        if dry_run {
            command.arg("--dry-run");
        } else {
            command.args(["--token", token]);
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(expected), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    };
    fs::write(&inventory, serde_json::to_vec(&contents).unwrap()).unwrap();
    let excluded = run(true, 0);
    assert_eq!(excluded["license_decision"]["status"], "allowed");
    assert!(excluded["distribution"]["files"]
        .get("test-only.txt")
        .is_none());
    rules["effective_from_unix"] = json!(4_102_444_800_u64);
    fs::write(&policy, serde_json::to_vec(&rules).unwrap()).unwrap();
    let forthcoming = run(true, 1);
    assert_eq!(
        forthcoming["license_decision"]["findings"][0]["rule"],
        "policy.not_effective"
    );
    assert_eq!(
        forthcoming["license_decision"]["effective_from_unix"],
        4_102_444_800_u64
    );
    rules["effective_from_unix"] = json!(1);
    fs::write(&policy, serde_json::to_vec(&rules).unwrap()).unwrap();

    let before = fs::read(registry.join("index.json")).unwrap();
    contents["include"] = json!(["vendor.txt"]);
    fs::write(&inventory, serde_json::to_vec(&contents).unwrap()).unwrap();
    let rejected = run(true, 1);
    assert_eq!(rejected["license_decision"]["status"], "rejected");
    assert_eq!(
        rejected["license_decision"]["policy_version"],
        "2026-12-fixture"
    );
    assert_eq!(rejected["license_decision"]["effective_from_unix"], 1);
    assert_eq!(
        rejected["license_decision"]["findings"][0]["component"],
        "fixture.vendor@2.0.0"
    );
    assert_eq!(
        rejected["license_decision"]["findings"][0]["rule"],
        "fixture-1"
    );
    assert_eq!(
        rejected["license_decision"]["findings"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(run(false, 1)["status"], "rejected");
    assert_eq!(fs::read(registry.join("index.json")).unwrap(), before);

    contents["components"][0]["license"] = json!("LicenseRef-Private-Fixture");
    fs::write(&inventory, serde_json::to_vec(&contents).unwrap()).unwrap();
    let review = run(false, 1);
    assert_eq!(review["status"], "review_required");
    assert_eq!(
        review["license_decision"]["findings"][0]["rule"],
        "license.custom"
    );
    assert_eq!(fs::read(registry.join("index.json")).unwrap(), before);
    rules["exceptions"] = json!([{
        "rule":"license.custom", "package":rejected["package"], "version":"0.1.0",
        "distribution_sha256":review["license_decision"]["distribution_sha256"],
        "artifact_sha256":artifact_hash, "reviewer":"fixture-reviewer",
        "evidence":"独自ライセンスの本文を確認した試験記録"
    }]);
    fs::write(&policy, serde_json::to_vec(&rules).unwrap()).unwrap();
    assert_eq!(
        run(true, 0)["license_decision"]["exceptions"],
        json!(["license.custom"])
    );
    rules["exceptions"] = json!([]);
    contents["components"][0]["license"] = json!("GPL-3.0-only");
    fs::write(&inventory, serde_json::to_vec(&contents).unwrap()).unwrap();

    let approval = json!({
        "rule":"fixture-1", "package":rejected["package"], "version":"0.1.0",
        "distribution_sha256":rejected["license_decision"]["distribution_sha256"],
        "artifact_sha256":artifact_hash, "reviewer":"fixture-reviewer",
        "evidence":"配布許諾の試験用審査記録"
    });
    for (field, value) in [
        ("package", json!("another-package")),
        ("version", json!("0.2.0")),
        ("artifact_sha256", json!("0".repeat(64))),
        ("distribution_sha256", json!("1".repeat(64))),
    ] {
        let mut mismatched = approval.clone();
        mismatched[field] = value;
        rules["exceptions"] = json!([mismatched]);
        fs::write(&policy, serde_json::to_vec(&rules).unwrap()).unwrap();
        assert_eq!(run(true, 1)["license_decision"]["status"], "rejected");
    }
    rules["version"] = json!("2026-12-fixture-revised");
    rules["effective_from_unix"] = json!(2);
    rules["exceptions"] = json!([approval]);
    fs::write(&policy, serde_json::to_vec(&rules).unwrap()).unwrap();
    let approved = run(true, 0);
    assert_eq!(
        approved["license_decision"]["exceptions"],
        json!(["fixture-1"])
    );
    assert_eq!(approved["license_decision"]["effective_from_unix"], 2);
    assert_eq!(
        approved["license_decision"]["policy_version"],
        "2026-12-fixture-revised"
    );
    fs::write(project.root.join("vendor.txt"), "更新した同梱ファイル").unwrap();
    assert_eq!(run(false, 1)["status"], "rejected");
    fs::write(project.root.join("vendor.txt"), "同梱する試験用ファイル").unwrap();
    let receipt = run(false, 0);
    assert_eq!(receipt["status"], "published");
    assert_eq!(receipt["license_decision"], approved["license_decision"]);
}
