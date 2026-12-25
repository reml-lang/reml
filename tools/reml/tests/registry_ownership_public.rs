//! 公開 CLI から配布制限、管理者の移管、旧名とロックの保持を照合する。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use reml_contracts::build::{
    BuildArtifactKind, ProjectArtifactMetadata, RunArtifactMetadata, RUN_ARTIFACT_METADATA_SCHEMA,
};
use reml_contracts::cli::{BuildProfileId, CanonicalTarget};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(args)
        .output()
        .expect("公開CLIを実行する")
}

fn success(output: Output) -> Output {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn rejected(output: Output, code: &str) {
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(code),
        "{code}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn json_output(output: Output) -> Value {
    serde_json::from_slice(&success(output).stdout).expect("公開CLIのJSONを読む")
}

fn digest(value: &[u8]) -> String {
    format!("{:x}", Sha256::digest(value))
}

struct Publication {
    project: PathBuf,
    metadata: PathBuf,
}

impl Publication {
    fn new(fixture: &Path, label: &str, package: &str, version: &str, content: &[u8]) -> Self {
        let project = fixture.join(label);
        success(run(&["new", project.to_str().unwrap()]));
        let manifest = project.join("reml.toml");
        let text = fs::read_to_string(&manifest).unwrap();
        let text = text
            .replace("[project]", "[project]\nlicense = \"MIT\"")
            .replace(
                &format!("name = \"{label}\""),
                &format!("name = \"{package}\""),
            )
            .replace("version = \"0.1.0\"", &format!("version = \"{version}\""));
        fs::write(&manifest, &text).unwrap();
        let artifact = project.join("artifact");
        fs::create_dir(&artifact).unwrap();
        fs::write(artifact.join("program"), content).unwrap();
        let metadata = project.join("artifact.json");
        let payload = RunArtifactMetadata {
            schema: RUN_ARTIFACT_METADATA_SCHEMA.into(),
            compiler_version: env!("CARGO_PKG_VERSION").into(),
            profile: BuildProfileId::Dev,
            target: CanonicalTarget::Native,
            artifact_kind: BuildArtifactKind::NativeExecutable,
            artifact_path: artifact.to_str().unwrap().into(),
            digests: BTreeMap::from([("program".into(), digest(content))]),
            target_resolution: Some(reml_contracts::target_profile::ResolvedTargetProfile {
                selector: reml_contracts::cli::TargetSelector::Canonical(CanonicalTarget::Native),
                canonical_target: CanonicalTarget::Native,
                profile: None,
                source: "canonical".into(),
                origin: reml_contracts::target_profile::TargetProfileOrigin::Builtin,
            }),
            toolchain_versions: BTreeMap::new(),
            runtime_profiles: Vec::new(),
            project: Some(ProjectArtifactMetadata {
                manifest_sha256: digest(text.as_bytes()),
                lock_sha256: None,
                entry: "src/main.reml".into(),
                stdlib_revision: "current".into(),
                optimization: Some("0".into()),
                distribution_inputs: BTreeMap::new(),
                effective_inputs: reml_execution::project::capture_build_inputs(
                    &reml_execution::project::load_project_build_context(&project).unwrap(),
                )
                .unwrap(),
            }),
        };
        fs::write(&metadata, serde_json::to_vec(&payload).unwrap()).unwrap();
        Self { project, metadata }
    }

    fn publish(&self, root: &str, token: &str) -> Output {
        self.publish_with_options(root, token, &[])
    }

    fn publish_with_options(&self, root: &str, token: &str, extra: &[&str]) -> Output {
        let key = "11".repeat(32);
        let mut args = vec![
            "publish",
            "--project",
            self.project.to_str().unwrap(),
            "--metadata",
            self.metadata.to_str().unwrap(),
            "--signing-key",
            &key,
            "--registry-dir",
            root,
            "--token",
            token,
            "--output",
            "json",
        ];
        args.extend_from_slice(extra);
        run(&args)
    }
}

struct ReleaseEvidenceFixture {
    policy: PathBuf,
    evidence: PathBuf,
    artifact: PathBuf,
    policy_hash: String,
    artifact_hash: String,
}

impl ReleaseEvidenceFixture {
    fn new(root: &Path, artifact: &[u8]) -> Self {
        use ed25519_dalek::SigningKey;

        let policy = root.join("release-policy.json");
        let public_key = |seed| {
            let key = SigningKey::from_bytes(&[seed; 32]);
            hex(key.verifying_key().as_bytes())
        };
        let document = json!({
            "schema":"reml.release-policy/1","id":"fixture-release",
            "artifact_signers":{"builder":public_key(21)},
            "approvers":{"lead":public_key(22),"unlisted":public_key(23)},
            "gates":{
                "smoke":{"required":true,"owner":"runtime","recheck_method":"reml test",
                    "recheck_by_epoch_seconds":250,"exception_approvers":["lead"]},
                "notes":{"required":false,"owner":"release","recheck_method":"公開資料を照合",
                    "recheck_by_epoch_seconds":300}
            }
        })
        .to_string();
        fs::write(&policy, &document).unwrap();
        let artifact_hash = digest(artifact);
        let path = root.join("artifact.bin");
        fs::write(&path, artifact).unwrap();
        Self {
            policy,
            evidence: root.join("release-evidence.json"),
            artifact: path,
            policy_hash: digest(document.as_bytes()),
            artifact_hash,
        }
    }

    fn request(&self, state: Option<&str>) -> Value {
        let evidence = state.map_or_else(Vec::new, |state| {
            vec![json!({
                "gate":"smoke","status":state,"artifact_sha256":self.artifact_hash,
                "evidence_sha256":"a".repeat(64)
            })]
        });
        json!({
            "schema":"reml.promotion-request/3","artifact_sha256":self.artifact_hash,
            "artifact_signature":{"key_id":"builder","signature":sign(21,&(
                "reml.release-artifact/1",&self.policy_hash,&self.artifact_hash
            ))},
            "evidence":evidence,"approvals":[]
        })
    }

    fn approval(&self, approver: &str, gate: &str, expiry: u64, key: u8) -> Value {
        let evidence_hash = "a".repeat(64);
        let reason = "隔離環境で責任者が差分を照合した";
        json!({
            "gate":gate,"approver":approver,"artifact_sha256":self.artifact_hash,
            "evidence_sha256":evidence_hash,"expires_at_epoch_seconds":expiry,"reason":reason,
            "signature":sign(key,&("reml.release-exception/1",&self.policy_hash,gate,
                &self.artifact_hash,&evidence_hash,approver,reason,expiry))
        })
    }

    fn verify(&self, input: &Value, now: &str) -> (Option<i32>, Value) {
        fs::write(&self.evidence, input.to_string()).unwrap();
        let output = run(&[
            "release",
            "verify",
            self.evidence.to_str().unwrap(),
            "--policy",
            self.policy.to_str().unwrap(),
            "--artifact",
            self.artifact.to_str().unwrap(),
            "--now-epoch-seconds",
            now,
        ]);
        let parsed = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {output:?}"));
        (output.status.code(), parsed)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sign(seed: u8, payload: &impl serde::Serialize) -> String {
    use ed25519_dalek::{Signer, SigningKey};
    let key = SigningKey::from_bytes(&[seed; 32]);
    hex(&key.sign(&serde_json::to_vec(payload).unwrap()).to_bytes())
}

#[test]
fn release_evidence_preserves_unknown_and_checks_signed_exceptions_against_policy_and_artifact() {
    let directory = tempfile::tempdir().unwrap();
    let fixture = ReleaseEvidenceFixture::new(directory.path(), b"release bytes");
    let (code, held) = fixture.verify(&fixture.request(None), "100");
    assert_eq!(code, Some(1));
    assert_eq!(held["status"], "hold");
    assert_eq!(held["gates"]["smoke"]["original_status"], "unknown");
    assert_eq!(
        held["gates"]["smoke"]["remediation"],
        json!({
            "owner":"runtime","recheck_method":"reml test","deadline_epoch_seconds":250,"overdue":false
        })
    );
    let (code, accepted) = fixture.verify(&fixture.request(Some("pass")), "100");
    assert_eq!(code, Some(0));
    assert_eq!(accepted["status"], "pass");
    assert_eq!(accepted["gates"]["notes"]["original_status"], "unknown");
    assert_eq!(accepted["gates"]["notes"]["required"], false);

    let mut exception = fixture.request(Some("fail"));
    exception["approvals"] = json!([fixture.approval("lead", "smoke", 200, 22)]);
    let (code, approved) = fixture.verify(&exception, "100");
    assert_eq!(code, Some(0));
    assert_eq!(approved["status"], "pass_with_exceptions");
    assert_eq!(approved["gates"]["smoke"]["original_status"], "fail");
    assert_eq!(
        approved["gates"]["smoke"]["approved_exception"]["approver"],
        "lead"
    );
    assert_eq!(
        approved["gates"]["smoke"]["approved_exception"]["artifact_sha256"],
        fixture.artifact_hash
    );
    assert_eq!(approved["artifact_signature_verified"], true);

    let rejected_code = |input: &Value, now, expected: &str| {
        let (code, output) = fixture.verify(input, now);
        assert_eq!(code, Some(1));
        assert_eq!(output["status"], "fail", "{output}");
        assert!(
            output["problems"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item.as_str().unwrap().contains(expected)),
            "{output}"
        );
    };
    rejected_code(&exception, "200", "approval.expired");
    let mut invalid = exception.clone();
    invalid["approvals"][0]["artifact_sha256"] = "b".repeat(64).into();
    rejected_code(&invalid, "100", "approval.scope_mismatch");
    invalid = exception.clone();
    invalid["approvals"][0]["signature"] = "00".repeat(64).into();
    rejected_code(&invalid, "100", "approval.signature_invalid");
    invalid["approvals"] = json!([fixture.approval("unlisted", "smoke", 200, 23)]);
    rejected_code(&invalid, "100", "approval.unauthorized");
    invalid["approvals"] = json!([fixture.approval("lead", "wrong-item", 200, 22)]);
    rejected_code(&invalid, "100", "approval.gate_mismatch");
    invalid = fixture.request(None);
    invalid["approvals"] = exception["approvals"].clone();
    rejected_code(&invalid, "100", "approval.failure_unconfirmed");
    invalid = fixture.request(Some("pass"));
    invalid["artifact_signature"] = Value::Null;
    invalid["approvals"] = json!([fixture.approval("lead", "artifact_signature", 200, 22)]);
    rejected_code(&invalid, "100", "approval.prohibited");
    fs::write(&fixture.artifact, b"changed release bytes").unwrap();
    rejected_code(&exception, "100", "artifact.digest_mismatch");
}

#[test]
fn publication_with_release_evidence_uses_its_verified_artifact_and_audits_the_original_result() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("registry");
    let registry = root.to_str().unwrap();
    let policy = directory.path().join("registry-policy.json");
    let token = "fixture-release-publisher";
    fs::write(
        &policy,
        json!({
            "schema":"reml.registry-policy/1","publishers":{
                "fixture":{"token_sha256":digest(token.as_bytes()),"namespaces":["org.acme"]}
            }
        })
        .to_string(),
    )
    .unwrap();
    success(run(&[
        "registry",
        "init",
        "--registry-dir",
        registry,
        "--policy",
        policy.to_str().unwrap(),
    ]));
    let artifact = b"published release bytes";
    let release = Publication::new(
        directory.path(),
        "v3-evidence",
        "org.acme/release",
        "1.0.0",
        artifact,
    );
    let fixture = ReleaseEvidenceFixture::new(directory.path(), artifact);
    let audit = directory.path().join("publish-audit.ndjson");
    let options = [
        "--release-policy",
        fixture.policy.to_str().unwrap(),
        "--release-evidence",
        fixture.evidence.to_str().unwrap(),
        "--audit-log",
        audit.to_str().unwrap(),
    ];
    fs::write(&fixture.evidence, fixture.request(None).to_string()).unwrap();
    let index = root.join("index.json");
    let before = fs::read(&index).unwrap();
    rejected(
        release.publish_with_options(registry, token, &options),
        "publish.release.rejected",
    );
    assert_eq!(fs::read(&index).unwrap(), before);
    let mut authorized = fixture.request(Some("fail"));
    authorized["approvals"] = json!([fixture.approval("lead", "smoke", u64::MAX - 1, 22)]);
    fs::write(&fixture.evidence, authorized.to_string()).unwrap();
    let result = json_output(release.publish_with_options(registry, token, &options));
    assert_eq!(result["status"], "published");
    assert_eq!(result["release"]["artifact_sha256"], fixture.artifact_hash);
    let records: Vec<Value> = fs::read_to_string(audit)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let approvals: Vec<_> = records
        .iter()
        .filter(|row| row["command"] == "publish.release_verify")
        .collect();
    assert_eq!(approvals[0]["result"], "hold");
    assert_eq!(approvals[1]["result"], "pass_with_exceptions");
    assert_eq!(
        approvals[1]["detail"]["gates"]["smoke"]["original_status"],
        "fail"
    );
}

#[test]
fn registry_discovery_uses_signed_release_metadata_and_install_rechecks_the_artifact() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("registry");
    let registry = root.to_str().unwrap();
    let policy = fixture.path().join("policy.json");
    let token = "fixture-discovery-publisher";
    fs::write(&policy, json!({
        "schema": "reml.registry-policy/1",
        "publishers": { "original": {"token_sha256": digest(token.as_bytes()), "namespaces": ["org.acme"]} }
    }).to_string()).unwrap();
    success(run(&[
        "registry",
        "init",
        "--registry-dir",
        registry,
        "--policy",
        policy.to_str().unwrap(),
    ]));

    let release = Publication::new(
        fixture.path(),
        "discoverable",
        "org.acme/parser",
        "1.0.0",
        b"parser",
    );
    let stable = ["--compatibility-level", "Stable"];
    assert_eq!(
        json_output(release.publish_with_options(registry, token, &stable))["status"],
        "published"
    );
    assert_eq!(
        json_output(release.publish_with_options(registry, token, &stable))["status"],
        "unchanged"
    );
    rejected(
        release.publish_with_options(registry, token, &["--compatibility-level", "Preview"]),
        "registry.release.conflict",
    );
    let index_path = root.join("index.json");
    let index = index_path.to_str().unwrap();
    let indexed: Value = serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap();
    let stored = &indexed["packages"]["org.acme/parser"][0];
    assert_eq!(stored["discovery"]["compatibility_level"], "Stable");
    assert_eq!(
        stored["discovery"]["targets"][0]["os"],
        std::env::consts::OS
    );
    assert_eq!(
        stored["discovery"]["targets"][0]["arch"],
        std::env::consts::ARCH
    );
    assert_eq!(stored["discovery"]["required_capabilities"], json!([]));

    let project = fixture.path().join("consumer");
    let consumer = project.to_str().unwrap();
    success(run(&["new", consumer]));
    let manifest = project.join("reml.toml");
    let original = fs::read(&manifest).unwrap();
    let lock = project.join("reml.lock");
    let old_lock = fs::read(&lock).ok();
    let recommendation = json_output(run(&[
        "add",
        "--suggest",
        "parser",
        "--registry-dir",
        registry,
        "--output",
        "json",
    ]));
    assert_eq!(recommendation["results"][0]["status"], "compatible");
    assert_eq!(
        recommendation["results"][0]["compatibility_level"],
        "Stable"
    );
    assert_eq!(fs::read(&manifest).unwrap(), original);
    assert_eq!(fs::read(&lock).ok(), old_lock);

    // 検索で適合していても、追加時には取得した実体を再検証する。
    fs::write(
        root.join(stored["artifact"].as_str().unwrap()),
        b"different",
    )
    .unwrap();
    rejected(
        run(&[
            "add",
            "org.acme/parser@1.0.0",
            "--project",
            consumer,
            "--offline-index",
            index,
        ]),
        "resolver.artifact.checksum_mismatch",
    );
    assert_eq!(fs::read(manifest).unwrap(), original);
    assert_eq!(fs::read(lock).ok(), old_lock);
}

#[test]
fn registry_discovery_ranks_matches_and_reports_native_wasm_and_approval_reasons() {
    let fixture = tempfile::tempdir().unwrap();
    let index = fixture.path().join("index.json");
    let runtime = format!("={}", env!("CARGO_PKG_VERSION"));
    let native = json!([{"kind":"native","os":std::env::consts::OS,"arch":std::env::consts::ARCH}]);
    let wasm = json!([{"kind":"wasm","target":"wasm32-unknown-unknown"}]);
    let foreign = json!([{"kind":"native","os":"foreign-os","arch":"foreign-arch"}]);
    let row = |version, level, targets: &Value, features: Value, caps: Value, downloads| {
        json!({
            "version":version, "description":"parse document", "downloads_last_30d":downloads,
            "discovery":{"compatibility_level":level,"runtime":runtime,"targets":targets,
                "features":features,"required_capabilities":caps,
                "dsl_capabilities":["net.connect"], "effects":["io"] }
        })
    };
    let rows = vec![
        row("1.0.0", "Stable", &native, json!([]), json!([]), 9_000_000),
        row("1.1.0", "Stable", &native, json!(["parse"]), json!([]), 4),
        row(
            "1.2.0",
            "Preview",
            &native,
            json!(["parse"]),
            json!([]),
            900_000,
        ),
        row(
            "1.3.0",
            "Experimental",
            &wasm,
            json!(["parse"]),
            json!(["net.connect"]),
            8,
        ),
        row("1.4.0", "Stable", &foreign, json!(["parse"]), json!([]), 9),
        row("1.5.0", "Stable", &native, json!(["parse"]), Value::Null, 7),
        json!({"version":"1.6.0","description":"parse document"}),
    ];
    fs::write(
        &index,
        json!({"packages":{"org.acme/document":rows}}).to_string(),
    )
    .unwrap();
    let path = index.to_str().unwrap();
    let search = |extra: &[&str]| {
        let mut args = vec![
            "registry",
            "search",
            "parse",
            "--offline-index",
            path,
            "--output",
            "json",
        ];
        args.extend_from_slice(extra);
        json_output(run(&args))["results"]
            .as_array()
            .unwrap()
            .clone()
    };
    let results = search(&[]);
    let by_version = |rows: &[Value], desired: &str| {
        rows.iter()
            .find(|row| row["version"] == desired)
            .unwrap()
            .clone()
    };
    assert_eq!(by_version(&results, "1.3.0")["status"], "requires_approval");
    assert_eq!(
        by_version(&search(&["--capability", "net.connect"]), "1.3.0")["status"],
        "compatible"
    );
    assert_eq!(
        by_version(&search(&["--no-wasm"]), "1.3.0")["status"],
        "excluded"
    );
    assert_eq!(by_version(&results, "1.4.0")["status"], "excluded");
    assert_eq!(by_version(&results, "1.5.0")["status"], "unverified");
    assert_eq!(by_version(&results, "1.6.0")["status"], "unverified");
    assert_eq!(
        by_version(&search(&["--runtime-version", "99.0.0"]), "1.1.0")["status"],
        "excluded"
    );
    assert_eq!(
        search(&["--dsl-capability", "net.connect", "--effect", "io"]).len(),
        6
    );

    let suggested = json_output(run(&[
        "add",
        "--suggest",
        "parse",
        "--offline-index",
        path,
        "--output",
        "json",
    ]));
    let recommended = suggested["results"].as_array().unwrap();
    assert_eq!(
        recommended
            .iter()
            .map(|row| row["version"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["1.1.0", "1.2.0", "1.0.0"]
    );
    assert_eq!(recommended[0]["downloads_last_30d"], 4);
    assert_eq!(recommended[0]["matches"][0], "機能の一致 parse");
    let human = success(run(&[
        "registry",
        "search",
        "parse",
        "--offline-index",
        path,
    ]));
    let human = String::from_utf8(human.stdout).unwrap();
    assert!(human.contains("1.3.0 · Experimental · 要承認"));
    assert!(human.contains("承認が必要なCapability net.connect"));
    assert!(human.contains("過去30日のダウンロード数 4"));
}

#[test]
fn registry_discovery_queries_the_configured_search_endpoint() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    let fixture = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = format!("http://{}/packages", listener.local_addr().unwrap());
    let audit = fixture.path().join("search.ndjson");
    let audit = audit.to_str().unwrap();
    rejected(
        run(&["registry", "search", "parse", "--registry", &server]),
        "registry.network.capability_required",
    );
    let handle = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&socket);
        let mut request = String::new();
        reader.read_line(&mut request).unwrap();
        assert_eq!(
            request.trim_end(),
            "GET /packages/v1/search?q=parse+text&capability=net.connect&effect=io HTTP/1.0"
        );
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap() == 0 || header == "\r\n" {
                break;
            }
        }
        let body = r#"{"packages":{}}"#;
        write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    });
    let result = json_output(run(&[
        "registry",
        "search",
        "parse text",
        "--registry",
        &server,
        "--dsl-capability",
        "net.connect",
        "--effect",
        "io",
        "--network-capability",
        "--audit-log",
        audit,
        "--output",
        "json",
    ]));
    assert_eq!(result["results"], json!([]));
    handle.join().unwrap();
    let event: Value = serde_json::from_str(fs::read_to_string(audit).unwrap().trim()).unwrap();
    assert_eq!(event["command"], "registry.search");
    assert_eq!(event["subject"], server);
}

