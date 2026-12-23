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
fn canonical_diagnostic_setters_and_alias_qualified_constructors_typecheck() {
    let source = r#"
use std.errors.diagnostic as Diag
use std.source.span as Span

fn build(span: Span) -> Diagnostic =
  Diag.builder("bad")
    .with_domain(Diag.DiagnosticDomain.Config)
    .with_severity(Diag.Severity.Warning)
    .with_span(span)
    .finish()
"#;
    assert!(succeeds(source));
}

#[test]
fn ensure_functions_require_lazy_error_thunks_and_generic_results() {
    let source = r#"
use std.errors as Errors

fn checked(condition: bool) -> Result<(), string> {
  Errors.ensure(condition, || "failed")
}

fn present(value: Option<int>) -> Result<int, string> {
  Errors.ensure_not_null(value, || "missing")
}
"#;
    assert!(succeeds(source));
}

#[test]
fn ensure_rejects_an_eager_error_value() {
    let source = r#"
use std.errors as Errors

fn invalid(condition: bool) -> Result<(), string> {
  Errors.ensure(condition, "eager")
}
"#;
    assert!(!succeeds(source));
}

#[test]
fn with_span_rejects_values_other_than_spans() {
    let source = r#"
use std.errors.diagnostic as Diag

fn invalid() -> Diagnostic {
  Diag.with_span(Diag.builder("bad"), "not-a-span").finish()
}
"#;
    assert!(!succeeds(source));
}
