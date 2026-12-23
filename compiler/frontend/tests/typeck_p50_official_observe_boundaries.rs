use reml_api_ids::StdApiId;
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn resolved_observe_report(consumer: &str) -> bool {
    let package_source = parse("module Official.Observe\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-observe".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-observe".into(),
        checksum_sha256: "8".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Official.Observe",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "reml-official-observe:test".into(),
        },
    )
    .expect("official observe package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Observe".into(),
            package_id: package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: package,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    let consumer = ParserDriver::parse(consumer);
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let report = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved package typecheck")
    .report;
    if !report.is_success() {
        eprintln!("{:?}", report.violations);
    }
    if report.is_success() {
        for path in [
            "official.observe.bridge.detach",
            "official.observe.bridge.diagnostic_to_log",
            "official.observe.bridge.flush",
            "official.observe.bridge.install",
            "official.observe.bridge.log_to_trace",
            "official.observe.bridge.security_to_audit",
            "official.observe.metric.add",
            "official.observe.metric.counter",
            "official.observe.metric.histogram",
            "official.observe.metric.record",
            "official.observe.shutdown",
            "official.observe.trace.span",
            "official.observe.trace.context",
            "official.observe.trace.event",
            "official.observe.trace.extract",
            "official.observe.trace.in_span",
            "official.observe.trace.inject",
        ] {
            let id = StdApiId::from_canonical_path(path);
            assert!(
                report
                    .mir
                    .functions
                    .iter()
                    .flat_map(|function| function.exprs.iter())
                    .any(|expr| expr.std_api_id == Some(id)),
                "{path}にStdApiIdが必要"
            );
        }
    }
    report.is_success()
}

const CONSUMER: &str = r#"use package(Observe).official.observe as Observe
fn detach(bridge_handle: BridgeHandle) -> Result<(), BridgeError> !{observe} { Observe.bridge.detach(bridge_handle) }
fn diagnostic(options: DiagnosticLogOptions) -> Bridge { Observe.bridge.diagnostic_to_log(options) }
fn flush(bridge_handle: BridgeHandle, deadline: Deadline) -> Result<(), BridgeError> !{observe} { Observe.bridge.flush(bridge_handle, deadline) }
fn install(bridge: Bridge) -> Result<BridgeHandle, BridgeError> !{observe} { Observe.bridge.install(bridge) }
fn trace(options: LogTraceOptions) -> Bridge { Observe.bridge.log_to_trace(options) }
fn audit(options: SecurityAuditOptions) -> Bridge { Observe.bridge.security_to_audit(options) }
fn add(counter: Counter, value: uint, attributes: Map<string, MetricValue>) -> Result<(), BridgeError> !{observe} { Observe.metric.add(counter, value, attributes) }
fn counter(name: string, options: MetricOptions) -> Result<Counter, BridgeError> !{observe} { Observe.metric.counter(name, options) }
fn histogram(name: string, options: HistogramOptions) -> Result<Histogram, ObserveError> !{observe} { Observe.metric.histogram(name, options) }
fn record(histogram: Histogram, value: float, attributes: Map<string, MetricValue>) -> Result<(), ObserveError> !{observe} { Observe.metric.record(histogram, value, attributes) }
fn shutdown(deadline: Deadline) -> Result<(), ObserveError> !{observe, io_async} { Observe.shutdown(deadline) }
fn span(name: string, attributes: Map<string, MetricValue>) -> Result<Span, TraceError> !{observe} { Observe.trace.span(name, attributes) }
fn context() -> Result<TraceContext, TraceError> !{observe} { Observe.trace.context() }
fn event(span: Span, name: string, attributes: Map<string, MetricValue>) -> Result<(), TraceError> !{observe} { Observe.trace.event(span, name, attributes) }
fn extract(carrier: HeaderMap) -> Result<TraceContext, TraceError> { Observe.trace.extract(carrier) }
fn in_span<T, E>(span: Span, run: () -> Result<T, E>) -> Result<T, E> !{observe} { Observe.trace.in_span(span, run) }
fn inject(context: TraceContext, carrier: &write HeaderMap) -> Result<(), TraceError> { Observe.trace.inject(context, carrier) }
"#;

#[test]
fn official_observe_is_unregistered_without_a_resolved_package() {
    let report = TypecheckDriver::infer_module(Some(&parse(CONSUMER)), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_observe_package_enables_seventeen_values_and_sixteen_types() {
    assert!(resolved_observe_report(CONSUMER));
}

#[test]
fn observe_signatures_require_explicit_options_and_attributes() {
    let missing_options = r#"use package(Observe).official.observe as Observe
fn bad(name: string) -> Result<Counter, BridgeError> !{observe} { Observe.metric.counter(name) }
"#;
    let missing_attributes = r#"use package(Observe).official.observe as Observe
fn bad(counter: Counter, value: uint) -> Result<(), BridgeError> !{observe} { Observe.metric.add(counter, value) }
"#;
    let missing_span_attributes = r#"use package(Observe).official.observe as Observe
fn bad(name: string) -> Result<Span, TraceError> !{observe} { Observe.trace.span(name) }
"#;
    assert!(!resolved_observe_report(missing_options));
    assert!(!resolved_observe_report(missing_attributes));
    assert!(!resolved_observe_report(missing_span_attributes));
}