#[test]
fn publication_resumes_partial_upload_and_reuses_the_verified_object_for_a_new_version() {
    use reml_execution::registry::{
        append_registry_upload, begin_registry_upload, finish_registry_upload, PublicationStart,
        PublishPlan, UploadChunk,
    };
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread;
    use std::time::{Duration, Instant};

    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("registry");
    let registry_dir = root.to_str().unwrap();
    let policy = fixture.path().join("policy.json");
    let token = "upload-fixture-token";
    fs::write(
        &policy,
        json!({"schema":"reml.registry-policy/1","publishers":{
            "fixture":{"token_sha256":digest(token.as_bytes()),"namespaces":["org.acme"]}
        }})
        .to_string(),
    )
    .unwrap();
    success(run(&[
        "registry",
        "init",
        "--registry-dir",
        registry_dir,
        "--policy",
        policy.to_str().unwrap(),
    ]));

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let scope = format!("http://{}/publish", listener.local_addr().unwrap());
    let second_scope = format!("{scope}-other");
    let content: Vec<_> = (0..(2 * 256 * 1024 + 17))
        .map(|index| (index % 251) as u8)
        .collect();
    let checksum = digest(&content);
    let original = Publication::new(
        fixture.path(),
        "original",
        "org.acme/upload",
        "1.0.0",
        &content,
    );
    let newer = Publication::new(
        fixture.path(),
        "newer",
        "org.acme/upload",
        "1.1.0",
        &content,
    );
    let audit_path = fixture.path().join("upload-audit.ndjson");
    let publish = |publication: &Publication, url: &str, dry_run: bool| {
        let mut args = vec![
            "publish",
            "--project",
            publication.project.to_str().unwrap(),
            "--metadata",
            publication.metadata.to_str().unwrap(),
            "--signing-key",
            "1111111111111111111111111111111111111111111111111111111111111111",
            "--registry",
            url,
            "--output",
            "json",
        ];
        if dry_run {
            args.push("--dry-run");
        } else {
            args.extend_from_slice(&[
                "--token",
                token,
                "--network-capability",
                "--audit-log",
                audit_path.to_str().unwrap(),
            ]);
        }
        run(&args)
    };
    let original_plan = json_output(publish(&original, &scope, true));
    let other_plan = json_output(publish(&original, &second_scope, true));
    assert_ne!(
        original_plan["idempotency_key"],
        other_plan["idempotency_key"]
    );
    assert_eq!(original_plan["publication_artifact"]["sha256"], checksum);
    let mut conflicting_plan = original_plan.clone();
    conflicting_plan["distribution"]["description"] = json!("同じキーですが異なる配布内容");
    let conflicting_plan: PublishPlan = serde_json::from_value(conflicting_plan).unwrap();
    let conflict = begin_registry_upload(&root, &scope, token, &conflicting_plan).unwrap_err();
    assert!(conflict.contains("registry.publish.replay_conflict"));
    let first_key = original_plan["idempotency_key"]
        .as_str()
        .unwrap()
        .to_string();

    let server_root = root.clone();
    let registry_url = scope.clone();
    let server_key = first_key.clone();
    let size = content.len() as u64;
    let server = thread::spawn(move || {
        let expected = [
            "begin", "chunk", "begin", "chunk", "chunk", "complete", "begin", "begin", "complete",
            "begin",
        ];
        for (ordinal, kind) in expected.into_iter().enumerate() {
            let deadline = Instant::now() + Duration::from_secs(15);
            let stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("公開要求の接続がありませんでした {error}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split_whitespace().nth(1).unwrap();
            let mut length = None;
            let mut authenticated = false;
            loop {
                let mut header = String::new();
                assert_ne!(reader.read_line(&mut header).unwrap(), 0);
                if header.trim().is_empty() {
                    break;
                }
                if let Some(value) = header.strip_prefix("Content-Length: ") {
                    length = Some(value.trim().parse::<usize>().unwrap());
                }
                authenticated |= header.trim_end() == format!("Authorization: Bearer {token}");
            }
            assert!(authenticated);
            let mut bytes = vec![0; length.unwrap()];
            reader.read_exact(&mut bytes).unwrap();
            let response = match kind {
                "begin" => {
                    assert_eq!(path, "/publish");
                    let plan: PublishPlan = serde_json::from_slice(&bytes).unwrap();
                    let response =
                        begin_registry_upload(&server_root, &registry_url, token, &plan).unwrap();
                    match &response {
                        PublicationStart::Upload(progress) => match ordinal {
                            0 => assert_eq!(progress.received, 0),
                            2 => assert_eq!(progress.received, 256 * 1024),
                            7 => {
                                assert!(progress.reused);
                                assert_eq!(progress.received, size);
                            }
                            _ => panic!("公開済みの受領証が必要です"),
                        },
                        PublicationStart::Complete(receipt) => {
                            assert!(ordinal == 6 || ordinal == 9);
                            assert_eq!(receipt.status, "unchanged");
                        }
                    }
                    serde_json::to_vec(&response).unwrap()
                }
                "chunk" => {
                    let key = path.strip_prefix("/publish/uploads/").unwrap();
                    assert_eq!(key, server_key);
                    let chunk: UploadChunk = serde_json::from_slice(&bytes).unwrap();
                    let expected_offset = match ordinal {
                        1 => 0,
                        3 => 256 * 1024,
                        4 => 2 * 256 * 1024,
                        _ => unreachable!(),
                    };
                    assert_eq!(chunk.offset, expected_offset);
                    let progress =
                        append_registry_upload(&server_root, &registry_url, token, key, &chunk)
                            .unwrap();
                    if ordinal == 1 {
                        let premature =
                            finish_registry_upload(&server_root, &registry_url, token, key)
                                .unwrap_err();
                        assert!(premature.contains("registry.upload.incomplete"));
                        let wrong = UploadChunk {
                            offset: 0,
                            data: "YQ==".into(),
                        };
                        let conflict =
                            append_registry_upload(&server_root, &registry_url, token, key, &wrong)
                                .unwrap_err();
                        assert!(
                            conflict.contains("registry.upload.chunk_conflict"),
                            "{conflict}"
                        );
                        let index: Value = serde_json::from_slice(
                            &fs::read(server_root.join("index.json")).unwrap(),
                        )
                        .unwrap();
                        assert_eq!(index["revision"], 0);
                    }
                    serde_json::to_vec(&progress).unwrap()
                }
                "complete" => {
                    let key = path
                        .strip_prefix("/publish/uploads/")
                        .unwrap()
                        .strip_suffix("/complete")
                        .unwrap();
                    let receipt =
                        finish_registry_upload(&server_root, &registry_url, token, key).unwrap();
                    assert_eq!(receipt.status, "published");
                    serde_json::to_vec(&receipt).unwrap()
                }
                _ => unreachable!(),
            };
            if ordinal == 1 || ordinal == 8 {
                continue;
            }
            write!(
                reader.get_mut(),
                "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n",
                response.len()
            )
            .unwrap();
            reader.get_mut().write_all(&response).unwrap();
        }
    });

    let first = json_output(publish(&original, &scope, false));
    assert_eq!(first["status"], "published");
    assert_eq!(first["release"]["revision"], 1);
    let replay = json_output(publish(&original, &scope, false));
    assert_eq!(replay["release"], first["release"]);
    assert_eq!(replay["status"], "unchanged");
    let index_path = root.join("index.json");
    let consumer = fixture.path().join("consumer");
    success(run(&["new", consumer.to_str().unwrap()]));
    success(run(&[
        "add",
        "org.acme/upload@=1.0.0",
        "--offline-index",
        index_path.to_str().unwrap(),
        "--project",
        consumer.to_str().unwrap(),
    ]));
    let lock = consumer.join("reml.lock");
    let locked = fs::read(&lock).unwrap();

    let second = json_output(publish(&newer, &scope, false));
    assert_eq!(second["status"], "unchanged");
    assert_eq!(second["release"]["version"], "1.1.0");
    assert_eq!(second["release"]["revision"], 2);
    assert_eq!(second["reused_artifacts"], json!([checksum]));
    server.join().unwrap();
    assert_eq!(
        fs::read(root.join("objects").join(&checksum)).unwrap(),
        content
    );
    let registered = fs::read(&index_path).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&registered).unwrap()["publication_receipts"]
            .as_object()
            .unwrap()
            .len(),
        2
    );

    let mismatch = Publication::new(
        fixture.path(),
        "mismatch",
        "org.acme/upload",
        "1.0.0",
        "異なるバイナリ".as_bytes(),
    );
    rejected(
        mismatch.publish(registry_dir, token),
        "registry.release.conflict",
    );
    fs::write(original.project.join("README.md"), "変更した配布説明").unwrap();
    rejected(
        original.publish(registry_dir, token),
        "registry.release.conflict",
    );
    assert_eq!(fs::read(&index_path).unwrap(), registered);
    success(run(&[
        "registry",
        "fetch",
        "--project",
        consumer.to_str().unwrap(),
        "--registry-dir",
        registry_dir,
    ]));
    assert_eq!(fs::read(&lock).unwrap(), locked);
    let audit = fs::read_to_string(audit_path).unwrap();
    assert_eq!(audit.matches("response_interrupted").count(), 2);
    assert!(!audit.contains(token));
}

