use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

fn run_frontend(
    source: &Path,
    mir: &Path,
    grant: &str,
    stage_options: &[&str],
) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args([
            "--output",
            "json",
            "--no-runtime-phase",
            "--runtime-capabilities",
            grant,
            "--emit-mir",
            mir.to_str().expect("mir utf8"),
        ])
        .args(stage_options)
        .arg(source)
        .output()
        .expect("reml_frontend")
}

#[test]
fn capability_identity_reaches_v2_artifact_and_wrong_id_is_denied() {
    let dir = tempdir().expect("tempdir");
    let source = dir.path().join("capability.reml");
    fs::write(
        &source,
        "@requires_capability(id: \"net.connect\", stage: \"stable\")\nfn privileged() = 1",
    )
    .expect("source");

    let mir = dir.path().join("granted.mir.json");
    let granted = run_frontend(
        &source,
        &mir,
        "net.connect@stable",
        &["--effect-stage-capability", "stable"],
    );
    assert!(
        granted.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&granted.stderr),
        String::from_utf8_lossy(&granted.stdout)
    );
    let artifact: Value =
        serde_json::from_slice(&fs::read(&mir).expect("MIR artifact")).expect("MIR JSON");
    let requirement = &artifact["functions"][0]["capability_requirements"][0];
    assert_eq!(
        requirement["schema_version"],
        "reml.capability-requirement/2"
    );
    assert_eq!(requirement["id"], "net.connect");
    assert_eq!(requirement["stage"], "stable");
    assert_eq!(
        requirement["compile_grant_source"],
        "--effect-stage-capability"
    );
    assert_eq!(requirement["runtime_effective_grants"][0], "net.connect");
    assert!(artifact["functions"][0]
        .get("capability_requirement")
        .is_none());

    for (stage_options, grant, code, phase, actual, setting) in [
        (
            ["--effect-stage-capability", "stable"],
            "net.connect.child@stable",
            "capability.attribute.grant_missing",
            "runtime_grant",
            None,
            None,
        ),
        (
            ["--effect-stage-capability", "stable"],
            "net.connect@beta",
            "capability.attribute.grant_stage_insufficient",
            "runtime_grant",
            Some("beta"),
            None,
        ),
        (
            ["--effect-stage-capability", "experimental"],
            "net.connect@stable",
            "capability.attribute.compile_stage_insufficient",
            "compile",
            Some("experimental"),
            Some("--effect-stage-capability"),
        ),
        (
            ["--effect-stage-runtime", "experimental"],
            "net.connect@stable",
            "capability.attribute.compile_stage_insufficient",
            "compile",
            Some("experimental"),
            Some("--effect-stage-runtime"),
        ),
    ] {
        let denied_mir = dir.path().join("denied.mir.json");
        let denied = run_frontend(&source, &denied_mir, grant, &stage_options);
        assert_eq!(denied.status.code(), Some(1), "{grant} {stage_options:?}");
        assert!(!denied_mir.exists(), "denied build must not publish MIR");
        let output: Value = serde_json::from_slice(&denied.stdout).expect("denied JSON");
        let diagnostics = output["diagnostics"].as_array().expect("diagnostics");
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        let diagnostic = &diagnostics[0];
        assert_eq!(diagnostic["code"], code);
        assert_eq!(diagnostic["severity"], "error");
        let requirement = &diagnostic["extensions"]["capability.requirement"];
        assert_eq!(requirement["id"], "net.connect");
        assert_eq!(requirement["phase"], phase);
        assert_eq!(requirement["required_stage"], "stable");
        assert_eq!(requirement["actual_stage"], serde_json::json!(actual));
        assert_eq!(requirement["source"], serde_json::json!(setting));
    }
}
