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
fn text_string_accepts_qualified_functions() {
    let report = check(
        r#"
use std.text as Text

fn canonical(text: string, index: int) -> string {
  let _: char = Text.string.char_at(text, index)
  let _: int = Text.string.char_len(text)
  Text.string.slice_from_scalar(text, index)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn advanced_text_string_is_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn shallow(text: string, index: int) {
  let _ = char_at(text, index)
  let _ = char_len(text)
  let _ = slice_from_scalar(text, index)
}
"#,
    );
    assert!(!report.violations.is_empty());
}
