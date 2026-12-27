use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};
use std::fs;

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "パーサでエラーが発生しました: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST を取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

#[test]
fn std_tools_test_snapshot_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.tools.test as Test

fn main() -> string {
  let outcome = Test.assert_snapshot("demo", "alpha")
  match outcome with
    | Ok(_) -> "snapshot:ok"
    | Err(_) -> "snapshot:error"
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.tools.test snapshot binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_table_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.tools.test as Test

fn render(value: string) -> string { value }

fn main() -> string {
  let cases: List<{ input: string, expected: string }> = [
    { input: "alpha", expected: "alpha" },
    { input: "beta", expected: "beta" },
  ]
  let outcome = Test.table_test(cases, render)
  match outcome with
    | Ok(_) -> "table:ok"
    | Err(_) -> "table:error"
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.tools.test table binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_table_rejects_retaining_a_unique_row_input() {
    let report = typecheck_source(
        r#"
use std.tools.test as Test

fn render(value: Box<int>) -> string = if Box.unbox(value) == 42 then "ok" else "error"

fn main() {
  let _ = Test.table_test([{ input: Box.of(42), expected: "ok" }], render)
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| { violation.code == "type.shareable.requires_owned_transfer" }),
        "{:?}",
        report.violations
    );
}

#[test]
fn std_tools_test_fuzz_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.tools.test as Test
use std.text as Text

fn main() -> string {
  let config = {
    seed: Text.utf8.encode("seed"),
    max_cases: 4,
    max_bytes: 8,
  }
  let outcome = Test.fuzz_bytes(config, _ => Ok(()))
  match outcome with
    | Ok(_) -> "fuzz:ok"
    | Err(_) -> "fuzz:error"
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.tools.test fuzz binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_parser_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.parse as Parse
use std.tools.test as Test

type Expr =
  | Int(int)

type AtSpec =
  | Offset(int)

type ErrorExpectation = {
  code: string,
  at: Option<AtSpec>,
  message: Option<string>,
}

type DslExpectation =
  | Error(ErrorExpectation)

type DslCase = {
  name: Option<string>,
  source: string,
  expect: DslExpectation,
}

fn parser() -> Parser<Expr> {
  Parse.ok(Int(1))
}

fn main() -> string {
  let at = match Test.at.offset(3) with
    | Ok(at) -> at
    | Err(_) -> return "dsl:error"
  let error = Test.error_expectation("parser.unexpected_eof", Some(at), None)
  let expectation = Test.expectation.error(error)
  let parser_case = Test.case("unexpected_eof", "1 +", expectation)
  let outcome = Test.test_parser(parser(), [parser_case])
  match outcome with
    | Ok(_) -> "dsl:ok"
    | Err(_) -> "dsl:error"
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.tools.test test_parser binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
