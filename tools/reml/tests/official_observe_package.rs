use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use std::process::Command;

#[test]
fn official_observe_reaches_native_aot_and_wasm_fails_closed() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = std::env::var_os("REML_FRONTEND")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            repository
                .join("compiler/frontend/target/debug")
                .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX))
        });
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("official observe package workspace");
    let package_source = temp.path().join("reml-official-observe.reml");
    let identity_path = temp.path().join("reml-official-observe.identity.json");
    let artifact_path = temp.path().join("reml-official-observe.traits.json");
    std::fs::write(&package_source, "module Official.Observe\n").expect("write package source");
    let identity = PackageIdentity {
        name: "reml-official-observe".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-observe".into(),
        checksum_sha256: "8".repeat(64),
    };
    std::fs::write(&identity_path, serde_json::to_vec(&identity).unwrap()).expect("write identity");
    let export = Command::new(&frontend)
        .args([
            "--emit-trait-artifact",
            artifact_path.to_str().unwrap(),
            "--package-identity",
            identity_path.to_str().unwrap(),
            package_source.to_str().unwrap(),
        ])
        .output()
        .expect("export official observe artifact");
    assert_eq!(
        export.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&export.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&artifact_path).expect("read package artifact"),
    )
    .expect("validate package artifact");
    let lock_path = temp.path().join("reml.package-resolution.json");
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
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");

    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &consumer,
        r#"module Packages.ObserveConsumer
use package(Observe).official.observe as Observe
use std.collections.map as Map

fn detach_bridge(bridge_handle: BridgeHandle) -> Result<(), BridgeError> !{observe} { Observe.bridge.detach(bridge_handle) }
fn diagnostic_bridge(options: DiagnosticLogOptions) -> Bridge { Observe.bridge.diagnostic_to_log(options) }
fn flush_bridge(bridge_handle: BridgeHandle, deadline: Deadline) -> Result<(), BridgeError> !{observe, io_async} { Observe.bridge.flush(bridge_handle, deadline) }
fn install_bridge(bridge: Bridge) -> Result<BridgeHandle, BridgeError> !{observe} { Observe.bridge.install(bridge) }
fn trace_bridge(options: LogTraceOptions) -> Bridge { Observe.bridge.log_to_trace(options) }
fn audit_bridge(options: SecurityAuditOptions) -> Bridge { Observe.bridge.security_to_audit(options) }
fn add_metric(counter: Counter, value: uint, attributes: Map<string, MetricValue>) -> Result<(), BridgeError> !{observe} { Observe.metric.add(counter, value, attributes) }
fn make_counter(name: string, options: MetricOptions) -> Result<Counter, BridgeError> !{observe} { Observe.metric.counter(name, options) }
fn make_histogram(name: string, options: HistogramOptions) -> Result<Histogram, ObserveError> !{observe} { Observe.metric.histogram(name, options) }
fn record_metric(histogram: Histogram, value: float, attributes: Map<string, MetricValue>) -> Result<(), ObserveError> !{observe} { Observe.metric.record(histogram, value, attributes) }
fn shutdown_observe(deadline: Deadline) -> Result<(), ObserveError> !{observe, io_async} { Observe.shutdown(deadline) }
fn make_span(name: string, attributes: Map<string, MetricValue>) -> Result<Span, TraceError> !{observe} { Observe.trace.span(name, attributes) }
fn current_context() -> Result<TraceContext, TraceError> !{observe} { Observe.trace.context() }
fn emit_event(span: Span, name: string, attributes: Map<string, MetricValue>) -> Result<(), TraceError> !{observe} { Observe.trace.event(span, name, attributes) }
fn extract_context(carrier: HeaderMap) -> Result<TraceContext, TraceError> { Observe.trace.extract(carrier) }
fn within_span<T, E>(span: Span, run: () -> Result<T, E>) -> Result<T, E> { Observe.trace.in_span(span, run) }
fn inject_context(context: TraceContext, carrier: &write HeaderMap) -> Result<(), TraceError> { Observe.trace.inject(context, carrier) }

fn main() -> int {
  let options: DiagnosticLogOptions = { include_notes: true, max_message_bytes: 128 as uint }
  let _bridge = Observe.bridge.diagnostic_to_log(options)
  0
}
"#,
    )
    .expect("write consumer");

    let mir_path = temp.path().join("official-observe.mir.json");
    let lower = Command::new(&frontend)
        .args([
            "--output",
            "json",
            "--emit-mir",
            mir_path.to_str().unwrap(),
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("lower official observe consumer");
    assert_eq!(
        lower.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&lower.stdout),
        String::from_utf8_lossy(&lower.stderr)
    );
    assert!(mir_path.is_file());

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("run official observe consumer");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );

    let wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("reject official observe Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
