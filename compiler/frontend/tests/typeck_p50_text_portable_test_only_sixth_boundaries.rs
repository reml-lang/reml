use reml_api_ids::StdApiId;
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
fn eight_test_only_portable_text_values_have_exact_signatures() {
    let report = check(
        r#"
use std.text as Text
use std.text.pretty as Pretty
use std.text.regex as Regex
use std.text.string as String

type RegexHandle = { token: int }
type RegexRunMode = { token: int }
type RegexMatch = { token: int }

fn pretty(value: string) -> Doc { Pretty.text(value) }
fn regex(regex: RegexHandle, value: string, mode: RegexRunMode) -> RegexMatch { Regex.run(regex, value, mode) }
fn replace(value: string, pattern: TextPattern, replacement: string) -> Result<string, UnicodeError> { Text.replace(value, pattern, replacement) }
fn slice(value: string, range: Utf8ByteRange) -> Result<string, TextPositionError> { Text.slice_by_byte(value, range) }
fn suffix(value: string, start: uint) -> Result<string, TextPositionError> { Text.slice_from_byte(value, start) }
fn words(value: string) -> List<string> { Text.split_whitespace(value) }
fn starts(value: string) -> bool { Text.starts_with(value, "a") }
fn all(value: string, predicate: char -> bool) -> bool { String.all(value, predicate) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.pretty.text",
        "std.text.regex.run",
        "std.text.replace",
        "std.text.slice_by_byte",
        "std.text.slice_from_byte",
        "std.text.split_whitespace",
        "std.text.starts_with",
        "std.text.string.all",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| function.exprs.iter())
                .any(|expr| expr.std_api_id == Some(id)),
            "{path} に StdApiId が必要"
        );
    }
}

#[test]
fn sixth_test_only_portable_text_batch_rejects_invalid_input_types() {
    let report = check(
        r#"
use std.text as Text
use std.text.pretty as Pretty
use std.text.regex as Regex
use std.text.string as String
fn bad_pretty(value: int) { let _ = Pretty.text(value) }
fn bad_regex(regex: RegexHandle, mode: RegexRunMode) { let _ = Regex.run(regex, 1, mode) }
fn bad_replace(value: string, pattern: TextPattern) { let _ = Text.replace(value, pattern, 1) }
fn bad_slice(value: string, range: GraphemeRange) { let _ = Text.slice_by_byte(value, range) }
fn bad_words(value: int) { let _ = Text.split_whitespace(value) }
fn bad_all(value: string) { let _ = String.all(value, 1) }
"#,
    );
    assert!(!report.is_success());
}
