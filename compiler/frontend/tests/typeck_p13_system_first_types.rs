use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::semantics::mir::MirExprKind;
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
fn stage_and_effect_tag_preserve_canonical_alias_identity() {
    let report = check(
        r#"
fn to_stage(value: StageId) -> Stage { value }
fn to_stage_id(value: Stage) -> StageId { value }
fn beta() -> Stage { StageId.Beta }
fn stable_alias() -> Stage { Stage.Stable }
fn beta_alias(value: Stage) -> bool {
  match value with
  | Stage.Beta -> true
  | _ -> false
}
fn experimental_dot() -> StageId { StageId.Experimental }
fn beta_dot() -> StageId { StageId.Beta }
fn stable_dot() -> StageId { StageId.Stable }
fn to_tag(value: string) -> EffectTag { value }
fn to_str(value: EffectTag) -> string { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let stable_alias = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "stable_alias")
        .expect("stable_aliasのMIR");
    assert!(stable_alias.exprs.iter().any(|expression| {
        matches!(&expression.kind, MirExprKind::Identifier { ident, .. } if ident.name == "StageId::Stable")
    }));

    for variant in [
        "StageId.Alpha",
        "Stage.Alpha",
        "Experimental",
        "Beta",
        "Stable",
    ] {
        let unresolved = check(&format!("fn bad() -> StageId {{ {variant} }}"));
        assert!(
            codes(&unresolved).contains(&"language.scope.unresolved_ident"),
            "{variant}: {:?}",
            unresolved.violations
        );
    }
}

#[test]
fn typed_capabilities_have_distinct_opaque_type_identities() {
    for name in [
        "GcCapability",
        "IoCapability",
        "AsyncCapability",
        "FiberCapability",
        "ActorRuntimeCapability",
        "AuditCapability",
        "MetricsCapability",
        "PluginCapability",
        "SyscallCapability",
        "ProcessCapability",
        "MemoryCapability",
        "SignalCapability",
        "HardwareCapability",
        "RealTimeCapability",
        "SecurityCapability",
    ] {
        let raw_int = check(&format!("fn bad(value: int) -> {name} {{ value }}"));
        assert!(
            codes(&raw_int).contains(&"type.mismatch"),
            "{name}: {:?}",
            raw_int.violations
        );
        let raw_record = check(&format!("fn bad() -> {name} {{ {{ raw: 0 }} }}"));
        assert!(
            codes(&raw_record).contains(&"type.mismatch"),
            "{name}: {:?}",
            raw_record.violations
        );
    }

    let distinct = check("fn bad(value: IoCapability) -> GcCapability { value }");
    assert!(
        codes(&distinct).contains(&"type.mismatch"),
        "{:?}",
        distinct.violations
    );
}

#[test]
fn capability_stage_source_and_audit_types_are_nongeneric() {
    for name in [
        "CapabilityRegistry",
        "EffectTag",
        "SourceSpan",
        "Stage",
        "StageId",
        "AuditContext",
        "AuditEnvelope",
        "AuditEvent",
    ] {
        let source = format!(
            "use std.system.audit.{{AuditEnvelope}}\nfn bad(value: {name}<int>) -> int {{ 0 }}"
        );
        let report = check(&source);
        assert!(
            codes(&report).contains(&"type.generic_arity_mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn source_span_and_audit_envelope_support_structural_literals_and_read_only_fields() {
    let report = check(
        r#"
use std.system.audit.{AuditEnvelope as Envelope}

fn make_span(start: int, end: int) -> SourceSpan { { start, end } }
fn span_start(value: SourceSpan) -> int { value.start }
fn make_envelope(audit_id: Option<Uuid>, change_set: Option<Json>, capability: Option<CapabilityId>, metadata: Map<string, Json>) -> Envelope {
  { audit_id, change_set, capability, metadata }
}
fn envelope_id(value: Envelope) -> Option<Uuid> { value.audit_id }
fn envelope_capability(value: Envelope) -> Option<CapabilityId> { value.capability }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(value: SourceSpan) !{write} { value.start =  value.end }",
        "use std.system.audit.{AuditEnvelope as Envelope}\nfn bad(value: Envelope) !{write} { value.audit_id = value.audit_id }",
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
fn qualified_record_literals_check_the_selected_type() {
    let report = check(
        r#"
use std.system.audit as Audit
use std.system.audit.{AuditEnvelope as Envelope}

fn fully_qualified(metadata: Map<string, Json>) -> Envelope {
  std.system.audit.AuditEnvelope { audit_id: None, change_set: None, capability: None, metadata }
}
fn module_alias(metadata: Map<string, Json>) -> Audit.AuditEnvelope {
  Audit.AuditEnvelope { audit_id: None, change_set: None, capability: None, metadata }
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let wrong_namespace = check(
        r#"
type alias Envelope = { value: int }
fn bad() { Unknown.Envelope { value: 42 } }
"#,
    );
    assert!(
        codes(&wrong_namespace).contains(&"type.unresolved_ident"),
        "{:?}",
        wrong_namespace.violations
    );

    let wrong_fields = check(
        "fn bad() { std.system.audit.AuditEnvelope { audit_id: None, change_set: None, capability: None, metadata: 42 } }",
    );
    assert!(
        codes(&wrong_fields).contains(&"type.mismatch"),
        "{:?}",
        wrong_fields.violations
    );

    let nominal =
        check("struct Point { value: int }\nfn make() -> int { Point { value: 42 }.value }");
    assert!(nominal.violations.is_empty(), "{:?}", nominal.violations);
}

#[test]
fn qualified_selection_before_a_control_body_is_an_expression() {
    let report = check(
        r#"
type alias Gate = { Enabled: bool }
fn choose() -> int {
  let gate = Gate { Enabled: false }
  let skip = ()
  while gate.Enabled { skip }
  let answer = 42
  if gate.Enabled { 1 } else { answer }
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn registry_and_audit_context_reject_raw_literals_and_allow_context_field_access() {
    let projection = check(
        r#"
fn registry_io(value: CapabilityRegistry) -> IoCapability { value.io }
fn context_domain(value: AuditContext) -> string { value.domain }
fn context_sink(value: AuditContext) -> AuditSink { value.sink }
"#,
    );
    assert!(
        projection.violations.is_empty(),
        "{:?}",
        projection.violations
    );

    let registry =
        check("fn bad(value: CapabilityRegistry) -> CapabilityRegistry { { io: value.io } }");
    assert!(
        codes(&registry).contains(&"type.mismatch"),
        "{:?}",
        registry.violations
    );

    let context = check(
        "fn bad(domain: string, subject: string, sink: AuditSink, metadata: Map<string, Json>) -> AuditContext { { domain, subject, sink, metadata } }",
    );
    assert!(
        codes(&context).contains(&"type.mismatch"),
        "{:?}",
        context.violations
    );
}

#[test]
fn audit_event_exposes_15_canonical_constructors_and_the_custom_payload() {
    let report = check(
        r#"
fn c00() -> AuditEvent { AuditEvent.PipelineStarted }
fn c01() -> AuditEvent { AuditEvent.PipelineCompleted }
fn c02() -> AuditEvent { AuditEvent.PipelineFailed }
fn c03() -> AuditEvent { AuditEvent.CapabilityMismatch }
fn c04() -> AuditEvent { AuditEvent.AsyncSupervisorRestarted }
fn c05() -> AuditEvent { AuditEvent.AsyncSupervisorExhausted }
fn c06() -> AuditEvent { AuditEvent.ConfigCompatChanged }
fn c07() -> AuditEvent { AuditEvent.EnvMutation }
fn c08() -> AuditEvent { AuditEvent.FiberSpawned }
fn c09() -> AuditEvent { AuditEvent.FiberYielded }
fn c10() -> AuditEvent { AuditEvent.FiberParked }
fn c11() -> AuditEvent { AuditEvent.FiberWoken }
fn c12() -> AuditEvent { AuditEvent.FiberCompleted }
fn c13() -> AuditEvent { AuditEvent.FiberDropped }
fn c14(value: string) -> AuditEvent { AuditEvent.Custom(value) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let wrong = check("fn bad(value: int) -> AuditEvent { AuditEvent.Custom(value) }");
    assert!(
        codes(&wrong).contains(&"type.mismatch"),
        "{:?}",
        wrong.violations
    );
    let unknown = check("fn bad() -> AuditEvent { AuditEvent.Unknown }");
    assert!(
        codes(&unknown).contains(&"language.scope.unresolved_ident"),
        "{:?}",
        unknown.violations
    );
}
