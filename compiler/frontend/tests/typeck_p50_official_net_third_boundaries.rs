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

fn resolved_net_report(consumer: &str) -> bool {
    let package_source = parse("module Official.Net\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-net".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-net".into(),
        checksum_sha256: "8".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Official.Net",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "reml-official-net:test".into(),
        },
    )
    .expect("official net package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialNet".into(),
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
            "official.net.websocket.close",
            "official.net.websocket.connect",
            "official.net.websocket.ping",
            "official.net.websocket.receive",
            "official.net.websocket.send",
            "official.net.websocket.upgrade",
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

const CONSUMER: &str = r#"use package(OfficialNet).official.net as Net
fn text(value: string) -> Message { Message.Text(value) }
fn binary(value: bytes) -> Message { Message.Binary(value) }
fn connect(url: Url, options: WebSocketOptions) -> Result<WebSocket, WebSocketError> { Net.websocket.connect(url, options) }
fn send(socket: WebSocket, message: Message, cancellation: Cancellation) -> Result<(), WebSocketError> { Net.websocket.send(socket, message, cancellation) }
fn receive(socket: WebSocket, cancellation: Cancellation) -> Result<Option<Message>, WebSocketError> { Net.websocket.receive(socket, cancellation) }
fn ping(socket: WebSocket, payload: bytes) -> Result<(), WebSocketError> { Net.websocket.ping(socket, payload) }
fn close(socket: WebSocket, code: CloseCode, reason: string) -> Result<(), WebSocketError> { Net.websocket.close(socket, code, reason) }
fn upgrade(request: Request, options: WebSocketOptions) -> Result<(Response, WebSocket), WebSocketError> { Net.websocket.upgrade(request, options) }
"#;

#[test]
fn third_official_net_group_is_unregistered_without_a_resolved_package() {
    let report = TypecheckDriver::infer_module(Some(&parse(CONSUMER)), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn resolved_net_package_enables_six_values_five_types_and_two_constructors_in_the_third_group() {
    assert!(resolved_net_report(CONSUMER));
}

#[test]
fn websocket_connect_and_close_require_all_arguments() {
    assert!(!resolved_net_report(
        "use package(OfficialNet).official.net as Net\nfn bad(url: Url) { Net.websocket.connect(url) }\n"
    ));
    assert!(!resolved_net_report(
        "use package(OfficialNet).official.net as Net\nfn bad(socket: WebSocket) { Net.websocket.close(socket) }\n"
    ));
}
