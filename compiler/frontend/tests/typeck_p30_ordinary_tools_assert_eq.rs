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
fn assert_eq_compatibility_function_typechecks_with_an_owned_result() {
    let report = check(
        r#"
use std.tools.test as Test

fn equal() -> Result<Unit, Diagnostic> {
  Test.assert_eq([1, 2], [1, 2])
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn assert_eq_rejects_mismatched_argument_types() {
    let report = check(
        r#"
use std.tools.test as Test

fn invalid() {
  let _ = Test.assert_eq(1, "1")
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn portable_testing_assert_equal_typechecks() {
    let report = check(
        r#"
use std.testing as Testing

fn invalid() {
  let _ = Testing.assert_equal(1, 1)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn assert_eq_is_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn invalid() {
  let _ = assert_eq(1, 1)
}
"#,
    );
    assert!(!report.violations.is_empty());
}