#[test]
fn release_mutations_replay_the_committed_result_and_allow_authorized_lookup_after_expiry() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("registry");
    let registry = root.to_str().unwrap();
    let index = root.join("index.json");
    let policy = fixture.path().join("policy.json");
    fs::write(
        &policy,
        json!({"schema":"reml.registry-policy/1","publishers":{
            "owner":{"token_sha256":digest(b"fixture-owner"),"namespaces":["org.acme"]},
            "other":{"token_sha256":digest(b"fixture-other"),"namespaces":["org.acme"]}
        }})
        .to_string(),
    )
    .unwrap();
    success(run(&[
        "registry",
        "init",
        "--registry-dir",
        registry,
        "--policy",
        policy.to_str().unwrap(),
    ]));
    let publication = Publication::new(
        fixture.path(),
        "mutated",
        "org.acme/mutated",
        "1.0.0",
        b"artifact",
    );
    json_output(publication.publish(registry, "fixture-owner"));
    let release = "org.acme/mutated@1.0.0";
    let future = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 120)
        .to_string();
    let change = |token, key, expected, deadline, operation: &[&str]| {
        let mut arguments = vec![
            "registry",
            "update-release",
            release,
            "--registry-dir",
            registry,
            "--token",
            token,
            "--key",
            key,
            "--expected-revision",
            expected,
            "--deadline",
            deadline,
        ];
        arguments.extend_from_slice(operation);
        run(&arguments)
    };
    let lookup = |token, key| {
        run(&[
            "registry",
            "mutation-result",
            release,
            "--registry-dir",
            registry,
            "--token",
            token,
            "--key",
            key,
        ])
    };
    let yank = &["--operation", "yank", "--reason", "古い配布物"];
    let first = change("fixture-owner", "request-1", "1", &future, yank);
    assert!(first.status.success());
    let committed = fs::read(&index).unwrap();
    let replay = json_output(change("fixture-owner", "request-1", "1", &future, yank));
    assert_eq!(replay["revision"], 2);
    assert_eq!(replay["before_revision"], 1);
    assert_eq!(
        replay,
        serde_json::from_slice::<Value>(&first.stdout).unwrap()
    );
    assert_eq!(fs::read(&index).unwrap(), committed);

    rejected(
        change("fixture-owner", "request-1", "2", &future, yank),
        "ReplayConflict",
    );
    rejected(
        change(
            "fixture-owner",
            "request-1",
            "1",
            &future,
            &["--operation", "restore"],
        ),
        "ReplayConflict",
    );
    let stale = change("fixture-owner", "different-key", "1", &future, yank);
    let stale_message = String::from_utf8_lossy(&stale.stderr);
    assert!(stale_message.contains("期待した版 1、現在の版 2"));
    rejected(stale, "RevisionMismatch");
    rejected(
        change("fixture-other", "request-1", "1", "0", yank),
        "registry.owner.denied",
    );
    rejected(
        change("fixture-owner", "request-1", "1", "0", yank),
        "registry.mutation.deadline_expired",
    );
    rejected(
        lookup("fixture-other", "request-1"),
        "registry.owner.denied",
    );
    assert_eq!(json_output(lookup("fixture-owner", "request-1")), replay);
    let unknown = json_output(lookup("fixture-owner", "unrecorded"));
    assert_eq!(unknown["schema"], "reml.registry-mutation-result/1");
    assert_eq!(unknown["status"], "unknown");
    assert!(unknown["message"].as_str().unwrap().contains("読み直"));
    assert_eq!(fs::read(&index).unwrap(), committed);
    let recorded: Value = serde_json::from_slice(&committed).unwrap();
    assert_eq!(recorded["packages"]["org.acme/mutated"][0]["yanked"], true);
    assert_eq!(recorded["mutation_receipts"].as_object().unwrap().len(), 1);

    let proposed = json_output(run(&[
        "registry",
        "propose-transfer",
        "org.acme/mutated",
        "--registry-dir",
        registry,
        "--token",
        "fixture-owner",
        "--to",
        "other",
    ]));
    let transfer = proposed["id"].as_u64().unwrap().to_string();
    success(run(&[
        "registry",
        "accept-transfer",
        &transfer,
        "--registry-dir",
        registry,
        "--token",
        "fixture-other",
    ]));
    rejected(
        lookup("fixture-owner", "request-1"),
        "registry.owner.denied",
    );
    assert_eq!(json_output(lookup("fixture-other", "request-1")), replay);
}

