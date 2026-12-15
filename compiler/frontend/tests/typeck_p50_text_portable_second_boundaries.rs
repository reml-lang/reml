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
fn eight_portable_text_values_have_exact_signatures_and_std_api_ids() {
    let report = check(
        r#"
use std.text as Text
use std.text.unicode as Unicode
use std.text.utf8 as Utf8

fn joined(parts: Iter<Str>, separator: Str) -> Result<Str, UnicodeError> { Text.join(parts, separator) }
fn lines(text: Str) -> Iter<Str> { Text.lines(text) }
fn split(text: Str, separator: Str) -> Iter<Str> { Text.split(text, separator) }
fn split_once(text: Str, separator: Str) -> Option<(Str, Str)> { Text.split_once(text, separator) }
fn trim(text: Str) -> Str { Text.trim(text) }
fn chars(text: Str) -> Iter<Char> { Unicode.chars(text) }
fn graphemes(text: Str) -> Iter<Str> { Unicode.graphemes(text) }
fn decode(bytes: Bytes) -> Result<Str, UnicodeError> { Utf8.decode(bytes) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.join",
        "std.text.lines",
        "std.text.split",
        "std.text.split_once",
        "std.text.trim",
        "std.text.unicode.chars",
        "std.text.unicode.graphemes",
        "std.text.utf8.decode",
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
fn second_portable_text_batch_rejects_invalid_input_types() {
    let report = check(
        r#"
use std.text as Text
use std.text.utf8 as Utf8
fn bad_join(parts: Str) { let _ = Text.join(parts, ",") }
fn bad_split(text: Str) { let _ = Text.split(text, 1) }
fn bad_decode(text: Str) { let _ = Utf8.decode(text) }
"#,
    );
    assert!(!report.is_success());
}
