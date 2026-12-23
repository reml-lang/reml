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

fn joined(parts: Iter<string>, separator: string) -> Result<string, UnicodeError> { Text.join(parts, separator) }
fn lines(text: string) -> Iter<string> { Text.lines(text) }
fn split(text: string, separator: string) -> Iter<string> { Text.split(text, separator) }
fn split_once(text: string, separator: string) -> Option<(string, string)> { Text.split_once(text, separator) }
fn trim(text: string) -> string { Text.trim(text) }
fn chars(text: string) -> Iter<char> { Unicode.chars(text) }
fn graphemes(text: string) -> Iter<string> { Unicode.graphemes(text) }
fn decode(bytes: bytes) -> Result<string, UnicodeError> { Utf8.decode(bytes) }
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
fn bad_join(parts: string) { let _ = Text.join(parts, ",") }
fn bad_split(text: string) { let _ = Text.split(text, 1) }
fn bad_decode(text: string) { let _ = Utf8.decode(text) }
"#,
    );
    assert!(!report.is_success());
}
