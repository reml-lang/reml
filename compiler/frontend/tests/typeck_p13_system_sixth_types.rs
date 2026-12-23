use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn check(source: &str) -> TypecheckReport {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default())
}

fn codes(report: &TypecheckReport) -> Vec<&str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn capability_aliases_and_stage_requirement_are_nongeneric() {
    for name in ["RuntimeCapability", "StageRequirement", "TargetCapability"] {
        let source = format!("fn bad(value: {name}<int>) -> int {{ 0 }}");
        let report = check(&source);
        assert!(
            codes(&report).contains(&"type.generic_arity_mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn capability_aliases_have_the_same_type_identity_as_str() {
    let report = check(
        r#"
fn runtime_from_str(value: string) -> RuntimeCapability { value }
fn runtime_to_str(value: RuntimeCapability) -> string { value }
fn target_from_str(value: string) -> TargetCapability { value }
fn target_to_str(value: TargetCapability) -> string { value }
fn known_runtime() -> RuntimeCapability { "runtime.async" }
fn known_target() -> TargetCapability { "thread.local" }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn stage_requirement_uses_qualified_constructors() {
    let report = check(
        r#"
fn exact(stage: StageId) -> StageRequirement { StageRequirement.Exact(stage) }
fn at_least(stage: StageId) -> StageRequirement { StageRequirement.AtLeast(stage) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for name in ["Exact", "AtLeast"] {
        let source = format!("fn bad(stage: StageId) -> StageRequirement {{ {name}(stage) }}");
        let report = check(&source);
        assert!(
            codes(&report).contains(&"language.scope.unresolved_ident"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn stage_requirement_rejects_unknown_variants_and_incorrect_payloads() {
    for source in [
        "fn bad() -> StageRequirement { StageRequirement.Exact }",
        "fn bad() -> StageRequirement { StageRequirement.AtLeast(1) }",
        "fn bad(stage: StageId) -> StageRequirement { StageRequirement.Alpha(stage) }",
        "fn bad() -> RuntimeCapability { RuntimeCapability.Simd }",
        "fn bad() -> TargetCapability { TargetCapability.ThreadLocalStorage }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "{source}: {report:?}");
    }
}

#[test]
fn stage_requirement_match_is_exhaustive_over_two_canonical_variants() {
    let complete = check(
        r#"
fn inspect(value: StageRequirement) -> StageId {
  match value with
  | StageRequirement.Exact(stage) -> stage
  | StageRequirement.AtLeast(stage) -> stage
}
"#,
    );
    assert!(complete.violations.is_empty(), "{:?}", complete.violations);

    let incomplete = check(
        "fn bad(value: StageRequirement) -> int { match value with | StageRequirement.Exact(stage) -> 0 }",
    );
    assert!(
        codes(&incomplete).contains(&"pattern.exhaustiveness.missing"),
        "{:?}",
        incomplete.violations
    );
}
