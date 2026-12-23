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

fn codes(report: &TypecheckReport) -> Vec<&str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn parse_result_types_and_parser_profile_expose_fields() {
    let report = check(
        r#"
fn result_value(value: ParseResult<int>) -> Option<int> { value.value }
fn result_span(value: ParseResult<int>) -> Option<Span> { value.span }
fn result_diagnostics(value: ParseResult<int>) -> List<Diagnostic> { value.diagnostics }
fn result_recovered(value: ParseResult<int>) -> bool { value.recovered }
fn result_legacy_error(value: ParseResult<int>) -> Option<ParseError> { value.legacy_error }
fn partial_result(value: ParseResultWithRest<int>) -> ParseResult<int> { value.result }
fn partial_rest(value: ParseResultWithRest<int>) -> Option<Input> { value.rest }
fn profile_hits(value: ParserProfile) -> int { value.packrat_hits }
fn profile_misses(value: ParserProfile) -> int { value.packrat_misses }
fn profile_backtracks(value: ParserProfile) -> int { value.backtracks }
fn profile_recoveries(value: ParserProfile) -> int { value.recoveries }
fn profile_guards(value: ParserProfile) -> int { value.left_recursion_guard_hits }
fn profile_entries(value: ParserProfile) -> int { value.memo_entries }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn operation_generated_records_reject_raw_literal_construction() {
    for source in [
        "fn bad(value: Option<int>, span: Option<Span>, diagnostics: List<Diagnostic>, legacy: Option<ParseError>) -> ParseResult<int> { { value = value, span = span, diagnostics = diagnostics, recovered = false, legacy_error = legacy } }",
        "fn bad(result: ParseResult<int>, rest: Option<Input>) -> ParseResultWithRest<int> { { result = result, rest = rest } }",
        "fn bad() -> ParserProfile { { packrat_hits = 0, packrat_misses = 0, backtracks = 0, recoveries = 0, left_recursion_guard_hits = 0, memo_entries = 0 } }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn operation_generated_records_are_read_only() {
    for source in [
        "fn bad(value: ParseResult<int>) !{write} { value.recovered =  false }",
        "fn bad(value: ParseResultWithRest<int>) !{write} { value.rest =  None }",
        "fn bad(value: ParserProfile) !{write} { value.packrat_hits =  0 }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"language.record.immutable_assignment"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn parse_third_opaque_types_reject_raw_values_and_record_literals() {
    for source in [
        "fn bad() -> OpBuilder { 0 }",
        "fn bad() -> ParseError { 0 }",
        "fn bad() -> ParseFixIt { 0 }",
        "fn bad() -> Parser<int> { 0 }",
        "fn bad() -> ParserId { 0 }",
        "fn bad() -> OpBuilder { {} }",
        "fn bad() -> ParseError { {} }",
        "fn bad() -> Parser<int> { {} }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn parser_and_result_types_require_one_type_argument() {
    let valid = check(
        r#"
fn parser(value: Parser<int>) -> Parser<int> { value }
fn result(value: ParseResult<string>) -> ParseResult<string> { value }
fn partial(value: ParseResultWithRest<int>) -> ParseResultWithRest<int> { value }
"#,
    );
    assert!(valid.violations.is_empty(), "{:?}", valid.violations);

    for source in [
        "fn bad(value: Parser) -> Parser { value }",
        "fn bad(value: Parser<int, string>) -> Parser<int, string> { value }",
        "fn bad(value: ParseResult) -> ParseResult { value }",
        "fn bad(value: ParseResult<int, string>) -> ParseResult<int, string> { value }",
        "fn bad(value: ParseResultWithRest) -> ParseResultWithRest { value }",
        "fn bad(value: ParseResultWithRest<int, string>) -> ParseResultWithRest<int, string> { value }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn parser_identity_diagnostic_and_builder_values_can_be_copied() {
    let report = check(
        r#"
fn parser(value: Parser<int>) -> Parser<int> { let copy = value; value }
fn identity(value: ParserId) -> ParserId { let copy = value; value }
fn parse_error(value: ParseError) -> ParseError { let copy = value; value }
fn fixit(value: ParseFixIt) -> ParseFixIt { let copy = value; value }
fn builder(value: OpBuilder) -> OpBuilder { let copy = value; value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn op_builder_operations_return_new_builders_that_can_build_parsers() {
    let report = check(
        r#"
use std.parse as Parse
fn configure(builder: OpBuilder) -> OpBuilder {
  builder.level(10, :infix_left, ["+"])
}
fn main() -> int {
  let base = Parse.op.OpBuilder.new()
  let configured = configure(base)
  let parser: Parser<int> = configured.build(Parse.ok(1))
  0
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn space_id_returns_an_opaque_parser_id() {
    let report = check(
        r#"
use std.parse as Parse
fn main() -> int {
  let parser = Parse.space()
  let identity: ParserId = parser.space_id()
  let copied: ParserId = identity
  let _ = copied
  0
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let raw = check(
        r#"
use std.parse as Parse
fn main() -> int {
  let raw: int = Parse.space().space_id()
  raw
}
"#,
    );
    assert!(
        codes(&raw).contains(&"type.mismatch"),
        "{:?}",
        raw.violations
    );
}
