//! 既知の測定値で5%の境界と比較条件、CIへの結果の引き渡しを照合する。

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Output};

fn batch(values: &[u64]) -> Value {
    json!({
        "conditions":{"ci_run":"job-12","machine":"fixture-1","os":"macos","architecture":"aarch64",
            "engine":"aot","input_sha256":"a".repeat(64),"target":"native","profile":"release"},
        "elapsed_ns":values
    })
}

fn request(cold: &[u64], warm: &[u64]) -> Value {
    json!({
        "schema":"reml.build-performance-request/1","context":"pull_request",
        "reference":{"kind":"pull_request_base","id":"base-commit",
            "cold":batch(&[100,100,100]),"warm":batch(&[50,50,50])},
        "candidate":{"id":"change-commit","cold":batch(cold),"warm":batch(warm)},
        "repetitions":3,"assessed_at":2_000_000
    })
}

fn run(path: &Path, input: &Value, extra: &[&str]) -> (Output, Value) {
    std::fs::write(path, input.to_string()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["release", "performance", path.to_str().unwrap()])
        .args(extra)
        .output()
        .unwrap();
    let report = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {output:?}"));
    (output, report)
}

#[test]
fn performance_gate_keeps_cold_warm_and_confidence_boundaries_separate() {
    let fixture = tempfile::tempdir().unwrap();
    let path = fixture.path().join("performance.json");
    let summary = fixture.path().join("ci-summary.md");
    let flags = [
        "--fail-on-performance",
        "--ci-summary",
        summary.to_str().unwrap(),
    ];
    let (output, report) = run(&path, &request(&[105, 105, 105], &[51, 51, 51]), &flags);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(report["reference_id"], "base-commit");
    assert_eq!(report["candidate_id"], "change-commit");
    assert_eq!(report["cold"]["status"], "regression");
    assert_eq!(report["cold"]["confidence_95_percent"], json!([5.0, 5.0]));
    assert_eq!(report["cold"]["reference"]["median_ns"], 100.0);
    assert_eq!(report["cold"]["candidate"]["p95_ns"], 105);
    assert_eq!(report["cold"]["confirmed_at_epoch_seconds"], 2_000_000);
    assert_eq!(
        report["cold"]["due_at_epoch_seconds"],
        2_000_000 + 14 * 24 * 60 * 60
    );
    assert_eq!(report["warm"]["status"], "below_threshold");
    assert!(report["warm"]["due_at_epoch_seconds"].is_null());
    let ci = std::fs::read_to_string(&summary).unwrap();
    for expected in [
        "base-commit",
        "job-12",
        "confidence_95_percent",
        "change_percent",
    ] {
        assert!(ci.contains(expected));
    }

    let (output, report) = run(&path, &request(&[103, 106, 109], &[50, 51, 52]), &flags);
    assert!(output.status.success());
    assert_eq!(report["cold"]["change_percent"], 6.0);
    assert_eq!(report["cold"]["confidence_95_percent"], json!([3.0, 9.0]));
    assert_eq!(report["cold"]["status"], "pending");
    assert!(report["cold"]["due_at_epoch_seconds"].is_null());
    let (output, regression) = run(&path, &request(&[106, 107, 108], &[54, 54, 54]), &flags);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        regression["cold"]["confidence_95_percent"],
        json!([6.0, 8.0])
    );
    assert_eq!(regression["warm"]["status"], "regression");
}

#[test]
fn performance_comparison_rejects_mixed_measurements_and_missing_release_baselines() {
    let fixture = tempfile::tempdir().unwrap();
    let path = fixture.path().join("performance.json");
    let mut input = request(&[106, 107, 108], &[54, 54, 54]);
    input["candidate"]["cold"]["conditions"]["ci_run"] = "job-13".into();
    input["candidate"]["cold"]["conditions"]["machine"] = "fixture-2".into();
    input["candidate"]["cold"]["conditions"]["os"] = "linux".into();
    input["candidate"]["cold"]["conditions"]["engine"] = "other".into();
    input["candidate"]["cold"]["conditions"]["input_sha256"] = "b".repeat(64).into();
    input["candidate"]["cold"]["elapsed_ns"] = json!([106, 107]);
    let (_, report) = run(&path, &input, &[]);
    assert_eq!(report["cold"]["status"], "incomparable");
    let reasons = report["cold"]["reasons"].as_array().unwrap();
    for reason in [
        "ci_run",
        "machine",
        "os",
        "engine",
        "input_sha256",
        "sample_count_mismatch",
    ] {
        assert!(reasons.contains(&Value::String(reason.into())));
    }
    assert_eq!(report["warm"]["status"], "regression");
    assert!(report["cold"]["change_percent"].is_null());

    input["context"] = "release".into();
    let (_, report) = run(&path, &input, &["--fail-on-performance"]);
    assert_eq!(
        report["warm"]["reasons"],
        json!(["reference_kind_mismatch"])
    );
    input["reference"]["kind"] = "previous_official_release".into();
    input["reference"]["id"] = Value::Null;
    let (output, report) = run(&path, &input, &["--fail-on-performance"]);
    assert!(output.status.success());
    assert_eq!(report["warm"]["status"], "incomparable");
    assert_eq!(report["warm"]["reasons"], json!(["reference_unavailable"]));
}
