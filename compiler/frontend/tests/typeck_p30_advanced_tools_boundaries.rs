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
fn tools_test_accepts_qualified_functions_and_typed_cases() {
    let report = check(
        r#"
use std.parse as Parse
use std.tools.test as Test

fn render(value: int) -> string {
  if value == 1 then "1" else "other"
}

fn main() -> Result<Unit, Diagnostic> {
  let _ = Test.assert_eq_case("integer", 1, 1)
  let table = Test.table_test([{ input: 1, expected: "1" }], render)
  let error = Test.error_expectation("parser.expected", None, None)
  let expectation = Test.expectation.error(error)
  let parser_case = Test.case("expected", "x", expectation)
  let parser_result = Test.test_parser(Parse.ok(1), [parser_case])
  match table with
    | Err(diagnostic) -> Err(diagnostic)
    | Ok(_) -> parser_result
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn advanced_tools_test_is_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn shallow() {
  let _ = assert_eq_case("case", 1, 1)
  let _ = table_test([{ input: 1, expected: "1" }], |_| "1")
  let _ = expectation.error(error_expectation("code", None, None))
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn table_test_rejects_cases_with_missing_fields() {
    let report = check(
        r#"
use std.tools.test as Test

fn invalid() {
  let _ = Test.table_test([{ input: 1 }], |_| "1")
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn test_parser_rejects_legacy_structural_cases() {
    let report = check(
        r#"
use std.parse as Parse
use std.tools.test as Test

fn invalid() {
  let cases = [{ name: "legacy", source: "x", expect: "anything" }]
  let _ = Test.test_parser(Parse.ok(1), cases)
}
"#,
    );
    assert!(!report.violations.is_empty());
}
