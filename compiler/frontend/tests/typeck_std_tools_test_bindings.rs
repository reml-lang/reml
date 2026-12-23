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
fn std_tools_test_authoring_typed_expectation_anchor_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/authoring-test-source-projection-smoke.reml",
    )
    .expect("authoring test anchor should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "typed expectation anchorで違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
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
fn std_tools_test_practical_snapshot_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_tools_test/snapshot/basic_ok.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_assert_snapshot_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-assert-snapshot-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test assert_snapshot runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_assert_snapshot_bind_only_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-assert-snapshot-bind-only-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test assert_snapshot bind-only runtime smoke で違反が出ないこと: {:?}",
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
fn std_tools_test_practical_table_sample_is_typechecked() {
    let source = fs::read_to_string("../../tests/examples/practical/std_tools_test/table/basic_ok.reml")
        .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test table representative で違反が出ないこと: {:?}",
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
fn std_tools_test_runtime_smoke_table_test_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-table-test-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test table_test runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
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
  let outcome = Test.fuzz_bytes(config, |_| Ok(()))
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
fn std_tools_test_practical_fuzz_sample_is_typechecked() {
    let source = fs::read_to_string("../../tests/examples/practical/std_tools_test/fuzz/basic_ok.reml")
        .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test fuzz representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_fuzz_bytes_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-fuzz-bytes-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test fuzz_bytes runtime smoke で違反が出ないこと: {:?}",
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

#[test]
fn std_tools_test_practical_dsl_error_sample_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/practical/std_tools_test/dsl/error_expectation_basic.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test dsl representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_test_parser_error_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-test-parser-error-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test test_parser error runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_test_parser_ast_any_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-test-parser-ast-any-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test test_parser ast-any runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_test_parser_ast_exact_int_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-test-parser-ast-exact-int-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test test_parser ast-exact-int runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_test_parser_ast_pattern_int_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-test-parser-ast-pattern-int-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test test_parser ast-pattern-int runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_test_parser_ast_list_pattern_int_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-test-parser-ast-list-pattern-int-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test test_parser ast-list-pattern-int runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_test_parser_ast_record_tag_only_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-test-parser-ast-record-tag-only-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test test_parser ast-record-tag-only runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_test_parser_ast_record_items_list_pattern_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-test-parser-ast-record-items-list-pattern-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test test_parser ast-record-items-list-pattern runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_runtime_smoke_test_parser_ast_record_tag_items_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-test-test-parser-ast-record-tag-items-smoke.reml",
    )
    .expect("runtime smoke file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test test_parser ast-record-tag-items runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_practical_dsl_ast_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_tools_test/dsl/ast_matcher_basic.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test dsl ast representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_test_practical_dsl_golden_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_tools_test/dsl/golden_case_basic.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.test dsl golden representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
