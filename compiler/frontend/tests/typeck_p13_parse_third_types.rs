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
fn result_value(value: ParseResult<Int>) -> Option<Int> { value.value }
fn result_span(value: ParseResult<Int>) -> Option<Span> { value.span }
fn result_diagnostics(value: ParseResult<Int>) -> List<Diagnostic> { value.diagnostics }
fn result_recovered(value: ParseResult<Int>) -> Bool { value.recovered }
fn result_legacy_error(value: ParseResult<Int>) -> Option<ParseError> { value.legacy_error }
fn partial_result(value: ParseResultWithRest<Int>) -> ParseResult<Int> { value.result }
fn partial_rest(value: ParseResultWithRest<Int>) -> Option<Input> { value.rest }
fn profile_hits(value: ParserProfile) -> Int { value.packrat_hits }
fn profile_misses(value: ParserProfile) -> Int { value.packrat_misses }
fn profile_backtracks(value: ParserProfile) -> Int { value.backtracks }
fn profile_recoveries(value: ParserProfile) -> Int { value.recoveries }
fn profile_guards(value: ParserProfile) -> Int { value.left_recursion_guard_hits }
fn profile_entries(value: ParserProfile) -> Int { value.memo_entries }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn operation_generated_records_reject_raw_literal_construction() {
    for source in [
        "fn bad(value: Option<Int>, span: Option<Span>, diagnostics: List<Diagnostic>, legacy: Option<ParseError>) -> ParseResult<Int> { { value = value, span = span, diagnostics = diagnostics, recovered = false, legacy_error = legacy } }",
        "fn bad(result: ParseResult<Int>, rest: Option<Input>) -> ParseResultWithRest<Int> { { result = result, rest = rest } }",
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
        "fn bad(value: ParseResult<Int>) !{mut} { value.recovered =  false }",
        "fn bad(value: ParseResultWithRest<Int>) !{mut} { value.rest =  None }",
        "fn bad(value: ParserProfile) !{mut} { value.packrat_hits =  0 }",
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
        "fn bad() -> Parser<Int> { 0 }",
        "fn bad() -> ParserId { 0 }",
        "fn bad() -> OpBuilder { {} }",
        "fn bad() -> ParseError { {} }",
        "fn bad() -> Parser<Int> { {} }",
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
fn parser(value: Parser<Int>) -> Parser<Int> { value }
fn result(value: ParseResult<Str>) -> ParseResult<Str> { value }
fn partial(value: ParseResultWithRest<Int>) -> ParseResultWithRest<Int> { value }
"#,
    );
    assert!(valid.violations.is_empty(), "{:?}", valid.violations);

    for source in [
        "fn bad(value: Parser) -> Parser { value }",
        "fn bad(value: Parser<Int, Str>) -> Parser<Int, Str> { value }",
        "fn bad(value: ParseResult) -> ParseResult { value }",
        "fn bad(value: ParseResult<Int, Str>) -> ParseResult<Int, Str> { value }",
        "fn bad(value: ParseResultWithRest) -> ParseResultWithRest { value }",
        "fn bad(value: ParseResultWithRest<Int, Str>) -> ParseResultWithRest<Int, Str> { value }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn parser_identity_diagnostic_and_builder_values_can_be_copied() {
    let report = check(
        r#"
fn parser(value: Parser<Int>) -> Parser<Int> { let copy = value; value }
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
fn main() -> Int {
  let base = Parse.op.OpBuilder.new()
  let configured = configure(base)
  let parser: Parser<Int> = configured.build(Parse.ok(1))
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
fn main() -> Int {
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
fn main() -> Int {
  let raw: Int = Parse.space().space_id()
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
