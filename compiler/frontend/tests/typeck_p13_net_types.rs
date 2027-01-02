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
fn client_config_allows_readonly_record_construction_and_field_reads() {
    let report = check(
        r#"
use base.builtin.map as Map
fn config() -> ClientConfig {
  { timeout_ms: Some(1500), max_redirects: 2, default_headers: Map.empty_map() }
}
fn timeout(value: ClientConfig) -> Option<int> { value.timeout_ms }
fn redirects(value: ClientConfig) -> int { value.max_redirects }
fn headers(value: ClientConfig) -> Map<string, string> { value.default_headers }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn net_operation_generated_records_allow_field_reads() {
    let report = check(
        r#"
fn datagram_bytes(value: Datagram) -> bytes { value.bytes }
fn datagram_peer(value: Datagram) -> SocketAddress { value.peer }
fn http_kind(value: HttpError) -> HttpErrorKind { value.kind }
fn http_cause(value: HttpError) -> Option<NetError> { value.cause }
fn net_kind(value: NetError) -> NetErrorKind { value.kind }
fn net_url(value: NetError) -> Option<Url> { value.url }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn net_operation_generated_records_reject_raw_literals() {
    for source in [
        r#"fn bad(bytes: bytes, peer: SocketAddress) -> Datagram { { bytes: bytes, peer: peer } }"#,
        r#"fn bad(kind: HttpErrorKind, cause: Option<NetError>) -> HttpError { { kind: kind, message: "x", diagnostic_key: "x", status: None, cause: cause } }"#,
        r#"fn bad(kind: NetErrorKind, url: Option<Url>) -> NetError { { kind: kind, message: "x", diagnostic_key: "x", retryable: false, url: url } }"#,
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn net_readonly_records_reject_field_reassignment() {
    for source in [
        "fn bad(value: ClientConfig) !{write} { value.max_redirects =  1 }",
        "fn bad(value: Datagram, bytes: bytes) !{write} { value.bytes =  bytes }",
        "fn bad(value: HttpError) !{write} { value.message =  \"x\" }",
        "fn bad(value: NetError) !{write} { value.retryable =  false }",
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
fn client_cannot_be_reused_after_a_direct_binding_transfer() {
    let report = check(
        r#"
fn invalid(client: Client) -> Client {
  let transferred = client
  client
}
"#,
    );
    assert!(
        codes(&report).contains(&"ownership.unique.use_after_move"),
        "{:?}",
        report.violations
    );
}

#[test]
fn http_requests_borrow_the_client_for_repeated_use() {
    let report = check(
        r#"
use std.net.http as Http
fn twice(client: Client, first: Request, second: Request, options: RequestOptions) !{net, io.async} {
  let _ = Http.send(client, first, options)
  let _ = Http.send(client, second, options)
}
"#,
    );
    assert!(
        !codes(&report).contains(&"ownership.unique.use_after_move"),
        "{:?}",
        report.violations
    );
}

#[test]
fn http_operations_check_their_arguments_and_effects() {
    let accepted = check(
        r#"
use std.net.http as Http
fn build(method: HttpMethod, url: Url, body: bytes) -> Request {
  let request = Http.header(Http.request(method, url), "X-Id", "1")
  Http.body(Http.query(request, "q", "1"), body)
}
fn fetch(client: Client, url: Url, options: RequestOptions) -> Result<Response, HttpError> !{net, io.async} { Http.get(client, url, options) }
fn fetch_json(client: Client, url: Url, options: RequestOptions) -> Result<Json, HttpError> !{net, io.async} { Http.get_json(client, url, options) }
"#,
    );
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);

    let missing = check(
        r#"
use std.net.http as Http
fn bad(client: Client, url: Url) -> Result<Response, HttpError> !{net, io.async} { Http.get(client, url) }
"#,
    );
    assert!(
        codes(&missing).contains(&"type.mismatch"),
        "{:?}",
        missing.violations
    );
}

#[test]
fn request_and_socket_address_allow_readonly_input_record_construction() {
    let report = check(
        r#"
fn request(method: HttpMethod, url: Url, headers: Map<string, string>, body: bytes) -> Request {
  { method: method, url: url, headers: headers, body: body }
}
fn peer(address: IpAddress, port: uint) -> SocketAddress { { address: address, port: port } }
fn request_url(value: Request) -> Url { value.url }
fn peer_port(value: SocketAddress) -> uint { value.port }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn response_and_url_allow_field_projection_and_reject_raw_literals() {
    let projection = check(
        r#"
fn status(value: Response) -> int { value.status }
fn body(value: Response) -> bytes { value.body }
fn scheme(value: Url) -> string { value.scheme }
fn authority(value: Url) -> UrlAuthority { value.authority }
fn path(value: Url) -> string { value.path }
fn query(value: Url) -> Option<string> { value.query }
fn fragment(value: Url) -> Option<string> { value.fragment }
"#,
    );
    assert!(
        projection.violations.is_empty(),
        "{:?}",
        projection.violations
    );

    for source in [
        r#"fn bad(status: int, headers: Map<string, string>, body: bytes) -> Response { { status: status, headers: headers, body: body } }"#,
        r#"fn bad(scheme: string, authority: UrlAuthority, path: string, query: Option<string>, fragment: Option<string>) -> Url { { scheme: scheme, authority: authority, path: path, query: query, fragment: fragment } }"#,
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn net_response_and_url_records_reject_field_reassignment() {
    for source in [
        "fn bad(value: Request, body: bytes) !{write} { value.body =  body }",
        "fn bad(value: Response) !{write} { value.status =  200 }",
        "fn bad(value: SocketAddress, port: uint) !{write} { value.port =  port }",
        "fn bad(value: Url) !{write} { value.path =  \"/\" }",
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
fn shutdown_direction_accepts_only_three_canonical_constructors() {
    let report = check(
        r#"
fn read() -> ShutdownDirection { ShutdownDirection.Read }
fn write() -> ShutdownDirection { ShutdownDirection.Write }
fn both() -> ShutdownDirection { ShutdownDirection.Both }
fn bad() -> ShutdownDirection { 1 }
"#,
    );
    assert_eq!(codes(&report), ["type.mismatch"], "{:?}", report.violations);
}

#[test]
fn tcp_and_udp_handles_can_be_copied_and_reused() {
    for source in [
        "fn copy(value: TcpListener) -> TcpListener { let copied = value; value }",
        "fn copy(value: TcpStream) -> TcpStream { let copied = value; value }",
        "fn copy(value: UdpSocket) -> UdpSocket { let copied = value; value }",
    ] {
        let report = check(source);
        assert!(
            !codes(&report).contains(&"ownership.unique.use_after_move"),
            "{source}: {:?}",
            report.violations
        );
        assert!(
            report.violations.is_empty(),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn url_authority_and_error_allow_field_projection_and_reject_raw_literals() {
    let projection = check(
        r#"
fn authority_user_info(value: UrlAuthority) -> Option<string> { value.user_info }
fn authority_host(value: UrlAuthority) -> string { value.host }
fn authority_port(value: UrlAuthority) -> Option<int> { value.port }
fn error_kind(value: UrlError) -> UrlErrorKind { value.kind }
fn error_message(value: UrlError) -> string { value.message }
fn error_key(value: UrlError) -> string { value.diagnostic_key }
"#,
    );
    assert!(
        projection.violations.is_empty(),
        "{:?}",
        projection.violations
    );

    for source in [
        r#"fn bad(user_info: Option<string>, host: string, port: Option<int>) -> UrlAuthority { { user_info: user_info, host: host, port: port } }"#,
        r#"fn bad(kind: UrlErrorKind) -> UrlError { { kind: kind, message: "x", diagnostic_key: "net.url.x" } }"#,
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn url_parts_allows_construction_and_reads_of_seven_readonly_fields() {
    let report = check(
        r#"
fn parts(scheme: string, user_info: Option<string>, host: string, port: Option<int>, path: string, query: Option<string>, fragment: Option<string>) -> UrlParts {
  { scheme: scheme, user_info: user_info, host: host, port: port, path: path, query: query, fragment: fragment }
}
fn scheme(value: UrlParts) -> string { value.scheme }
fn user_info(value: UrlParts) -> Option<string> { value.user_info }
fn host(value: UrlParts) -> string { value.host }
fn port(value: UrlParts) -> Option<int> { value.port }
fn path(value: UrlParts) -> string { value.path }
fn query(value: UrlParts) -> Option<string> { value.query }
fn fragment(value: UrlParts) -> Option<string> { value.fragment }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn url_helper_records_reject_field_reassignment() {
    for source in [
        "fn bad(value: UrlAuthority) !{write} { value.host =  \"x\" }",
        "fn bad(value: UrlError) !{write} { value.message =  \"x\" }",
        "fn bad(value: UrlParts) !{write} { value.path =  \"/\" }",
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
fn url_error_kind_accepts_only_nine_canonical_constructors() {
    let valid = check(
        r#"
fn c0() -> UrlErrorKind { UrlErrorKind.InvalidScheme }
fn c1() -> UrlErrorKind { UrlErrorKind.InvalidHost }
fn c2() -> UrlErrorKind { UrlErrorKind.InvalidPort }
fn c3() -> UrlErrorKind { UrlErrorKind.InvalidPath }
fn c4() -> UrlErrorKind { UrlErrorKind.InvalidQuery }
fn c5() -> UrlErrorKind { UrlErrorKind.InvalidFragment }
fn c6() -> UrlErrorKind { UrlErrorKind.MissingAuthority }
fn c7() -> UrlErrorKind { UrlErrorKind.UnsupportedScheme }
fn c8() -> UrlErrorKind { UrlErrorKind.InvalidEncoding }
"#,
    );
    assert!(valid.violations.is_empty(), "{:?}", valid.violations);

    for source in [
        "fn bad() -> UrlErrorKind { 0 }",
        "fn bad() -> UrlErrorKind { UrlErrorKind.InvalidScheme(1) }",
    ] {
        let report = check(source);
        assert!(
            !report.violations.is_empty(),
            "{source}: constructor偽造を拒否する必要がある"
        );
    }
}
