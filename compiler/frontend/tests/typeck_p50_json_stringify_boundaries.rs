use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn succeeds(source: &str) -> bool {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default()).is_success()
}

#[test]
fn stringify_accepts_option_json_and_returns_str() {
    let source = r#"use std.encode.json as JsonCodec
fn stringify(value: Option<Json>) -> string { JsonCodec.stringify(value) }
fn none_text() -> string { JsonCodec.stringify(None) }
fn some_text(value: Json) -> string { JsonCodec.stringify(Some(value)) }
"#;
    assert!(succeeds(source));
}

#[test]
fn stringify_keeps_a_distinct_signature_from_json_constructors() {
    let source = r#"use std.encode.json as JsonCodec
fn bad(value: Json) -> Json { JsonCodec.stringify(Some(value)) }
"#;
    assert!(!succeeds(source));
}
