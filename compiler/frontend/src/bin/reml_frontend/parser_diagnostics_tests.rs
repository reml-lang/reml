//! Compares streaming diagnostic filtering and span and trace enrichment with the original behavior.
use super::runconfig_metadata::build_runconfig_summary;
use super::*;
use reml_frontend::diagnostic::DiagnosticNote;
fn render(
    diagnostics: &[FrontendDiagnostic],
    streaming: bool,
    trace: &[ParserTraceEvent],
    spans: &[TraceFrame],
) -> Vec<Value> {
    let mut args = parse_args_from_cli(
        "reml_frontend".into(),
        vec!["--no-runtime-phase".into(), "日本.reml".into()],
    )
    .unwrap();
    args.stream_config.enabled = streaming;
    let config = args.run_config.to_run_config();
    let flow = StreamFlowState::new(StreamFlowConfig::default());
    let summary = build_runconfig_summary(&config, &args.runconfig_metadata(), &flow);
    let stage = StageAuditPayload::new(
        &args.typecheck_config.effect_context,
        &args.runtime_capabilities,
        None,
    );
    let context = DiagnosticBuildContext {
        args: args.diagnostic_cli(),
        input_path: Path::new("日本.reml"),
        source: "日本x",
        run_config: &config,
        runconfig_summary: &summary,
        flow: &flow,
        stage_payload: &stage,
    };
    build_parser_diagnostics(diagnostics, trace, spans, &context)
}
fn placeholder() -> FrontendDiagnostic {
    let mut diag = FrontendDiagnostic::new("継続");
    diag.add_note(DiagnosticNote::new("lexer", "継続"));
    diag
}
#[test]
fn streaming_placeholders_are_deduplicated_only_when_streaming() {
    let diagnostics = [placeholder(), placeholder()];
    assert_eq!(render(&diagnostics, true, &[], &[]).len(), 1);
    assert_eq!(render(&diagnostics, false, &[], &[]).len(), 2);
}
#[test]
fn recover_note_suppresses_placeholder_and_keeps_recover_diagnostic() {
    let mut recover = FrontendDiagnostic::new("回復");
    recover.add_note(DiagnosticNote::new("recover.expected_tokens", "項"));
    let rendered = render(&[placeholder(), recover], true, &[], &[]);
    assert_eq!(rendered.len(), 1);
    assert_eq!(rendered[0]["message"], "回復");
    assert_ne!(rendered[0]["expected"], Value::Null);
}
#[test]
fn fallback_span_matches_overlapping_trace_and_keeps_order() {
    let spans = [TraceFrame {
        label: None,
        span: Span::new(0, 3),
    }];
    let events = [
        ("first", Span::new(0, 2)),
        ("touch", Span::new(3, 4)),
        ("reverse", Span::new(2, 0)),
    ]
    .map(|(id, span)| ParserTraceEvent {
        trace_id: id.into(),
        kind: reml_frontend::parser::ParserTraceEventKind::ExprEnter,
        span,
        label: None,
    });
    let rendered = render(&[FrontendDiagnostic::new("入力")], false, &events, &spans);
    assert_eq!(rendered[0]["domain"], "parser");
    assert_eq!(
        rendered[0]["extensions"]["trace_ids"],
        json!(["first", "reverse"])
    );
    assert_eq!(rendered[0]["source"]["path"], "日本.reml");
    assert_ne!(rendered[0]["primary"], Value::Null);
}
