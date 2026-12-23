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
fn from_error_accepts_the_standard_string_implementation() {
    let report = check(
        r#"
use std.errors.diagnostic as Diag

fn canonical(message: string) -> Diagnostic {
  Diag.from_error(message)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn from_str_alias_keeps_the_same_type_contract() {
    let report = check(
        r#"
use std.errors.diagnostic as Diag

fn compatibility(message: string) -> Diagnostic {
  Diag.from_str(message)
}
"#,
    );
    assert_eq!(
        report
            .violations
            .iter()
            .map(|entry| entry.code)
            .collect::<Vec<_>>(),
        ["api.deprecated_alias"]
    );
    assert!(
        report.violations[0]
            .message
            .contains("std.errors.diagnostic.from_error"),
        "{:?}",
        report.violations
    );
    assert!(report.can_publish_mir());
}

#[test]
fn from_error_rejects_types_without_into_diagnostic() {
    let report = check(
        r#"
use std.errors.diagnostic as Diag

fn invalid() -> Diagnostic {
  Diag.from_error(true)
}
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.obligation.missing"));
}

#[test]
fn from_error_accepts_user_defined_into_diagnostic() {
    let report = check(
        r#"
use std.errors.diagnostic as Diag

type LocalError = new Diagnostic

impl IntoDiagnostic<LocalError> for LocalError {
  fn into_diagnostic(LocalError(value): LocalError) -> Diagnostic = value
}

fn convert(error: LocalError) -> Diagnostic {
  Diag.from_error(error)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn no_shallow_errors_reexports_are_registered() {
    let report = check(
        r#"
use std.errors as Errors

fn invalid(message: string) -> Diagnostic {
  Errors.from_error(message)
}
"#,
    );
    assert!(!report.violations.is_empty());
}
