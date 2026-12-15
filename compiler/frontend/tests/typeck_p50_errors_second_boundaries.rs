use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn succeeds(source: &str) -> bool {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default()).is_success()
}

#[test]
fn six_signatures_in_canonical_option_and_result_namespaces_typecheck() {
    let source = r#"
use std.errors.option as ErrorOption
use std.errors.result as ErrorResult

fn none_value() -> Option<Str> { ErrorOption.none() }
fn some_value(value: Str) -> Option<Str> { ErrorOption.some(value) }
fn mapped(value: Option<Str>) -> Option<Str> { ErrorOption.map(value, |item| item) }
fn required(value: Option<Str>) -> Result<Str, Str> {
  ErrorOption.ok_or(value, || "missing")
}
fn failed(message: Str) -> Result<Int, Str> { ErrorResult.err(message) }
fn chained(value: Result<Str, Str>) -> Result<Str, Str> {
  ErrorResult.and_then(value, |item| ErrorOption.ok_or(ErrorOption.some(item), || "missing"))
}
"#;
    assert!(succeeds(source));
}

#[test]
fn diagnostic_context_and_source_conversions_typecheck() {
    let source = r#"
use std.errors.diagnostic as Diag

fn contextual(value: Diagnostic, payload: Json) -> Diagnostic {
  Diag.with_context(value, "request_id", payload)
}

fn sourced(value: Diagnostic, span: Span) -> Diagnostic {
  Diag.with_source(value, span)
}
"#;
    assert!(succeeds(source));
}

#[test]
fn ok_or_requires_an_error_thunk() {
    let source = r#"
use std.errors.option as ErrorOption

fn invalid(value: Option<Str>) -> Result<Str, Str> {
  ErrorOption.ok_or(value, "eager")
}
"#;
    assert!(!succeeds(source));
}