#[test]
fn published_names_and_locked_artifacts_survive_approved_transfers() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("registry");
    let registry = root.to_str().unwrap();
    let policy = fixture.path().join("policy.json");
    fs::write(&policy, json!({
        "schema": "reml.registry-policy/1",
        "publishers": {
            "team": {"token_sha256": digest(b"test-team"), "namespaces": ["reml"]},
            "original": {"token_sha256": digest(b"test-original"), "namespaces": ["org.acme"]},
            "successor": {"token_sha256": digest(b"test-successor"), "namespaces": ["org.acme"]},
            "destination": {"token_sha256": digest(b"test-destination"), "namespaces": ["org.next", "community"]},
        },
    }).to_string()).unwrap();
    success(run(&[
        "registry",
        "init",
        "--registry-dir",
        registry,
        "--policy",
        policy.to_str().unwrap(),
    ]));
    let index = root.join("index.json");
    let index_path = index.to_str().unwrap();
    let inspect = |package| {
        json_output(run(&[
            "registry",
            "inspect",
            package,
            "--registry-dir",
            registry,
        ]))
    };

    let empty = fs::read(&index).unwrap();
    for (label, package) in [
        ("core", "core/parser"),
        ("std", "std/parser"),
        ("experimental", "experimental/parser"),
    ] {
        let publication = Publication::new(fixture.path(), label, package, "1.0.0", b"reserved");
        rejected(
            publication.publish(registry, "test-team"),
            "registry.namespace.reserved",
        );
    }
    assert_eq!(fs::read(&index).unwrap(), empty);

    let official = Publication::new(
        fixture.path(),
        "official",
        "reml/parser",
        "1.0.0",
        b"official",
    );
    rejected(
        official.publish(registry, "test-original"),
        "registry.namespace.denied",
    );
    rejected(
        official.publish(registry, "unverified"),
        "registry.auth.invalid",
    );
    json_output(official.publish(registry, "test-team"));
    let trusted = inspect("reml/parser");
    assert_eq!(trusted["official"], true);
    assert_eq!(trusted["releases"][0]["publisher"], "team");
    let community = Publication::new(
        fixture.path(),
        "community",
        "community/reml",
        "1.0.0",
        b"community",
    );
    json_output(community.publish(registry, "test-destination"));
    assert_eq!(inspect("community/reml")["official"], false);

    let old = "org.acme/std";
    let new = "org.next/std";
    let original = Publication::new(fixture.path(), "initial", old, "1.0.0", b"original payload");
    json_output(original.publish(registry, "test-original"));
    assert_eq!(
        json_output(original.publish(registry, "test-original"))["status"],
        "unchanged"
    );
    let consumer = fixture.path().join("consumer");
    let project = consumer.to_str().unwrap();
    success(run(&["new", project]));
    let add = |spec: &str, extra: &[&str]| {
        let mut args = vec![
            "add",
            spec,
            "--project",
            project,
            "--offline-index",
            index_path,
            "--output",
            "json",
        ];
        args.extend_from_slice(extra);
        run(&args)
    };
    json_output(add(old, &[]));
    let lock = consumer.join("reml.lock");
    let initial_lock = fs::read(&lock).unwrap();
    let lock_value: Value = serde_json::from_slice(&initial_lock).unwrap();
    let cached = consumer.join(lock_value["packages"][0]["artifact"].as_str().unwrap());
    assert_eq!(fs::read(&cached).unwrap(), b"original payload");

    let proposal = |from: &str, to: &str, extra: &[&str]| {
        let mut args = vec![
            "registry",
            "propose-transfer",
            old,
            "--to",
            to,
            "--registry-dir",
            registry,
            "--token",
            from,
        ];
        args.extend_from_slice(extra);
        run(&args)
    };
    let accept = |id: u64, token: &str| {
        run(&[
            "registry",
            "accept-transfer",
            &id.to_string(),
            "--registry-dir",
            registry,
            "--token",
            token,
        ])
    };
    rejected(
        proposal("test-successor", "destination", &[]),
        "registry.owner.denied",
    );
    rejected(
        proposal("test-original", "destination", &[]),
        "registry.namespace.denied",
    );
    let proposed = json_output(proposal("test-original", "successor", &[]));
    let id = proposed["id"].as_u64().unwrap();
    let pending = fs::read(&index).unwrap();
    rejected(
        accept(id, "test-original"),
        "registry.transfer.approver_mismatch",
    );
    assert_eq!(fs::read(&index).unwrap(), pending);
    let accepted = json_output(accept(id, "test-successor"));
    assert_eq!(json_output(accept(id, "test-successor")), accepted);
    rejected(
        original.publish(registry, "test-original"),
        "registry.owner.denied",
    );
    let updated = Publication::new(fixture.path(), "subsequent", old, "1.1.0", b"new payload");
    json_output(updated.publish(registry, "test-successor"));
    let same_name = inspect(old);
    assert_eq!(same_name["owner"], "successor");
    assert_eq!(same_name["releases"][0]["publisher"], "original");
    assert_eq!(same_name["releases"][1]["publisher"], "successor");
    assert_eq!(same_name["transfers"][0]["from"], "original");

    let restore = || {
        run(&[
            "registry",
            "fetch",
            "--registry-dir",
            registry,
            "--project",
            project,
        ])
    };
    fs::remove_file(&cached).unwrap();
    json_output(restore());
    assert_eq!(fs::read(&cached).unwrap(), b"original payload");
    assert_eq!(fs::read(&lock).unwrap(), initial_lock);

    let until = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3600)
        .to_string();
    let rename = json_output(proposal(
        "test-successor",
        "destination",
        &["--new-name", new, "--until", &until],
    ));
    json_output(accept(rename["id"].as_u64().unwrap(), "test-destination"));
    let retired = inspect(old);
    assert_eq!(retired["migration"]["destination"], new);
    assert_eq!(
        retired["migration"]["since_unix"],
        retired["transfers"][1]["accepted_unix"]
    );
    assert_eq!(
        retired["migration"]["until_unix"],
        until.parse::<u64>().unwrap()
    );
    rejected(
        updated.publish(registry, "test-successor"),
        "registry.name.retired",
    );
    rejected(
        updated.publish(registry, "test-original"),
        "registry.name.retired",
    );
    let replacement = Publication::new(
        fixture.path(),
        "renamed",
        new,
        "2.0.0",
        b"destination payload",
    );
    json_output(replacement.publish(registry, "test-destination"));
    rejected(
        run(&[
            "registry",
            "propose-transfer",
            new,
            "--to",
            "successor",
            "--new-name",
            old,
            "--until",
            &until,
            "--registry-dir",
            registry,
            "--token",
            "test-destination",
        ]),
        "registry.name.unavailable",
    );
    fs::remove_file(&cached).unwrap();
    json_output(restore());
    assert_eq!(fs::read(&cached).unwrap(), b"original payload");
    assert_eq!(fs::read(&lock).unwrap(), initial_lock);

    let notice = json_output(add(old, &["--dry-run"]));
    assert_eq!(notice["dependency"]["name"], old);
    assert_eq!(notice["migration"]["destination"], new);
    rejected(
        add("community/reml", &["--replace", old]),
        "resolver.migration.destination_mismatch",
    );
    assert_eq!(
        json_output(add(new, &["--replace", old, "--dry-run"]))["replaced"],
        old
    );
    assert_eq!(fs::read(&lock).unwrap(), initial_lock);
    assert_eq!(json_output(add(new, &["--replace", old]))["replaced"], old);
    let replaced: Value = serde_json::from_slice(&fs::read(&lock).unwrap()).unwrap();
    assert_eq!(replaced["packages"].as_array().unwrap().len(), 1);
    assert_eq!(replaced["packages"][0]["name"], new);
    assert_eq!(replaced["packages"][0]["version"], "2.0.0");
    let manifest = fs::read_to_string(consumer.join("reml.toml"))
        .unwrap()
        .parse::<toml_edit::DocumentMut>()
        .unwrap();
    assert!(manifest["dependencies"].get(old).is_none());
    assert!(manifest["dependencies"].get(new).is_some());
}

