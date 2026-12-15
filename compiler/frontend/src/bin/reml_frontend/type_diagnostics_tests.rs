//! Pins recovery and extension ordering and tests fix suggestions with locations.
use super::runconfig_metadata::build_runconfig_summary;
use super::*;
use reml_frontend::typeck::{TypecheckRecoverHint, TypecheckViolationKind};
use reml_frontend::{parser::ParserDriver, span::Span};

fn report() -> TypecheckReport {
    let parsed = ParserDriver::parse("fn main() -> Int64 { missing_name }");
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(!report.violations.is_empty());
    report
}
fn render(report: &TypecheckReport, ack: bool) -> Vec<Value> {
    let mut args = parse_args_from_cli(
        "reml_frontend".into(),
        vec!["--no-runtime-phase".into(), "日本.reml".into()],
    )
    .unwrap();
    args.run_config.ack_experimental_diagnostics = ack;
    let config = args.run_config.to_run_config();
    let flow = StreamFlowState::new(StreamFlowConfig::default());
    let summary = build_runconfig_summary(&config, &args.runconfig_metadata(), &flow);
    let stage = StageAuditPayload::new(
        &args.typecheck_config.effect_context,
        &args.runtime_capabilities,
        None,
    );
    build_type_diagnostics(
        report,
        &DiagnosticBuildContext {
            args: args.diagnostic_cli(),
            input_path: Path::new("日本.reml"),
            source: "日本x",
            run_config: &config,
            runconfig_summary: &summary,
            flow: &flow,
            stage_payload: &stage,
        },
        None,
    )
}
#[test]
fn recover_pattern_and_note_extensions_keep_overwrite_order() {
    let mut report = report();
    report.violations.truncate(1);
    let violation = &mut report.violations[0];
    violation.recover = Some(TypecheckRecoverHint {
        mode: Some("panic".into()),
        action: None,
        sync: Some(";".into()),
        context: Some("日本".into()),
    });
    violation.pattern_missing_variants = Some(vec!["Second".into(), "First".into()]);
    let template = TypecheckDriver::infer_module(None, &TypecheckConfig::default()).violations[0]
        .notes[0]
        .clone();
    violation.notes = [
        ("recover", json!({"mode":"override","extra":1})),
        ("pattern", json!({"extra":2})),
        ("replace", json!({"first":1})),
        ("replace", json!(3)),
        ("replace", json!({"last":4})),
    ]
    .into_iter()
    .map(|(key, value)| {
        let mut note = template.clone();
        note.label = Some(key.into());
        note.message = key.into();
        note.diagnostic_extension = Some((key.into(), value));
        note
    })
    .collect();
    let output = render(&report, false);
    let extensions = &output[0]["extensions"];
    assert_eq!(
        extensions["recover"],
        json!({"mode":"override","sync":";","context":"日本","extra":1})
    );
    assert_eq!(
        extensions["pattern"],
        json!({"missing_variants":["Second","First"],"extra":2})
    );
    assert_eq!(extensions["replace"], json!({"last":4}));
    assert_eq!(output[0]["notes"].as_array().unwrap().len(), 5);
    assert_eq!(output[0]["notes"][0]["span"], Value::Null);
}
#[test]
fn deprecated_fixit_requires_location_but_remains_recoverable_without_it() {
    let mut report = report();
    report.violations.truncate(1);
    report.violations[0].kind = TypecheckViolationKind::DeprecatedStdlibField;
    report.violations[0].span = Some(Span::new(0, 3));
    let output = render(&report, false);
    assert_eq!(output[0]["source"]["path"], "日本.reml");
    assert_eq!(output[0]["fixits"][0]["span"], output[0]["location"]);
    assert_eq!(output[0]["fixits"][0]["text"], "allow_relative");
    assert_eq!(output[0]["recoverability"], "recoverable");
    report.violations[0].span = None;
    let output = render(&report, false);
    assert_eq!(output[0]["fixits"], json!([]));
    assert_eq!(output[0]["recoverability"], "recoverable");
}
#[test]
fn experimental_ack_changes_severity_and_keeps_effect_metadata() {
    let mut report = report();
    report.violations.truncate(1);
    report.violations[0].kind = TypecheckViolationKind::ExperimentalEffectsFeatureRequired;
    report.violations[0].code = "test.experimental.feature";
    for (ack, severity) in [(false, "warning"), (true, "error")] {
        let output = render(&report, ack);
        assert_eq!(output[0]["severity"], severity);
        assert_eq!(
            output[0]["extensions"]["effect.feature"],
            "algebraic-effects"
        );
        assert_eq!(
            output[0]["audit_metadata"]["effect.stage.required"],
            "experimental"
        );
    }
    report.violations.clear();
    assert!(render(&report, false).is_empty());
}
