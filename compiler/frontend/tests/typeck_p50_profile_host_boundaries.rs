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

#[test]
fn profile_host_does_not_resolve_as_a_core_surface_without_an_artifact() {
    let module = parse(
        r#"
use package(HostProfile).profile.host.capability as Capability

fn make_manifest() -> CapabilityManifest {
  Capability.manifest()
}
"#,
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        !report.violations.is_empty(),
        "runtime-profile artifactなしにprofile.hostを解決してはならない"
    );
}

#[test]
fn only_the_resolved_host_profile_artifact_enables_fourteen_apis() {
    let provider_source = parse(
        r#"
module Profile.Host
pub trait HostMessage {}
impl HostMessage for int {}
"#,
    );
    let provider_report =
        TypecheckDriver::infer_module(Some(&provider_source), &TypecheckConfig::default());
    assert!(
        provider_report.is_success(),
        "{:?}",
        provider_report.violations
    );
    let package = PackageIdentity {
        name: "reml-profile-host".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-host".into(),
        checksum_sha256: "e".repeat(64),
    };
    let artifact = export_trait_environment(
        &provider_source,
        &provider_report.typed_module,
        package.clone(),
        "profile.host",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "profile-host:test".into(),
        },
    )
    .expect("profile host provider artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "HostProfile".into(),
            package_id: package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: package,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    let consumer = ParserDriver::parse(
        r#"
use package(HostProfile).profile.host.capability as Capability
use package(HostProfile).profile.host.event as HostEvent

fn manifest() -> CapabilityManifest {
  Capability.manifest()
}

fn require_capability(manifest: CapabilityManifest, id: CapabilityId, limits: ResourceLimitSet) -> CapabilityManifest {
  Capability.require(manifest, id, limits)
}

fn instantiate(manifest: CapabilityManifest) -> Result<Host, HostError> {
  Capability.instantiate(manifest)
}

fn query(host: Host, id: CapabilityId) -> CapabilityStatus {
  Capability.query(host, id)
}

fn query_detail(host: Host, id: CapabilityId) -> CapabilityStatusDetail {
  Capability.query_detail(host, id)
}

fn request(host: &write Host, id: CapabilityId) -> Result<CapabilityGrant, HostError> {
  Capability.request(host, id)
}

fn revoke(host: &write Host, grant: CapabilityGrant) -> Result<(), HostError> {
  Capability.revoke(host, grant)
}

fn shutdown(host: Host) -> Result<(), HostError> {
  Capability.shutdown(host)
}

fn create_loop(options: EventLoopOptions) -> EventLoop {
  HostEvent.create_loop(options)
}

fn post(event_loop: &write EventLoop, message: int) -> Result<(), HostError> {
  HostEvent.post(event_loop, message)
}

fn receive(event_loop: &write EventLoop, cancellation: Cancellation) -> Result<int, HostError> {
  HostEvent.receive(event_loop, cancellation)
}

fn suspend(event_loop: &write EventLoop) -> Result<SuspendToken, HostError> {
  HostEvent.suspend(event_loop)
}

fn resume(event_loop: &write EventLoop, token: SuspendToken) -> Result<(), HostError> {
  HostEvent.resume(event_loop, token)
}

fn terminate(event_loop: EventLoop, deadline: Deadline) -> Result<(), HostError> {
  HostEvent.terminate(event_loop, deadline)
}
"#,
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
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
    .expect("resolved profile typecheck");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    for path in [
        "profile.host.capability.instantiate",
        "profile.host.capability.manifest",
        "profile.host.capability.query",
        "profile.host.capability.query_detail",
        "profile.host.capability.request",
        "profile.host.capability.require",
        "profile.host.capability.revoke",
        "profile.host.capability.shutdown",
        "profile.host.event.create_loop",
        "profile.host.event.post",
        "profile.host.event.receive",
        "profile.host.event.resume",
        "profile.host.event.suspend",
        "profile.host.event.terminate",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            output
                .report
                .mir
                .functions
                .iter()
                .flat_map(|function| function.exprs.iter())
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}にStdApiIdが必要"
        );
    }
}
