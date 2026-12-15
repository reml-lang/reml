//! Covers shared audit configuration projections, snapshots, and flow observations.
use super::cli_state::CliArgs;
use super::*;
fn args() -> CliArgs {
    parse_args_from_cli("reml_frontend".into(), vec!["日本.reml".into()]).unwrap()
}
fn audit(args: &CliArgs, run: &RunConfig, flow: &StreamFlowState) -> Map<String, Value> {
    let stage = StageAuditPayload::new(
        &args.typecheck_config.effect_context,
        &args.runtime_capabilities,
        None,
    );
    build_audit_metadata(
        "fixed-time",
        &args.runconfig_metadata(),
        run,
        &stage,
        flow,
        "typecheck",
    )
}
#[test]
fn identity_and_lex_projection_keep_detached_unknown_fields() {
    let args = args();
    let mut run = RunConfig::default().with_extension(
        "lex",
        |_| json!({"profile":"custom","identifier_profile":"ascii","unknown":[1,2]}),
    );
    let flow = StreamFlowState::new(StreamFlowConfig::default());
    let metadata = audit(&args, &run, &flow);
    assert_eq!(metadata["audit.timestamp"], "fixed-time");
    assert_eq!(metadata["event.domain"], "typecheck");
    assert_eq!(metadata["parser.rule.namespace"], "rust.frontend");
    assert_eq!(metadata["parser.rule.fingerprint"], metadata["fingerprint"]);
    assert_eq!(
        metadata["parser.runconfig.extensions.lex"],
        metadata["parser.runconfig"]["extensions"]["lex"]
    );
    assert_eq!(
        metadata["parser.runconfig.extensions.lex.profile"],
        "custom"
    );
    assert_eq!(
        metadata["parser.runconfig.extensions.lex.identifier_profile"],
        "ascii"
    );
    run.extensions.get_mut("lex").unwrap()["unknown"] = json!([99]);
    assert_eq!(
        metadata["parser.runconfig.extensions.lex"]["unknown"],
        json!([1, 2])
    );
}
#[test]
fn cli_stream_settings_and_observed_flow_keep_distinct_provenance() {
    let mut args = args();
    args.stream_config.resume_hint = Some("cli-resume".into());
    args.stream_config.flow_policy = Some("bounded".into());
    args.stream_config.flow_max_lag = Some(7);
    args.stream_config.demand_min_bytes = Some(2);
    args.stream_config.demand_preferred_bytes = Some(5);
    args.config_path = Some("日本/config.json".into());
    args.run_config.experimental_effects = true;
    let run = RunConfig::default();
    let flow = StreamFlowState::new(StreamFlowConfig {
        enabled: true,
        packrat_enabled: false,
        resume_hint: Some("flow-resume".into()),
        ..Default::default()
    });
    let metadata = audit(&args, &run, &flow);
    assert_eq!(metadata["parser.runconfig.switches.packrat"], true);
    assert_eq!(
        metadata["parser.runconfig.switches.experimental_effects"],
        true
    );
    assert_eq!(metadata["parser.stream.packrat_enabled"], false);
    assert_eq!(metadata["parser.stream.flow.enabled"], true);
    assert_eq!(
        metadata["parser.runconfig.extensions.stream.enabled"],
        false
    );
    assert_eq!(metadata["parser.stream.resume_hint"], "cli-resume");
    assert_eq!(metadata["parser.stream.flow.resume_source"], "flow-resume");
    assert_eq!(metadata["parser.stream.demand_min_bytes"], 2);
    assert_eq!(metadata["parser.stream.demand_preferred_bytes"], 5);
    assert_eq!(
        metadata["parser.runconfig.extensions.stream.flow.policy"],
        "bounded"
    );
    assert_eq!(
        metadata["parser.runconfig.extensions.stream.flow.backpressure.max_lag_bytes"],
        7
    );
    assert_eq!(
        metadata["parser.runconfig.extensions.config.path"],
        "日本/config.json"
    );
}
