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
fn seven_test_only_portable_text_values_have_exact_signatures() {
    let report = check(
        r#"
use std.text.unicode as Unicode
use std.text.unicode.grapheme as Grapheme

fn bytes(left: string, right: string) -> bool { Unicode.eq_bytes(left, right) }
fn scalars(left: string, right: string) -> bool { Unicode.eq_codepoint(left, right) }
fn width(value: string) -> int { Grapheme.display_width(value) }
fn clusters(value: string) -> GraphemeSeq { Grapheme.graphemes(value) }
fn normalized(value: string) -> Result<string, UnicodeError> { Unicode.normalize(value, NormalizationForm.Nfc) }
fn identifier(value: string) -> Result<string, UnicodeError> { Unicode.prepare_identifier(value) }
fn folded(value: string) -> Result<string, UnicodeError> { Unicode.to_casefold(value) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.unicode.eq_bytes",
        "std.text.unicode.eq_codepoint",
        "std.text.unicode.grapheme.display_width",
        "std.text.unicode.grapheme.graphemes",
        "std.text.unicode.normalize",
        "std.text.unicode.prepare_identifier",
        "std.text.unicode.to_casefold",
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
fn eighth_test_only_portable_text_batch_rejects_invalid_input_types() {
    let report = check(
        r#"
use std.text.unicode as Unicode
use std.text.unicode.grapheme as Grapheme
fn bad_eq(value: string) { let _ = Unicode.eq_bytes(value, 1) }
fn bad_width(value: int) { let _ = Grapheme.display_width(value) }
fn bad_graphemes(value: bool) { let _ = Grapheme.graphemes(value) }
fn bad_normalize(value: string) { let _ = Unicode.normalize(value, 1) }
fn bad_identifier(value: int) { let _ = Unicode.prepare_identifier(value) }
"#,
    );
    assert!(!report.is_success());
}
