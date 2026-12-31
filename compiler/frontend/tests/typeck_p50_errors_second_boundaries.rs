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
use base.builtin.option as ErrorOption
use base.builtin.result as ErrorResult

fn none_value() -> Option<string> { ErrorOption.none() }
fn some_value(value: string) -> Option<string> { ErrorOption.some(value) }
fn mapped(value: Option<string>) -> Option<string> { ErrorOption.map(value, item => item) }
fn required(value: Option<string>) -> Result<string, string> {
  ErrorOption.ok_or(value, () => "missing")
}
fn failed(message: string) -> Result<int, string> { ErrorResult.err(message) }
fn chained(value: Result<string, string>) -> Result<string, string> {
  ErrorResult.and_then(value, item => ErrorOption.ok_or(ErrorOption.some(item), () => "missing"))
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
use base.builtin.option as ErrorOption

fn invalid(value: Option<string>) -> Result<string, string> {
  ErrorOption.ok_or(value, "eager")
}
"#;
    assert!(!succeeds(source));
}
