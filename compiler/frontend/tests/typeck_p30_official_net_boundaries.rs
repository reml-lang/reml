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
fn official_net_does_not_resolve_as_a_compiler_builtin() {
    let report = check(
        r#"
fn relocated(config: ClientConfig) -> Client {
  official.net.http.client(config)
}
"#,
    );

    assert!(
        !report.violations.is_empty(),
        "official package artifactなしにofficial.netをbuiltin解決してはならない"
    );
}

#[test]
fn std_net_http_preserves_boundary_compatibility() {
    let report = check(
        r#"
fn retained_client(config: ClientConfig) -> Client {
  std.net.http.client(config)
}

fn retained_request(client: Client, request: Request) -> Result<Response, HttpError> !{net} {
  std.net.http.request(client, request)
}
"#,
    );

    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
