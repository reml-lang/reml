//! Pins metrics borrowing, residual effect order and unknown values, registry indexes, duplicate owners, and labels.
use super::{
    apply_residual_audit_metadata, apply_residual_extension, build_impl_registry_payload,
    collect_residual_leaks, TypecheckMetricsPayload,
};
use reml_frontend::{
    diagnostic::StageAuditPayload,
    parser::ParserDriver,
    semantics::typed,
    span::Span,
    typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport, TypecheckViolationKind},
};
use serde_json::{json, Map, Value};
fn infer_report() -> TypecheckReport {
    let parsed = ParserDriver::parse("fn first() -> Int64 { 1 }\nfn second() -> Int64 { 2 }");
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.is_success());
    report
}
fn metrics<'a>(
    report: &'a TypecheckReport,
    stage: &StageAuditPayload,
) -> TypecheckMetricsPayload<'a> {
    TypecheckMetricsPayload::new(
        &report.metrics,
        &report.functions,
        &report.violations,
        stage,
    )
}
fn registry(report: &TypecheckReport, run: Option<&str>, case: Option<&str>) -> Value {
    serde_json::to_value(build_impl_registry_payload(
        &report.typed_module,
        &report.used_impls,
        run,
        case,
    ))
    .unwrap()
}
fn extension(map: &mut Map<String, Value>, report: &TypecheckReport) {
    apply_residual_extension(map, &report.violations);
}
fn audit(map: &mut Map<String, Value>, report: &TypecheckReport) {
    apply_residual_audit_metadata(map, &report.violations);
}
fn leaks(report: &TypecheckReport) -> Vec<String> {
    collect_residual_leaks(&report.violations)
}
#[test]
fn metrics_borrow_report_and_keep_stage_and_empty_residual_shape() {
    let report = infer_report();
    let config = TypecheckConfig::default();
    let stage = StageAuditPayload::new(&config.effect_context, &config.runtime_capabilities, None);
    let payload = metrics(&report, &stage);
    assert!(std::ptr::eq(payload.metrics, &report.metrics));
    assert!(std::ptr::eq(
        payload.typed_functions.as_ptr(),
        report.functions.as_ptr()
    ));
    let value = serde_json::to_value(payload).unwrap();
    assert_eq!(
        value["metrics"],
        serde_json::to_value(&report.metrics).unwrap()
    );
    assert_eq!(
        value["typed_functions"],
        serde_json::to_value(&report.functions).unwrap()
    );
    assert!(value["audit_metadata"].get("effects.residual").is_none());
    let mut expected = Map::new();
    stage.apply_extensions(&mut expected);
    assert_eq!(value["extensions"], Value::Object(expected));
}
#[test]
fn residuals_preserve_duplicate_unknown_order_and_replace_non_object_effects() {
    let mut report = infer_report();
    let invalid = ParserDriver::parse("fn main() -> Int64 { missing_name }");
    let failed = TypecheckDriver::infer_module(invalid.value.as_ref(), &TypecheckConfig::default());
    let original = failed.violations.first().unwrap().clone();
    report.violations.push(original.clone());
    for capability in [Some("b"), None, Some("b"), Some("a")] {
        let mut leak = original.clone();
        leak.kind = TypecheckViolationKind::ResidualLeak;
        leak.capability = capability.map(str::to_string);
        report.violations.push(leak);
    }
    assert_eq!(leaks(&report), ["b", "unknown", "b", "a"]);
    let mut extensions = Map::new();
    extensions.insert("effects".into(), json!(false));
    extension(&mut extensions, &report);
    let mut metadata = Map::new();
    audit(&mut metadata, &report);
    let expected = json!({"leaks":["b","unknown","b","a"],"count":4});
    assert_eq!(extensions["effects"]["residual"], expected);
    assert_eq!(metadata["effects.residual"], expected);
    let report = infer_report();
    let mut untouched = Map::new();
    untouched.insert("existing".into(), json!(42));
    let before = untouched.clone();
    extension(&mut untouched, &report);
    audit(&mut untouched, &report);
    assert_eq!(untouched, before);
}
#[test]
fn registry_uses_enumeration_index_and_preserves_repeated_function_owners() {
    let mut report = infer_report();
    report.typed_module.functions[0].dict_ref_ids = vec![1, 1];
    report.typed_module.functions[1].dict_ref_ids = vec![1];
    report.used_impls = vec!["impl-b".into(), "impl-b".into(), "impl-a".into()];
    report.typed_module.dict_refs = [7, 1]
        .into_iter()
        .map(|id| typed::DictRef {
            id,
            impl_id: format!("impl-{id}"),
            span: Span::default(),
            requirements: vec!["z".into(), "a".into()],
            ty: "Int".into(),
            witness: None,
        })
        .collect();
    let value = registry(&report, Some("実行😀"), Some("case"));
    assert_eq!(value["run_label"], "実行😀");
    assert_eq!(value["case_label"], "case");
    assert_eq!(value["used_impls"], json!(["impl-b", "impl-b", "impl-a"]));
    assert_eq!(value["entries"][0]["index"], 0);
    assert_eq!(value["entries"][0]["impl_id"], "impl-7");
    assert_eq!(value["entries"][0]["functions"], json!([]));
    assert_eq!(
        value["entries"][1]["functions"],
        json!(["first", "first", "second"])
    );
    assert_eq!(value["entries"][1]["requirements"], json!(["z", "a"]));
    assert!(registry(&report, None, None)["run_label"].is_null());
}
