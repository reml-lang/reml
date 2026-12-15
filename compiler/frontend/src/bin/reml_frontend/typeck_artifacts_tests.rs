//! Pins artifact snapshots, constraint order, function summary fallbacks, and active pattern display.
use super::{
    build_active_pattern_lowerings, build_function_summaries, render_typed_module, TypeckArtifacts,
};
use reml_frontend::{
    diagnostic::StageAuditPayload,
    parser::ParserDriver,
    semantics::typed,
    span::Span,
    typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport},
};
use serde_json::json;
use std::path::Path;
fn report() -> TypecheckReport {
    let parsed =
        ParserDriver::parse("fn first(x: Int64) -> Int64 { x }\nfn second() -> Int64 { 2 }");
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.is_success());
    report
}
#[test]
fn artifacts_keep_detached_snapshots_and_constraint_insertion_order() {
    let mut report = report();
    report.metrics.constraint_breakdown.clear();
    report
        .metrics
        .constraint_breakdown
        .insert("z-last-name".into(), 7);
    report
        .metrics
        .constraint_breakdown
        .insert("a-first-name".into(), 3);
    report.used_impls = vec!["impl-two".into(), "impl-one".into()];
    let config = TypecheckConfig::default();
    let stage = StageAuditPayload::new(&config.effect_context, &config.runtime_capabilities, None);
    let artifacts = TypeckArtifacts::new(Path::new("logical.reml"), &report, &config, &stage);
    let before = serde_json::to_value(&artifacts).unwrap();
    assert_eq!(before["typed_ast"]["input"], "logical.reml");
    assert_eq!(
        before["constraints"]["function_summaries"],
        before["typed_ast"]["function_summaries"]
    );
    assert_eq!(
        before["constraints"]["breakdown"],
        json!([{"metric":"z-last-name","count":7},{"metric":"a-first-name","count":3}])
    );
    assert_eq!(
        before["debug"]["used_impls"],
        json!(["impl-two", "impl-one"])
    );
    assert_eq!(before["debug"]["mir"], before["mir"]);
    report.typed_module.functions.clear();
    report.mir.functions.clear();
    report.used_impls.clear();
    report.constraints.clear();
    assert_eq!(serde_json::to_value(&artifacts).unwrap(), before);
}
#[test]
fn summaries_zip_typed_functions_and_preserve_metric_only_fallback() {
    let mut report = report();
    report.typed_module.functions.truncate(1);
    let summaries = serde_json::to_value(build_function_summaries(
        &report.typed_module,
        &report.functions,
    ))
    .unwrap();
    assert_eq!(summaries[0]["name"], "first");
    assert_eq!(summaries[0]["param_count"], 1);
    assert_eq!(summaries[1]["name"], "second");
    assert_eq!(
        summaries[1]["span"],
        serde_json::to_value(Span::default()).unwrap()
    );
    assert_eq!(summaries[1]["dict_refs"], 0);
    assert_eq!(summaries[1]["effect_row"], "");
    report.functions.clear();
    assert!(build_function_summaries(&report.typed_module, &report.functions).is_empty());
}
#[test]
fn active_pattern_carriers_render_parameters_and_miss_branches() {
    let report = report();
    let function = &report.typed_module.functions[0];
    let mut module = typed::TypedModule::default();
    assert_eq!(render_typed_module(&module), "=== Typed AST ===\n\n<empty>");
    for (name, kind, carrier, miss, params) in [
        (
            "Partial",
            typed::ActivePatternKind::Partial,
            typed::ActiveReturnCarrier::OptionLike,
            true,
            function.params.clone(),
        ),
        (
            "Total",
            typed::ActivePatternKind::Total,
            typed::ActiveReturnCarrier::Value,
            false,
            vec![],
        ),
    ] {
        module.active_patterns.push(typed::TypedActivePattern {
            name: name.into(),
            span: function.span,
            kind,
            return_carrier: carrier,
            has_miss_path: miss,
            params,
            effects: Vec::new(),
            body: function.body.clone(),
            dict_ref_ids: vec![],
        });
    }
    let lowering = serde_json::to_value(build_active_pattern_lowerings(&module)).unwrap();
    assert_eq!(
        lowering[0]["branches"]["on_miss"],
        "None なら次のアームへフォールスルー"
    );
    assert!(lowering[1]["branches"].get("on_miss").is_none());
    let rendered = render_typed_module(&module);
    assert!(
        rendered.contains("(|Partial|_|)(x: Int) : OptionLike (miss -> next arm)"),
        "{rendered}"
    );
    assert!(rendered.contains("(|Total|) : Value"), "{rendered}");
    module.functions.push(function.clone());
    assert!(render_typed_module(&module).ends_with("fn first(x: Int) : Int"));
}
