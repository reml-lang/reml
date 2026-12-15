//! Tests both `RunConfig` representations, extension snapshots, and stream overrides.
use super::{
    build_runconfig_summary, build_runconfig_top_level, build_stream_extension,
    merge_stream_extension,
};
use crate::cli_state::CliArgs;
use crate::stream_settings::StreamSettings;
use reml_frontend::{
    diagnostic::filter::{AuditPolicy, DiagnosticFilter},
    parser::RunConfig,
    streaming::{StreamFlowMetrics, StreamFlowState},
};
use serde_json::{json, Value};
fn args() -> CliArgs {
    crate::parse_args_from_cli("frontend".into(), vec!["input.reml".into()]).unwrap()
}
#[test]
fn summary_and_audit_views_keep_distinct_extensions_and_detached_values() {
    let mut args = args();
    args.run_config.diagnostic_filter = Some(DiagnosticFilter::default());
    args.run_config.audit_policy = Some(AuditPolicy::default());
    args.run_config.experimental_effects = true;
    args.config_path = Some("日本 空間/config.json".into());
    let mut run =
        RunConfig::default().with_extension("lex", |_| json!({"profile":"custom","unknown":[1]}));
    run = run
        .with_extension("target", |_| json!({"triple":"unit-target"}))
        .with_extension("cfg", |_| json!({"feature":["a"]}))
        .with_extension("cfg_provenance", |_| json!({"source":"unit"}));
    let flow = StreamFlowState::new(args.stream_config.to_flow_config(run.packrat));
    let summary = build_runconfig_summary(&run, &args.runconfig_metadata(), &flow);
    let audit = build_runconfig_top_level(&run, &args.runconfig_metadata(), &flow);
    assert_eq!(summary["experimental_effects"], true);
    assert_eq!(summary["packrat"], true);
    assert!(summary.get("switches").is_none());
    assert_eq!(audit["switches"]["experimental_effects"], true);
    assert_eq!(
        audit["extensions"]["effects"]["type_row_mode"],
        "ty-integrated"
    );
    assert!(summary["extensions"].get("effects").is_none());
    assert!(summary["extensions"].get("diagnostics").is_some());
    assert!(summary["extensions"].get("audit").is_some());
    assert!(audit["extensions"].get("diagnostics").is_none());
    assert!(audit["extensions"].get("audit").is_none());
    for result in [&summary, &audit] {
        assert_eq!(
            result["extensions"]["config"]["path"],
            "日本 空間/config.json"
        );
        assert!(result["extensions"]["config"]
            .get("diagnostic_filter")
            .is_some());
        assert!(result["extensions"]["config"].get("audit_policy").is_some());
        assert_eq!(
            result["extensions"]["target"],
            json!({"triple":"unit-target"})
        );
        assert_eq!(result["extensions"]["cfg"], json!({"feature":["a"]}));
        assert_eq!(
            result["extensions"]["cfg_provenance"],
            json!({"source":"unit"})
        );
    }
    run.extensions.get_mut("lex").unwrap()["unknown"] = json!([99]);
    assert_eq!(summary["extensions"]["lex"]["unknown"], json!([1]));
    assert_eq!(audit["extensions"]["lex"]["unknown"], json!([1]));
}
#[test]
fn defaults_and_flow_metrics_keep_zero_and_unspecified_fields() {
    let args = args();
    let run = RunConfig::default();
    let flow = StreamFlowState::new(args.stream_config.to_flow_config(run.packrat));
    let summary = build_runconfig_summary(&run, &args.runconfig_metadata(), &flow);
    assert_eq!(
        summary["extensions"]["lex"],
        json!({"profile":"strict_json","identifier_profile":"unicode"})
    );
    let stream = StreamSettings::default();
    let metrics = StreamFlowMetrics {
        checkpoints_closed: 2,
        await_count: 3,
        resume_count: 4,
        backpressure_count: 5,
    };
    let result = build_stream_extension(&stream, &metrics, false);
    assert_eq!(result["checkpoint"], "unspecified");
    assert_eq!(result["resume_hint"], "unspecified");
    assert_eq!(result["enabled"], false);
    assert_eq!(result["packrat_enabled"], false);
    for key in [
        "demand_min_bytes",
        "demand_preferred_bytes",
        "chunk_size",
        "flow_max_lag",
    ] {
        assert_eq!(result[key], 0);
    }
    assert_eq!(
        result["flow"],
        json!({"policy":"auto","backpressure":{"max_lag_bytes":0},"checkpoints_closed":2,"await_count":3,"resume_count":4,"backpressure_count":5})
    );
}
#[test]
fn stream_merge_preserves_unknown_fields_replaces_config_and_detaches_input() {
    let stream = StreamSettings {
        enabled: true,
        resume_hint: Some("resume".into()),
        flow_policy: Some("bounded".into()),
        flow_max_lag: Some(7),
        demand_min_bytes: Some(2),
        demand_preferred_bytes: Some(5),
        checkpoint: Some("checkpoint".into()),
        chunk_size: Some(3),
    };
    let mut existing = json!({"enabled":false,"flow_policy":"old","unknown":{"kept":1}});
    let result = merge_stream_extension(Some(&existing), &stream, true);
    assert_eq!(result["enabled"], true);
    assert_eq!(result["flow_policy"], "bounded");
    assert_eq!(result["flow_max_lag"], 7);
    assert_eq!(result["checkpoint"], "checkpoint");
    assert_eq!(result["resume_hint"], "resume");
    assert_eq!(result["demand_min_bytes"], 2);
    assert_eq!(result["demand_preferred_bytes"], 5);
    assert_eq!(result["chunk_size"], 3);
    existing["unknown"]["kept"] = json!(99);
    assert_eq!(result["unknown"]["kept"], 1);
    let replaced = merge_stream_extension(Some(&Value::Null), &stream, false);
    assert!(replaced.get("unknown").is_none());
    assert_eq!(replaced["packrat_enabled"], false);
}
