use reml_api_ids::StdApiId;
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use std::process::Command;

fn contains_std_api_id(value: &serde_json::Value, expected: u64) -> bool {
    match value {
        serde_json::Value::Object(fields) => {
            fields.get("std_api_id").and_then(serde_json::Value::as_u64) == Some(expected)
                || fields
                    .values()
                    .any(|value| contains_std_api_id(value, expected))
        }
        serde_json::Value::Array(values) => values
            .iter()
            .any(|value| contains_std_api_id(value, expected)),
        _ => false,
    }
}

#[test]
fn official_net_reaches_native_aot_and_wasm_fails_closed() {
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

    let temp = tempfile::tempdir().expect("official net package workspace");
    let package_source = temp.path().join("reml-official-net.reml");
    let identity_path = temp.path().join("reml-official-net.identity.json");
    let artifact_path = temp.path().join("reml-official-net.traits.json");
    std::fs::write(&package_source, "module Official.Net\n").expect("write package source");
    let identity = PackageIdentity {
        name: "reml-official-net".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-net".into(),
        checksum_sha256: "7".repeat(64),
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
        .expect("export official net artifact");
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
            import_alias: "OfficialNet".into(),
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
        r#"module Packages.Consumer
use package(OfficialNet).official.net as Net

fn set_body(request: Request, bytes: bytes) -> Request { Net.http.body(request, bytes) }
fn take_stream(response: Response) -> BodyReader { Net.http.body_stream(response) }
fn make_client(options: ClientOptions) -> Result<Client, HttpError> { Net.http.client(options) }
fn close_response(response: Response) -> Result<(), HttpError> !{net} { Net.http.close(response) }
fn fetch(client: Client, url: Url, options: RequestOptions) -> Result<Response, HttpError> !{net, io.async} { Net.http.get(client, url, options) }
fn fetch_json(client: Client, url: Url, options: RequestOptions) -> Result<Json, HttpError> !{net, io.async} { Net.http.get_json(client, url, options) }
fn set_header(request: Request, name: HeaderName, value: string) -> Request { Net.http.header(request, name, value) }
fn add_query(request: Request, name: string, value: string) -> Request { Net.http.query(request, name, value) }
fn read(response: Response, limit: uint) -> () !{net, io.async} { let _body = Net.http.read_body(response, limit);
  () }
fn make_request(method: HttpMethod, url: Url) -> Request { Net.http.request(method, url) }
fn send(client: Client, request: Request, options: RequestOptions) -> Result<Response, HttpError> !{net, io.async} { Net.http.send(client, request, options) }
fn make_tls_client(options: TlsClientOptions) -> Result<TlsClient, TlsError> !{security} { Net.tls.client(options) }
fn close_tls(stream: TlsStream) -> Result<(), TlsError> !{net} { Net.tls.close(stream) }
fn connect_tls(client: TlsClient, stream: TcpStream, name: string, deadline: Option<Deadline>) -> Result<TlsStream, TlsError> !{net, security} { Net.tls.connect(client, stream, name, deadline) }
fn protocol(stream: TlsStream) -> Option<string> { Net.tls.negotiated_protocol(stream) }
fn certificate(stream: TlsStream) -> Result<CertificateInfo, TlsError> { Net.tls.peer_certificate(stream) }
fn websocket_text(value: string) -> Message { Message.Text(value) }
fn websocket_binary(value: bytes) -> Message { Message.Binary(value) }
fn websocket_connect(url: Url, options: WebSocketOptions) -> Result<WebSocket, WebSocketError> { Net.websocket.connect(url, options) }
fn websocket_send(socket: WebSocket, message: Message, cancellation: Cancellation) -> Result<(), WebSocketError> { Net.websocket.send(socket, message, cancellation) }
fn websocket_receive(socket: WebSocket, cancellation: Cancellation) -> Result<Option<Message>, WebSocketError> { Net.websocket.receive(socket, cancellation) }
fn websocket_ping(socket: WebSocket, payload: bytes) -> Result<(), WebSocketError> { Net.websocket.ping(socket, payload) }
fn websocket_close(socket: WebSocket, code: CloseCode, reason: string) -> Result<(), WebSocketError> { Net.websocket.close(socket, code, reason) }
fn websocket_upgrade(request: Request, options: WebSocketOptions) -> Result<(Response, WebSocket), WebSocketError> { Net.websocket.upgrade(request, options) }

fn main() -> int { 0 }
"#,
    )
    .expect("write consumer");

    let mir_path = temp.path().join("official-net.mir.json");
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
        .expect("lower official net consumer");
    assert_eq!(
        lower.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&lower.stdout),
        String::from_utf8_lossy(&lower.stderr)
    );
    assert!(mir_path.is_file(), "official net MIR was not emitted");
    let mir: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&mir_path).expect("read official net MIR"))
            .expect("parse official net MIR");
    for path in [
        "official.net.http.read_body",
        "official.net.http.request",
        "official.net.http.send",
        "official.net.tls.client",
        "official.net.tls.close",
        "official.net.tls.connect",
        "official.net.tls.negotiated_protocol",
        "official.net.tls.peer_certificate",
        "official.net.websocket.close",
        "official.net.websocket.connect",
        "official.net.websocket.ping",
        "official.net.websocket.receive",
        "official.net.websocket.send",
        "official.net.websocket.upgrade",
    ] {
        assert!(
            contains_std_api_id(&mir, StdApiId::from_canonical_path(path).0),
            "{path} is missing from emitted MIR"
        );
    }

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
        .expect("run official net consumer");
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
        .expect("reject official net Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
