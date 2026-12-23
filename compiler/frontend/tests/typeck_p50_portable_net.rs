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
fn first_portable_net_batch_accepts_complete_signatures() {
    let report = check(
        r#"
use std.net.url as Url
use std.net.socket.udp as Udp

fn render(url: Url) -> string { Url.to_text(url) }
fn close(socket: UdpSocket) -> Result<(), NetError> !{net} { Udp.close(socket) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn first_portable_net_batch_rejects_wrong_argument_and_result_types() {
    for source in [
        "fn bad(value: string) -> string { std.net.url.to_text(value) }",
        "fn bad(value: Url) -> int { std.net.url.to_text(value) }",
        "fn bad(value: Url) -> Result<(), NetError> !{net} { std.net.socket.udp.close(value) }",
        "fn bad(value: UdpSocket) -> string !{net} { std.net.socket.udp.close(value) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}

#[test]
fn first_portable_net_batch_borrows_owned_inputs() {
    let report = check(
        r#"
fn render_twice(value: Url) -> string {
  let _ = std.net.url.to_text(value)
  std.net.url.to_text(value)
}
fn close_twice(value: UdpSocket) -> Result<(), NetError> !{net} {
  let _ = std.net.socket.udp.close(value)
  std.net.socket.udp.close(value)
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
