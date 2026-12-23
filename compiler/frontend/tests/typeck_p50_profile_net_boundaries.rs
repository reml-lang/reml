use reml_api_ids::StdApiId;
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    export_trait_environment, RuntimeCapability, StageId, TraitArtifactFingerprints,
    TypecheckConfig, TypecheckDriver,
};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn resolved_profile() -> (
    reml_contracts::trait_environment::TraitEnvironmentArtifact,
    PackageResolutionLock,
) {
    let provider_source = parse(
        r#"
module Profile.Net
pub trait SocketResource {}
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
        name: "reml-profile-net".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-net".into(),
        checksum_sha256: "9".repeat(64),
    };
    let artifact = export_trait_environment(
        &provider_source,
        &provider_report.typed_module,
        package.clone(),
        "profile.net",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "profile-net:test".into(),
        },
    )
    .expect("profile net provider artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "NetProfile".into(),
            package_id: package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: package,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    (artifact, lock)
}

#[test]
fn profile_net_does_not_resolve_as_a_core_surface_without_an_artifact() {
    let module = parse(
        r#"
use package(NetProfile).profile.net.local as Local
fn bind(name: LocalSocketName) -> Result<LocalListener, NetError> !{net} { Local.bind(name) }
"#,
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(!report.violations.is_empty());
}

#[test]
fn only_the_resolved_net_profile_artifact_enables_its_apis_and_referenced_types() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        r#"
use package(NetProfile).profile.net.local as Local
use package(NetProfile).profile.net.tcp as Tcp
use package(NetProfile).profile.net.udp as Udp

fn local_bind(name: LocalSocketName) -> Result<LocalListener, NetError> { Local.bind(name) }
fn local_connect(name: LocalSocketName, deadline: Option<Deadline>) -> Result<LocalStream, NetError> { Local.connect(name, deadline) }
fn accept(listener: &write TcpListener, cancellation: Cancellation) -> Result<(TcpStream, SocketAddress), NetError> { Tcp.accept(listener, cancellation) }
fn bind(address: SocketAddress, options: ListenOptions) -> Result<TcpListener, NetError> { Tcp.bind(address, options) }
fn close_stream(stream: &TcpStream) -> Result<(), NetError> { Tcp.close(stream) }
fn connect(address: SocketAddress, options: ConnectOptions) -> Result<TcpStream, NetError> { Tcp.connect(address, options) }
fn tcp_local_address(listener: &TcpListener) -> Result<SocketAddress, NetError> { Tcp.local_address(listener) }
fn read(stream: &write TcpStream, max_bytes: uint, cancellation: Cancellation) -> Result<bytes, NetError> { Tcp.read(stream, max_bytes, cancellation) }
fn shutdown(stream: &write TcpStream, direction: ShutdownDirection) -> Result<(), NetError> { Tcp.shutdown(stream, direction) }
fn write(stream: &write TcpStream, bytes: bytes, cancellation: Cancellation) -> Result<uint, NetError> { Tcp.write(stream, bytes, cancellation) }
fn udp_bind(address: SocketAddress, options: UdpOptions) -> Result<UdpSocket, NetError> { Udp.bind(address, options) }
fn udp_close(socket: &UdpSocket) -> Result<(), NetError> { Udp.close(socket) }
fn udp_local_address(socket: &UdpSocket) -> Result<SocketAddress, NetError> { Udp.local_address(socket) }
fn receive(socket: &write UdpSocket, limit: uint, deadline: Option<Deadline>, cancellation: Cancellation) -> Result<Datagram, NetError> { Udp.receive_from(socket, limit, deadline, cancellation) }
fn send(socket: &write UdpSocket, bytes: bytes, peer: SocketAddress, deadline: Option<Deadline>, cancellation: Cancellation) -> Result<uint, NetError> { Udp.send_to(socket, bytes, peer, deadline, cancellation) }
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
        "profile.net.local.bind",
        "profile.net.local.connect",
        "profile.net.tcp.accept",
        "profile.net.tcp.bind",
        "profile.net.tcp.close",
        "profile.net.tcp.connect",
        "profile.net.tcp.local_address",
        "profile.net.tcp.read",
        "profile.net.tcp.shutdown",
        "profile.net.tcp.write",
        "profile.net.udp.bind",
        "profile.net.udp.close",
        "profile.net.udp.local_address",
        "profile.net.udp.receive_from",
        "profile.net.udp.send_to",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            output
                .report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}にStdApiIdが必要"
        );
    }
}

#[test]
fn tcp_connect_keeps_the_body_effects_and_declared_bound_separate() {
    let (artifact, lock) = resolved_profile();
    let source = r#"
module Consumer.Main
use package(NetProfile).profile.net.tcp as Tcp

@requires_capability(id: "net.tcp.connect", stage: "stable")
fn connect(address: SocketAddress, options: ConnectOptions) -> Result<TcpStream, NetError>
  !{panic, net, io.async} {
  Tcp.connect(address, options)
}
"#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let config = TypecheckConfig::builder()
        .runtime_capabilities(vec![RuntimeCapability::new(
            "net.tcp.connect",
            StageId::stable(),
        )])
        .build();
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        parsed.value.as_ref(),
        &config,
        &lock,
        "Consumer.Main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &parsed.path_syntax,
    )
    .expect("型検査済みのTCP接続");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    let function = output
        .report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "connect")
        .unwrap();
    let details = function.effect_details.as_ref().unwrap();
    assert_eq!(function.effects, ["panic", "io.async", "net"]);
    assert_eq!(details.inferred_effects, ["io.async", "net"]);
    assert!(details.inference_complete);
    assert_eq!(
        function.capability_requirements[0].id.as_deref(),
        Some("net.tcp.connect")
    );
}

#[test]
fn unrelated_profile_artifacts_do_not_enable_net_apis() {
    let (mut artifact, mut lock) = resolved_profile();
    artifact.package.name = "reml-profile-host".into();
    lock.packages[0].identity.name = "reml-profile-host".into();
    lock.direct_dependencies[0].package_id = lock.packages[0].identity.canonical_id();
    lock.packages[0].artifact_sha256 = trait_artifact_sha256(&artifact).expect("artifact hash");
    let consumer = ParserDriver::parse(
        "use package(NetProfile).profile.net.local as Local\nfn bind(name: LocalSocketName) -> Result<LocalListener, NetError> { Local.bind(name) }",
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
    .expect("resolved unrelated profile");
    assert!(!output.report.is_success());
}

#[test]
fn sealed_socket_resource_requires_a_tcp_handle() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        "use package(NetProfile).profile.net.tcp as Tcp\nfn bad(value: int) -> Result<(), NetError> { Tcp.close(value) }",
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
    assert!(!output.report.is_success());
    assert!(output
        .report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.obligation.missing"));
}

#[test]
fn udp_bind_requires_udp_options() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        "use package(NetProfile).profile.net.udp as Udp\nfn bad(address: SocketAddress) -> Result<UdpSocket, NetError> { Udp.bind(address, 1) }",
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
    assert!(!output.report.is_success());
    assert!(output
        .report
        .violations
        .iter()
        .any(|violation| violation.code == "type.mismatch"));
}
