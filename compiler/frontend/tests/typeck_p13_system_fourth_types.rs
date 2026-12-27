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
fn metrics_and_capability_types_are_nongeneric() {
    for name in [
        "ExecutionMetricsScope",
        "MetricsRegistry",
        "ResourceLimitDigest",
        "CapabilityError",
        "CapabilityHandle",
        "CapabilityId",
        "CapabilityErrorKind",
        "CapabilityDescriptor",
        "CapabilityProvider",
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
fn operation_generated_records_expose_read_access_only() {
    let report = check(
        r#"
fn scope_registry(value: ExecutionMetricsScope) -> MetricsRegistry { value.registry }
fn error_kind(value: CapabilityError) -> CapabilityErrorKind { value.kind }
fn descriptor_provider(value: CapabilityDescriptor) -> CapabilityProvider { value.provider }
fn digest_memory(value: ResourceLimitDigest) -> Option<MemoryLimit> { value.memory }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(registry: MetricsRegistry, execution_id: string, pipeline_id: string, node_path: List<string>, resolved_limits: ResourceLimitDigest, execution_plan: Option<ExecutionPlanDigest>) -> ExecutionMetricsScope { { registry: registry, execution_id: execution_id, pipeline_id: pipeline_id, node_path: node_path, resolved_limits: resolved_limits, execution_plan: execution_plan } }",
        "fn bad(kind: CapabilityErrorKind, capability_id: Option<CapabilityId>, required_stage: Option<StageRequirement>, actual_stage: Option<StageId>, capability_metadata: Option<CapabilityDescriptor>, message: Option<string>) -> CapabilityError { { kind: kind, capability_id: capability_id, required_stage: required_stage, actual_stage: actual_stage, capability_metadata: capability_metadata, message: message } }",
        "fn bad(id: CapabilityId, stage: StageId, effect_scope: Set<EffectTag>, provider: CapabilityProvider, manifest_path: Option<Path>, last_verified_at: Option<Timestamp>) -> CapabilityDescriptor { { id: id, stage: stage, effect_scope: effect_scope, provider: provider, manifest_path: manifest_path, last_verified_at: last_verified_at } }",
    ] {
        let report = check(source);
        assert!(codes(&report).contains(&"type.mismatch"), "{source}: {:?}", report.violations);
    }

    let mutation =
        check("fn bad(value: CapabilityDescriptor) !{write} { value.stage =  value.stage }");
    assert!(
        codes(&mutation).contains(&"language.record.immutable_assignment"),
        "{:?}",
        mutation.violations
    );
}

#[test]
fn capability_exposes_25_canonical_constructors_and_their_payloads() {
    let report = check(
        r#"
fn h0(value: GcCapability) -> CapabilityHandle { CapabilityHandle.Gc(value) }
fn h1(value: IoCapability) -> CapabilityHandle { CapabilityHandle.Io(value) }
fn h2(value: AsyncCapability) -> CapabilityHandle { CapabilityHandle.Async(value) }
fn h3(value: FiberCapability) -> CapabilityHandle { CapabilityHandle.Fiber(value) }
fn h4(value: ActorRuntimeCapability) -> CapabilityHandle { CapabilityHandle.Actor(value) }
fn h5(value: AuditCapability) -> CapabilityHandle { CapabilityHandle.Audit(value) }
fn h6(value: MetricsCapability) -> CapabilityHandle { CapabilityHandle.Metrics(value) }
fn h7(value: PluginCapability) -> CapabilityHandle { CapabilityHandle.Plugin(value) }
fn h8(value: SyscallCapability) -> CapabilityHandle { CapabilityHandle.System(value) }
fn h9(value: ProcessCapability) -> CapabilityHandle { CapabilityHandle.Process(value) }
fn h10(value: MemoryCapability) -> CapabilityHandle { CapabilityHandle.Memory(value) }
fn h11(value: SignalCapability) -> CapabilityHandle { CapabilityHandle.Signal(value) }
fn h12(value: HardwareCapability) -> CapabilityHandle { CapabilityHandle.Hardware(value) }
fn h13(value: RealTimeCapability) -> CapabilityHandle { CapabilityHandle.RealTime(value) }
fn h14(value: SecurityCapability) -> CapabilityHandle { CapabilityHandle.Security(value) }
fn e0() -> CapabilityErrorKind { CapabilityErrorKind.NotFound }
fn e1() -> CapabilityErrorKind { CapabilityErrorKind.AlreadyRegistered }
fn e2() -> CapabilityErrorKind { CapabilityErrorKind.InvalidHandle }
fn e3() -> CapabilityErrorKind { CapabilityErrorKind.SecurityViolation }
fn e4() -> CapabilityErrorKind { CapabilityErrorKind.UnsafeViolation }
fn e5() -> CapabilityErrorKind { CapabilityErrorKind.StageViolation }
fn p0() -> CapabilityProvider { CapabilityProvider.Core }
fn p1(package: string, version: Option<string>) -> CapabilityProvider { CapabilityProvider.Plugin(package, version) }
fn p2(name: string, version: Option<string>) -> CapabilityProvider { CapabilityProvider.ExternalBridge(name, version) }
fn p3(name: string) -> CapabilityProvider { CapabilityProvider.RuntimeComponent(name) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn capability_constructors_reject_unknown_variants_and_incorrect_payloads() {
    for source in [
        "fn bad(value: IoCapability) -> CapabilityHandle { CapabilityHandle.Gc(value) }",
        "fn bad() -> CapabilityHandle { CapabilityHandle.Collections }",
        "fn bad() -> CapabilityErrorKind { CapabilityErrorKind.NotRegistered }",
        "fn bad(name: string) -> CapabilityProvider { CapabilityProvider.Plugin(name) }",
        "fn bad() -> CapabilityProvider { CapabilityProvider.Native }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn three_closed_sum_types_require_exhaustive_matches() {
    for source in [
        "fn bad(value: CapabilityHandle) -> int { match value with | CapabilityHandle.Gc(inner) -> 0 }",
        "fn bad(value: CapabilityErrorKind) -> int { match value with | CapabilityErrorKind.NotFound -> 0 }",
        "fn bad(value: CapabilityProvider) -> int { match value with | CapabilityProvider.Core -> 0 }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"pattern.exhaustiveness.missing"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn realtime_timer_checks_handler_types_and_effects() {
    let valid = check(
        r#"
use std.system.runtime.realtime as Realtime
fn register(duration: Duration, callback: TimerHandler) -> Result<TimerHandle, RealTimeError> {
  Realtime.create_timer(duration, callback)
}
fn scheduled(event: TimerEvent) -> Instant { event.scheduled }
"#,
    );
    assert!(valid.violations.is_empty(), "{:?}", valid.violations);

    for (source, expected) in [
        (
            "fn bad(duration: Duration) -> Result<TimerHandle, RealTimeError> { std.system.runtime.realtime.create_timer(duration, _event => 42) }",
            "type.mismatch",
        ),
        (
            "@no_timer\nfn bad(duration: Duration) -> Result<Duration, RealTimeError> { std.system.runtime.realtime.sleep_precise(duration) }",
            "effects.contract.no_timer",
        ),
        (
            "@no_blocking\nfn bad(timer: TimerHandle) -> Result<(), RealTimeError> { std.system.runtime.realtime.wait_timer(timer) }",
            "effects.contract.no_blocking",
        ),
        (
            "@no_panic\nfn bad(duration: Duration) -> Result<TimerHandle, RealTimeError> { std.system.runtime.realtime.create_timer(duration, _event => panic(\"本体の失敗\")) }",
            "effects.contract.no_panic",
        ),
    ] {
        let report = check(source);
        assert!(codes(&report).contains(&expected), "{source}: {:?}", report.violations);
    }
}
