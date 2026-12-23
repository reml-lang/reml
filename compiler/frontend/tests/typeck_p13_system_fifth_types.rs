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
fn capability_platform_plugin_and_runtime_bridge_types_are_nongeneric() {
    for name in [
        "CapabilityRequirementSet",
        "CapabilityRequirement",
        "PlatformInfo",
        "PluginInvokeError",
        "RuntimeBridgeDescriptor",
        "RuntimeBridgeError",
        "RuntimeBridgeHandle",
        "RuntimeBridgeId",
        "RuntimeBridgeReloadSpec",
        "RuntimeBridgeAuditSpec",
        "RuntimeBridgeReloadHandle",
    ] {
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
fn public_records_support_construction_and_field_access() {
    let report = check(
        r#"
fn requirement(id: CapabilityId, stage: StageRequirement, effects: Set<EffectTag>, span: SourceSpan) -> CapabilityRequirement {
  { id: id, stage: stage, declared_effects: effects, source_span: span }
}
fn contract(requirements: List<CapabilityRequirement>, path: Option<Path>) -> CapabilityRequirementSet {
  { requirements: requirements, manifest_path: path }
}
fn audit(domain: string, events: Set<string>, required: bool, checklist: List<string>) -> RuntimeBridgeAuditSpec {
  { audit_domain: domain, mandatory_events: events, requires_audit_effect: required, rollout_checklist: checklist }
}
fn descriptor(id: RuntimeBridgeId, stage: StageId, capabilities: Set<CapabilityId>, effects: Set<EffectTag>, targets: Set<string>, reload: Option<RuntimeBridgeReloadSpec>, audit: RuntimeBridgeAuditSpec, path: Option<Path>) -> RuntimeBridgeDescriptor {
  { id: id, stage: stage, required_capabilities: capabilities, required_effects: effects, target_profiles: targets, reload: reload, audit: audit, manifest_path: path }
}
fn declared(value: CapabilityRequirement) -> Set<EffectTag> { value.declared_effects }
fn target_profiles(value: RuntimeBridgeDescriptor) -> Set<string> { value.target_profiles }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn operation_generated_records_expose_only_read_access() {
    let report = check(
        r#"
fn plugin_code(value: PluginInvokeError) -> string { value.code }
fn bridge_stage(value: RuntimeBridgeHandle) -> StageId { value.stage }
fn bridge_reload(value: RuntimeBridgeHandle) -> Option<RuntimeBridgeReloadHandle> { value.reload }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(code: string, message: string) -> PluginInvokeError { { code: code, message: message } }",
        "fn bad(id: RuntimeBridgeId, stage: StageId, reload: Option<RuntimeBridgeReloadHandle>) -> RuntimeBridgeHandle { { id: id, stage: stage, reload: reload } }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }

    for source in [
        "fn bad(value: PluginInvokeError) !{write} { value.code =  value.code }",
        "fn bad(value: RuntimeBridgeHandle) !{write} { value.stage =  value.stage }",
        "fn bad(value: RuntimeBridgeDescriptor) !{write} { value.stage =  value.stage }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"language.record.immutable_assignment"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn opaque_provider_types_reject_raw_record_construction() {
    for source in [
        "fn bad() -> PlatformInfo { {} }",
        "fn bad() -> RuntimeBridgeReloadSpec { {} }",
        "fn bad() -> RuntimeBridgeReloadHandle { {} }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn runtime_bridge_error_exposes_eight_constructors_and_requires_exhaustive_matches() {
    let report = check(
        r#"
fn e0() -> RuntimeBridgeError { RuntimeBridgeError.RegistryUnavailable }
fn e1(id: RuntimeBridgeId) -> RuntimeBridgeError { RuntimeBridgeError.AlreadyRegistered(id) }
fn e2(id: RuntimeBridgeId) -> RuntimeBridgeError { RuntimeBridgeError.NotFound(id) }
fn e3(id: RuntimeBridgeId, capability: CapabilityId, required: StageRequirement, actual: Option<StageId>, code: string, detail: string) -> RuntimeBridgeError { RuntimeBridgeError.CapabilityViolation(id, capability, required, actual, code, detail) }
fn e4(id: RuntimeBridgeId, expected: string, actual: string) -> RuntimeBridgeError { RuntimeBridgeError.TargetMismatch(id, expected, actual) }
fn e5(id: RuntimeBridgeId, required: StageRequirement, actual: StageId) -> RuntimeBridgeError { RuntimeBridgeError.StageViolation(id, required, actual) }
fn e6(id: RuntimeBridgeId) -> RuntimeBridgeError { RuntimeBridgeError.ReloadUnsupported(id) }
fn e7(id: RuntimeBridgeId, message: Option<string>) -> RuntimeBridgeError { RuntimeBridgeError.ReloadFailure(id, message) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad() -> RuntimeBridgeError { RuntimeBridgeError.NotFound }",
        "fn bad(id: RuntimeBridgeId) -> RuntimeBridgeError { RuntimeBridgeError.CapabilityViolation(id) }",
        "fn bad(id: RuntimeBridgeId) -> RuntimeBridgeError { RuntimeBridgeError.Unknown(id) }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }

    let report = check(
        "fn bad(value: RuntimeBridgeError) -> int { match value with | RuntimeBridgeError.RegistryUnavailable -> 0 }",
    );
    assert!(
        codes(&report).contains(&"pattern.exhaustiveness.missing"),
        "{:?}",
        report.violations
    );
}
