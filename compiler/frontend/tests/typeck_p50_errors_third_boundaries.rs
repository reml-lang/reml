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
fn six_signatures_in_the_canonical_result_namespace_typecheck() {
    let source = r#"
use std.errors.result as ErrorResult

fn succeeded(value: string) -> Result<string, int> { ErrorResult.ok(value) }
fn is_success(value: Result<string, int>) -> bool { ErrorResult.is_ok(value) }
fn is_failure(value: Result<string, int>) -> bool { ErrorResult.is_err(value) }
fn mapped(value: Result<string, int>) -> Result<string, int> {
  ErrorResult.map(value, |item| item)
}
fn mapped_error(value: Result<string, int>) -> Result<string, string> {
  ErrorResult.map_error(value, |error| "converted")
}
fn defaulted(value: Result<string, int>) -> string {
  ErrorResult.unwrap_or(value, "fallback")
}
"#;
    assert!(succeeds(source));
}

#[test]
fn map_error_requires_the_callback_to_return_the_target_error_type() {
    let source = r#"
use std.errors.result as ErrorResult

fn invalid(value: Result<string, int>) -> Result<string, string> {
  ErrorResult.map_error(value, |error| error + 1)
}
"#;
    assert!(!succeeds(source));
}

#[test]
fn prelude_preserves_the_map_err_compatibility_spelling() {
    let source = r#"
fn compatible(value: Result<string, int>) -> Result<string, string> {
  Result.map_err(value, |error| "converted")
}
"#;
    assert!(succeeds(source));
}
