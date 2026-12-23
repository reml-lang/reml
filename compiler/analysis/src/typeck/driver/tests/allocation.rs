//! Regression tests for allocation analysis.
use super::*;

#[test]
fn no_alloc_accepts_proven_allocation_free_function_and_reaches_mir() {
    let report = typecheck_source("@no_alloc\nfn identity(value: int) -> int { value }");
    assert!(
        report.violations.is_empty(),
        "violations={:?}",
        report.violations
    );
    let typed = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "identity")
        .expect("typed function");
    assert_eq!(
        typed.allocation_summary,
        typed::TypedAllocationSummary::NoAlloc
    );
    let mir = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "identity")
        .expect("MIR function");
    assert_eq!(
        mir.allocation_summary,
        reml_mir::MirAllocationSummary::NoAlloc
    );
}

#[test]
fn no_alloc_consumes_audited_stdlib_summary() {
    let report = typecheck_source(
        "@no_alloc\nfn clamp(value: float) -> float { std.math.clamp(value, 0.0, 1.0) }",
    );
    assert!(
        report.violations.is_empty(),
        "violations={:?}",
        report.violations
    );
    assert_eq!(
        report.typed_module.functions[0].allocation_summary,
        typed::TypedAllocationSummary::NoAlloc
    );
}

#[test]
fn no_alloc_consumes_verified_cross_module_summary() {
    let provider = typecheck_source("@no_alloc\nfn identity(value: int) -> int { value }");
    let function: reml_mir::MirFunctionEnvelope<serde_json::Value> =
        serde_json::from_value(serde_json::to_value(&provider.mir.functions[0]).unwrap())
            .expect("shared allocation artifact");
    let imported = ImportedAllocationBinding {
        public_name: "dep.identity".to_string(),
        scheme: Scheme::simple(Type::arrow(
            vec![Type::builtin(BuiltinType::Int)],
            Type::builtin(BuiltinType::Int),
        )),
        function,
    };
    let module =
        ParserDriver::parse("@no_alloc\nfn guarded(value: int) -> int { dep.identity(value) }")
            .value
            .expect("consumer AST");
    let report = TypecheckDriver::infer_module_with_allocation_artifacts(
        Some(&module),
        &TypecheckConfig::default(),
        &[imported],
    )
    .expect("verified import");
    assert!(
        report.violations.is_empty(),
        "violations={:?}",
        report.violations
    );
    assert_eq!(
        report.typed_module.functions[0].allocation_summary,
        typed::TypedAllocationSummary::NoAlloc
    );
}

#[test]
fn cross_module_summary_rejects_forged_body_digest() {
    let provider = typecheck_source("@no_alloc\nfn identity(value: int) -> int { value }");
    let mut function: reml_mir::MirFunctionEnvelope<serde_json::Value> =
        serde_json::from_value(serde_json::to_value(&provider.mir.functions[0]).unwrap())
            .expect("shared allocation artifact");
    function.allocation_body_sha256 = Some("forged".to_string());
    let imported = ImportedAllocationBinding {
        public_name: "dep.identity".to_string(),
        scheme: Scheme::simple(Type::arrow(
            vec![Type::builtin(BuiltinType::Int)],
            Type::builtin(BuiltinType::Int),
        )),
        function,
    };
    let module = ParserDriver::parse("fn main(value: int) -> int { dep.identity(value) }")
        .value
        .expect("consumer AST");
    let error = TypecheckDriver::infer_module_with_allocation_artifacts(
        Some(&module),
        &TypecheckConfig::default(),
        &[imported],
    )
    .expect_err("forged import must fail");
    assert_eq!(error.reason, "allocation_summary.body_digest_mismatch");
}

#[test]
fn resolved_canonical_effect_call_reseals_allocation_body_digest() {
    let source = "@effect_stage(\"experimental\")\n\
                  @effect_realm(\"local\")\n\
                  effect State : state { operation get : Unit -> int }\n\
                  fn evaluate() -> int { perform State::get(()) }";
    let module = ParserDriver::parse(source)
        .value
        .expect("canonical effect source");
    let report = TypecheckDriver::infer_module(
        Some(&module),
        &TypecheckConfig::builder()
            .experimental_effects(true)
            .build(),
    );
    let function: reml_mir::MirFunctionEnvelope<serde_json::Value> =
        serde_json::from_value(serde_json::to_value(&report.mir.functions[0]).unwrap())
            .expect("shared allocation artifact");
    assert_eq!(function.validate_allocation_contract(), Ok(()));
}

#[test]
fn no_alloc_rejects_direct_and_transitive_mem_effects() {
    let report = typecheck_source(
        "fn allocate() -> int !{mem} { 1 }\n\
         @no_alloc\n\
         fn guarded() -> int { allocate() }",
    );
    assert!(
        violation_codes(&report).contains("effects.contract.no_alloc"),
        "violations={:?}",
        report.violations
    );
    assert!(report.violations.iter().any(|violation| {
        violation.code == "effects.contract.no_alloc"
            && violation.notes.iter().any(|note| {
                note.message.contains("source_kind=")
                    && note.message.contains("contract_owner=allocate")
            })
    }));
    let guarded = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "guarded")
        .expect("typed function");
    assert_eq!(
        guarded.allocation_summary,
        typed::TypedAllocationSummary::MayAlloc
    );
    assert!(guarded.allocation_evidence.iter().any(|evidence| {
        evidence.schema_version == "reml.allocation-source/1"
            && evidence.disposition == reml_mir::MirAllocationSummary::MayAlloc
    }));
}

#[test]
fn no_alloc_fails_closed_for_dynamic_callee() {
    let report = typecheck_source("@no_alloc\nfn invoke(f: fn() -> int) -> int { f() }");
    assert!(
        violation_codes(&report).contains("effects.contract.no_alloc"),
        "violations={:?}",
        report.violations
    );
    assert_eq!(
        report.typed_module.functions[0].allocation_summary,
        typed::TypedAllocationSummary::Unknown
    );
}

#[test]
fn no_alloc_recursive_scalar_scc_converges_to_no_alloc() {
    let report = typecheck_source(
        "@no_alloc\nfn countdown(value: int) -> int {\n  if value == 0 { 0 } else { countdown(value - 1) }\n}",
    );
    assert!(
        report.violations.is_empty(),
        "violations={:?}",
        report.violations
    );
    assert_eq!(
        report.typed_module.functions[0].allocation_summary,
        typed::TypedAllocationSummary::NoAlloc
    );
}

#[test]
fn no_alloc_rejects_collection_growth_with_structured_source() {
    let report = typecheck_source("@no_alloc\nfn values() = [1, 2, 3]");
    let violation = report
        .violations
        .iter()
        .find(|violation| violation.code == "effects.contract.no_alloc")
        .expect("collection growth must violate no_alloc");
    assert!(violation.notes.iter().any(|note| {
        note.message.contains("source_kind=collection_growth")
            && note.message.contains("contract_owner=values")
    }));
    assert!(!report.can_publish_mir());
}
