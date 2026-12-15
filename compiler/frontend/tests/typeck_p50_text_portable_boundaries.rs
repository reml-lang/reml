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
use std.text.convert as Convert

fn contains(text: Str, needle: Str) -> Bool { Text.contains(text, needle) }
fn ends(text: Str, suffix: Str) -> Bool { Text.ends_with(text, suffix) }
fn bool_text(value: Bool) -> Str { Convert.format_bool(value) }
fn float_text(value: Float) -> Str { Convert.format_float(value) }
fn int_text(value: Int) -> Str { Convert.format_int(value) }
fn bool_value(text: Str) -> Result<Bool, ParseError> { Convert.parse_bool(text) }
fn float_value(text: Str) -> Result<Float, ParseError> { Convert.parse_float(text) }
fn finite_float_value(text: Str) -> Result<Float, ParseError> { Convert.parse_finite_float(text) }
fn int_value(text: Str) -> Result<Int, ParseError> { Convert.parse_int(text) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.contains",
        "std.text.ends_with",
        "std.text.convert.format_bool",
        "std.text.convert.format_float",
        "std.text.convert.format_int",
        "std.text.convert.parse_bool",
        "std.text.convert.parse_float",
        "std.text.convert.parse_finite_float",
        "std.text.convert.parse_int",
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
fn portable_text_conversion_rejects_invalid_types() {
    let report = check(
        r#"
use std.text as Text
use std.text.convert as Convert
fn bad_contains(value: Int) { let _ = Text.contains(value, "1") }
fn bad_format(value: Str) { let _ = Convert.format_int(value) }
fn bad_parse(value: Int) { let _ = Convert.parse_float(value) }
"#,
    );
    assert!(!report.is_success());
}
