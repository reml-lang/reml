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
use std.text.bytes as TextBytes
use std.text.char as TextChar

fn from_slice(text: Str) -> Bytes { std.text.utf8.encode(text) }
fn alphabetic(value: Char) -> Bool { TextChar.is_alphabetic(value) }
fn alphanumeric(value: Char) -> Bool { TextChar.is_alphanumeric(value) }
fn digit(value: Char) -> Bool { TextChar.is_digit(value) }
fn numeric(value: Char) -> Bool { TextChar.is_numeric(value) }
fn punctuation(value: Char) -> Bool { TextChar.is_punctuation(value) }
fn symbol(value: Char) -> Bool { TextChar.is_symbol(value) }
fn whitespace(value: Char) -> Bool { TextChar.is_whitespace(value) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.utf8.encode",
        "std.text.char.is_alphabetic",
        "std.text.char.is_alphanumeric",
        "std.text.char.is_digit",
        "std.text.char.is_numeric",
        "std.text.char.is_punctuation",
        "std.text.char.is_symbol",
        "std.text.char.is_whitespace",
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
fn second_test_only_portable_text_batch_rejects_invalid_input_types() {
    let report = check(
        r#"
use std.text.bytes as TextBytes
use std.text.char as TextChar
fn bad_slice(value: Int) { let _ = std.text.utf8.encode(value) }
fn bad_char(value: Str) { let _ = TextChar.is_symbol(value) }
"#,
    );
    assert!(!report.is_success());
}
