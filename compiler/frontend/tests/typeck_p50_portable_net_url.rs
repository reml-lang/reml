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
fn two_portable_url_apis_accept_complete_signatures() {
    let report = check(
        r#"
fn parse_url(text: string) -> Result<Url, UrlError> {
  std.net.url.parse(text)
}
fn build_url(parts: UrlParts) -> Result<Url, UrlError> {
  std.net.url.build(parts)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn portable_url_apis_reject_wrong_argument_types_and_arity() {
    for source in [
        "fn bad(value: int) -> Result<Url, UrlError> { std.net.url.parse(value) }",
        "fn bad() -> Result<Url, UrlError> { std.net.url.parse() }",
        "fn bad(value: string) -> Result<Url, UrlError> { std.net.url.build(value) }",
        "fn bad(parts: UrlParts) -> string { std.net.url.build(parts) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}

#[test]
fn portable_url_apis_borrow_owned_inputs() {
    let report = check(
        r#"
fn parse_twice(text: string) -> Result<Url, UrlError> {
  let _ = std.net.url.parse(text)
  std.net.url.parse(text)
}
fn build_twice(parts: UrlParts) -> Result<Url, UrlError> {
  let _ = std.net.url.build(parts)
  std.net.url.build(parts)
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