#[test]
fn signed_saved_policy_and_registry_precheck_agree_and_final_policy_can_change() {
    use ed25519_dalek::SigningKey;
    use reml_execution::registry::{
        check_registry_licenses, sign_license_policy, LicenseCheckRequest,
    };
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread;
    use std::time::Duration;

    let fixture = tempfile::tempdir().unwrap();
    let registry = fixture.path().join("registry");
    let authority = fixture.path().join("authority.json");
    let token = "policy-test";
    fs::write(
        &authority,
        json!({"schema":"reml.registry-policy/1","publishers":{"fixture":{
            "token_sha256":digest(token.as_bytes()),"namespaces":["org.acme"]
        }}})
        .to_string(),
    )
    .unwrap();
    success(run(&[
        "registry",
        "init",
        "--registry-dir",
        registry.to_str().unwrap(),
        "--policy",
        authority.to_str().unwrap(),
    ]));
    let original_index = fs::read(registry.join("index.json")).unwrap();
    let binary = b"checked native artifact";
    let publication = Publication::new(
        fixture.path(),
        "publication",
        "org.acme/policy",
        "1.0.0",
        binary,
    );
    fs::write(
        publication.project.join("vendor.txt"),
        "配布物に含める試験用ファイル",
    )
    .unwrap();
    fs::write(
        publication.project.join("distribution-components.json"),
        json!({
            "include":["vendor.txt"],
            "components":[{"package":"fixture.dep","version":"1.0.0","license":"GPL-3.0-only","files":["vendor.txt"]}]
        }).to_string(),
    ).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/publish", listener.local_addr().unwrap());
    let invoke = |extra: &[&str]| {
        let mut arguments = vec![
            "publish",
            "--project",
            publication.project.to_str().unwrap(),
            "--metadata",
            publication.metadata.to_str().unwrap(),
            "--signing-key",
            "1111111111111111111111111111111111111111111111111111111111111111",
            "--output",
            "json",
        ];
        arguments.extend_from_slice(extra);
        run(&arguments)
    };
    let offline = json_output(invoke(&["--dry-run", "--registry", &url]));
    assert_eq!(offline["license_decision"]["status"], "unverified");
    let expected_digest = offline["license_decision"]["distribution_sha256"]
        .as_str()
        .unwrap();

    let key = SigningKey::from_bytes(&[32; 32]);
    let signing_key = "20".repeat(32);
    let public_key: String = key
        .verifying_key()
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let trust = registry.join("license-policy-trust.json");
    fs::write(
        &trust,
        json!({"schema":"reml.license-policy-trust/1","registry":url,"keys":{"fixture":public_key}}).to_string(),
    ).unwrap();
    let mut policy = json!({
        "version":"release-1", "effective_from_unix":1,
        "rules":[{"id":"combination","package_license":"MIT","bundled_license":"GPL-3.0-only"}],
        "reviewers":["reviewer"],
        "exceptions":[{"rule":"combination","package":"org.acme/policy","version":"1.0.0",
            "distribution_sha256":expected_digest,"artifact_sha256":digest(binary),
            "reviewer":"reviewer","evidence":"試験用の個別許諾"}],
    });
    let signed = |policy: &Value| {
        sign_license_policy(
            &serde_json::to_vec(policy).unwrap(),
            &url,
            "fixture",
            &signing_key,
        )
        .unwrap()
    };
    let active = registry.join("license-policy.json");
    let saved = fixture.path().join("saved-policy.json");
    let original = signed(&policy);
    fs::write(&active, &original).unwrap();
    let server_root = registry.clone();
    let server = thread::spawn(move || {
        for request_index in 0..3 {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut reader = BufReader::new(stream);
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();
            if request_index == 0 {
                assert!(request_line.starts_with("GET /publish/license-policy.json "));
            } else {
                assert!(request_line.starts_with("POST /publish/license-precheck "));
            }
            let mut content_length = None;
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                if header.trim().is_empty() {
                    break;
                }
                if let Some(length) = header.strip_prefix("Content-Length: ") {
                    content_length = Some(length.trim().parse::<usize>().unwrap());
                }
            }
            if request_index == 0 {
                let signed = fs::read(server_root.join("license-policy.json")).unwrap();
                write!(
                    reader.get_mut(),
                    "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n",
                    signed.len()
                )
                .unwrap();
                reader.get_mut().write_all(&signed).unwrap();
                continue;
            }
            let mut body = vec![0; content_length.unwrap()];
            reader.read_exact(&mut body).unwrap();
            let inspected: Value = serde_json::from_slice(&body).unwrap();
            assert!(inspected.get("shipped_files").is_some());
            assert!(inspected.get("metadata").is_none() && inspected.get("distribution").is_none());
            let request: LicenseCheckRequest = serde_json::from_slice(&body).unwrap();
            let mut decision = check_registry_licenses(&server_root, &request).unwrap();
            if request_index == 2 {
                decision.artifact_sha256 = Some("0".repeat(64));
            }
            let body = serde_json::to_vec(&decision).unwrap();
            write!(
                reader.get_mut(),
                "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )
            .unwrap();
            reader.get_mut().write_all(&body).unwrap();
        }
    });
    let audit = fixture.path().join("policy-sync.audit.log");
    let cached_version = json_output(run(&[
        "registry",
        "sync-license-policy",
        "--registry",
        &url,
        "--cache",
        saved.to_str().unwrap(),
        "--license-trust",
        trust.to_str().unwrap(),
        "--network-capability",
        "--audit-log",
        audit.to_str().unwrap(),
    ]));
    assert_eq!(cached_version["policy_version"], "release-1");
    assert!(fs::read_to_string(audit)
        .unwrap()
        .contains("sync-license-policy"));
    let cached_args = [
        "--dry-run",
        "--registry",
        &url,
        "--license-policy",
        saved.to_str().unwrap(),
        "--license-trust",
        trust.to_str().unwrap(),
    ];
    let cached = json_output(invoke(&cached_args));
    assert_eq!(cached["license_decision"]["status"], "allowed");
    assert_eq!(cached["license_decision"]["policy_source"], "saved");
    assert_eq!(cached["license_decision"]["policy_version"], "release-1");
    assert_eq!(
        cached["license_decision"]["exceptions"],
        json!(["combination"])
    );
    let previous = fixture.path().join("previous.json");
    fs::write(&previous, serde_json::to_vec(&cached).unwrap()).unwrap();

    let mut invalid: Value = serde_json::from_slice(&original).unwrap();
    invalid["policy"]["version"] = json!("tampered");
    fs::write(&saved, invalid.to_string()).unwrap();
    let unverified = json_output(invoke(&cached_args));
    assert_eq!(unverified["license_decision"]["status"], "unverified");
    assert!(unverified["license_decision"]["findings"][0]["message"]
        .as_str()
        .unwrap()
        .contains("signature_invalid"));
    fs::write(&saved, &original).unwrap();

    let incomplete_trust = fixture.path().join("incomplete-trust.json");
    fs::write(
        &incomplete_trust,
        json!({"schema":"reml.license-policy-trust/1","registry":url,"keys":{}}).to_string(),
    )
    .unwrap();
    let mut untrusted_args = cached_args;
    *untrusted_args.last_mut().unwrap() = incomplete_trust.to_str().unwrap();
    let unverifiable_exception = json_output(invoke(&untrusted_args));
    assert_eq!(
        unverifiable_exception["license_decision"]["status"],
        "unverified"
    );
    assert!(
        unverifiable_exception["license_decision"]["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("key_unknown")
    );

    let manifest = publication.project.join("reml.toml");
    let original_manifest = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        original_manifest.replace("MIT", "LicenseRef-Policy-Test"),
    )
    .unwrap();
    let review = invoke(&cached_args);
    assert_eq!(review.status.code(), Some(1));
    let review: Value = serde_json::from_slice(&review.stdout).unwrap();
    assert_eq!(review["license_decision"]["status"], "review_required");
    assert_eq!(
        review["license_decision"]["findings"][0]["rule"],
        "license.custom"
    );
    fs::write(&manifest, original_manifest).unwrap();

    let check_args = [
        "--dry-run",
        "--registry",
        &url,
        "--check-registry",
        "--network-capability",
    ];
    let prechecked = json_output(invoke(&check_args));
    let mismatch = invoke(&check_args);
    assert!(!mismatch.status.success());
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("check_response_mismatch"));
    server.join().unwrap();
    for field in [
        "status",
        "distribution_sha256",
        "artifact_sha256",
        "policy_version",
        "exceptions",
        "findings",
    ] {
        assert_eq!(
            prechecked["license_decision"][field],
            cached["license_decision"][field]
        );
    }
    assert_eq!(prechecked["license_decision"]["policy_source"], "registry");
    assert_eq!(
        fs::read(registry.join("index.json")).unwrap(),
        original_index
    );

    policy["version"] = json!("release-2");
    policy["effective_from_unix"] = json!(2);
    policy["exceptions"] = json!([]);
    fs::write(&active, signed(&policy)).unwrap();
    let output = invoke(&[
        "--registry-dir",
        registry.to_str().unwrap(),
        "--token",
        token,
        "--previous-license-check",
        previous.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let receipt: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(receipt["license_decision"]["policy_version"], "release-2");
    assert_eq!(receipt["license_decision"]["status"], "rejected");
    assert_eq!(
        receipt["license_decision"]["change"]["previous_policy"],
        "release-1"
    );
    assert_eq!(
        receipt["license_decision"]["change"]["previous_status"],
        "allowed"
    );
    assert_eq!(
        receipt["license_decision"]["findings"][0]["rule"],
        "combination"
    );
    assert_eq!(
        fs::read(registry.join("index.json")).unwrap(),
        original_index
    );
}
