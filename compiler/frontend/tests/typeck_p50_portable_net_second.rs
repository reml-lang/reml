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

#[test]
fn portable_net_apis_accept_complete_signatures() {
    let report = check(
        r#"
use std.net.addr as Addr
use std.net.naming as Naming
use std.net.url as UrlApi

fn format(address: SocketAddress) -> Str { Addr.format_socket(address) }
fn parse_ip(text: Str) -> Result<IpAddress, AddressError> { Addr.parse_ip(text) }
fn parse_socket(text: Str) -> Result<SocketAddress, AddressError> { Addr.parse_socket(text) }
fn resolve(host: Str, service: Option<Str>, options: ResolveOptions) -> Result<List<SocketAddress>, ResolveError> !{net} {
  Naming.resolve(host, service, options)
}
fn resolve_async(host: Str, service: Option<Str>, options: ResolveOptions) -> Result<List<SocketAddress>, ResolveError> !{net, io.async} {
  Naming.resolve_async(host, service, options)
}
fn resolver_kind(error: ResolveError) -> Str { Naming.error_kind(error) }
fn reverse(address: IpAddress, deadline: Option<Deadline>) -> Result<Str, ResolveError> !{net} {
  Naming.reverse(address, deadline)
}
fn resolve_url(base: Url, reference: Str) -> Result<Url, UrlError> {
  UrlApi.resolve(base, reference)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn second_portable_net_batch_rejects_wrong_argument_types_and_arity() {
    for source in [
        "fn bad(value: Str) -> Str { std.net.addr.format_socket(value) }",
        "fn bad() -> Result<IpAddress, AddressError> { std.net.addr.parse_ip() }",
        "fn bad(value: Int) -> Result<SocketAddress, AddressError> { std.net.addr.parse_socket(value) }",
        "fn bad(host: Str, options: ResolveOptions) -> Result<List<SocketAddress>, ResolveError> !{net} { std.net.naming.resolve(host, options) }",
        "fn bad(host: Str, options: ResolveOptions) -> Result<List<SocketAddress>, ResolveError> !{net} { std.net.naming.resolve_async(host, None, options) }",
        "fn bad(error: ResolveError) -> Str { error.kind }",
        "fn bad(address: SocketAddress, deadline: Option<Deadline>) -> Result<Str, ResolveError> !{net} { std.net.naming.reverse(address, deadline) }",
        "fn bad(base: Url, reference: Int) -> Result<Url, UrlError> { std.net.url.resolve(base, reference) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}

#[test]
fn second_portable_net_batch_borrows_owned_inputs() {
    let report = check(
        r#"
fn format_twice(value: SocketAddress) -> Str {
  let _ = std.net.addr.format_socket(value)
  std.net.addr.format_socket(value)
}
fn url_twice(base: Url, reference: Str) -> Result<Url, UrlError> {
  let _ = std.net.url.resolve(base, reference)
  std.net.url.resolve(base, reference)
}
"#,
    );
    assert!(
        !report
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "{:?}",
        report.violations
    );
}
