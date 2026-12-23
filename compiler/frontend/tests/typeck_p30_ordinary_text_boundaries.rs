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
fn ordinary_text_canonical_and_compatibility_functions_typecheck() {
    let report = check(
        r#"
use std.text as Text

fn canonical(text: string, separator: string) -> string {
  let _: Iter<char> = Text.unicode.chars(text)
  let _: bool = Text.is_empty(text)
  let _: Iter<string> = Text.split(text, separator)
  let _: string = Text.string.to_lowercase(text)
  let _: string = Text.string.to_uppercase(text)
  let _: List<char> = Text.string.chars(text)
  let _: bool = Text.string.is_empty(text)
  let _: List<string> = Text.string.split(text, separator)
  let _: string = Text.string.trim(text)
  Text.trim(text)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn ordinary_text_is_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn shallow(text: string, separator: string) {
  let _ = split(text, separator)
  let _ = trim(text)
  let _ = to_lowercase(text)
}
"#,
    );
    assert!(!report.violations.is_empty());
}
