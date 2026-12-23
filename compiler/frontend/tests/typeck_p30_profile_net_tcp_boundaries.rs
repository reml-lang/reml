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
fn profile_net_tcp_does_not_resolve_as_a_compiler_builtin() {
    let report = check(
        r#"
fn relocated() -> int {
  let _ = profile.net.tcp.connect(0)
  0
}
"#,
    );

    assert!(
        !report.violations.is_empty(),
        "runtime profile projectionなしにprofile.net.tcpをbuiltin解決してはならない"
    );
}

#[test]
fn std_net_tcp_preserves_eight_compatibility_functions() {
    let report = check(
        r#"
use std.net.socket.tcp as Tcp
use std.net.socket.tcp.listener as TcpListener

fn retained(url: Url, stream: TcpStream, listener: TcpListener, bytes: bytes) -> Unit {
  let _ = Tcp.connect(url)
  let _ = Tcp.listen(url)
  let _ = Tcp.accept(listener)
  let _ = Tcp.read(stream, 64)
  let _ = Tcp.write(stream, bytes)
  let _ = Tcp.shutdown(stream, ShutdownMode.Both)
  let _ = Tcp.close(stream)
  let _ = TcpListener.close(listener)
}
"#,
    );

    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
