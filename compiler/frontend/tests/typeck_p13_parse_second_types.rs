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
fn input_position_is_a_user_constructible_read_only_record() {
    let report = check(
        r#"
fn position(byte: Int, line: Int, column: Int) -> InputPosition {
  { byte = byte, line = line, column = column }
}
fn byte(value: InputPosition) -> Int { value.byte }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let mutation = check("fn bad(value: InputPosition) !{mut} { value.line =  0 }");
    assert!(
        codes(&mutation).contains(&"language.record.immutable_assignment"),
        "{:?}",
        mutation.violations
    );
}

#[test]
fn located_allows_field_access_but_rejects_raw_literal_construction() {
    let projection = check(
        r#"
fn value(item: Located<Str>) -> Str { item.value }
fn span(item: Located<Str>) -> Span { item.span }
fn synthetic(item: Located<Str>) -> Bool { item.synthetic }
"#,
    );
    assert!(
        projection.violations.is_empty(),
        "{:?}",
        projection.violations
    );

    let forged = check(
        "fn bad(value: Str, span: Span) -> Located<Str> { { value = value, span = span, synthetic = false } }",
    );
    assert!(
        codes(&forged).contains(&"type.mismatch"),
        "{:?}",
        forged.violations
    );
}

#[test]
fn lex_diagnostic_allows_field_access_but_rejects_raw_literal_construction() {
    let projection = check(
        r#"
fn code(value: LexDiagnostic) -> Str { value.code }
fn message(value: LexDiagnostic) -> Str { value.message }
"#,
    );
    assert!(
        projection.violations.is_empty(),
        "{:?}",
        projection.violations
    );

    let forged = check(
        "fn bad(code: Str, message: Str) -> LexDiagnostic { { code = code, message = message } }",
    );
    assert!(
        codes(&forged).contains(&"type.mismatch"),
        "{:?}",
        forged.violations
    );
}

#[test]
fn parse_second_opaque_types_reject_raw_values_and_record_literals() {
    for source in [
        "fn bad() -> IdentifierProfile { 0 }",
        "fn bad() -> Input { 0 }",
        "fn bad() -> LexProfile { 0 }",
        "fn bad() -> LexerOutput { 0 }",
        "fn bad() -> LexerSpec { 0 }",
        "fn bad() -> Input { {} }",
        "fn bad() -> LexerSpec { {} }",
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
fn located_requires_one_type_argument() {
    let valid = check("fn keep(value: Located<Int>) -> Located<Int> { value }");
    assert!(valid.violations.is_empty(), "{:?}", valid.violations);

    for source in [
        "fn bad(value: Located) -> Located { value }",
        "fn bad(value: Located<Int, Str>) -> Located<Int, Str> { value }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn identifier_profile_factories_return_the_same_sealed_type() {
    let report = check(
        r#"
use std.parse as Parse
fn keep(value: IdentifierProfile) -> IdentifierProfile { value }
fn main() -> Int {
  let _ = keep(Parse.identifier_profile.unicode())
  let _ = keep(Parse.identifier_profile.ascii_compat())
  0
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn shared_opaque_values_can_be_copied_between_bindings() {
    let report = check(
        r#"
fn lex(value: LexProfile) -> LexProfile { let copy = value; value }
fn output(value: LexerOutput) -> LexerOutput { let copy = value; value }
fn lexer_definition(value: LexerSpec) -> LexerSpec { let copy = value; value }
fn input(value: Input) -> Input { let copy = value; value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
