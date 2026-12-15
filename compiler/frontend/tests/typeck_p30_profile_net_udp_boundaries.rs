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
fn profile_net_udp_does_not_resolve_as_a_compiler_builtin() {
    let report = check("fn relocated() -> Int { let _ = profile.net.udp.bind(0); 0 }");
    assert!(!report.violations.is_empty());
}

#[test]
fn std_net_udp_preserves_three_compatibility_functions() {
    let report = check(
        r#"
use std.net.socket.udp as Udp

fn retained(url: Url, socket: UdpSocket, bytes: Bytes, peer: SocketAddr) -> Unit {
  let _ = Udp.bind(url)
  let _ = Udp.send_to(socket, bytes, peer)
  let _ = Udp.recv_from(socket)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
