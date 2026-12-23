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
fn json_string_accepts_its_canonical_name_and_signature() {
    let report = check(
        r#"
use std.encode.json as Json

fn construct(value: string) -> Json {
  Json.string(value)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn json_string_requires_a_string() {
    let report = check(
        r#"
use std.encode.json as Json

fn invalid() -> Json {
  Json.string(true)
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn no_shallow_encode_string_reexport_is_registered() {
    let report = check(
        r#"
use std.encode as Encode

fn invalid(value: string) -> Json {
  Encode.string(value)
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn six_json_value_constructors_accept_their_signatures() {
    let report = check(
        r#"
use std.encode.json as Json
use std.collections.map as Map

fn construct_all() -> Json {
  Json.object(Map.from_list([
    ("array", Json.array([Json.string("x")])),
    ("bool", Json.bool(true)),
    ("null", Json.null()),
    ("number", Json.number(42)),
  ]))
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn json_number_requires_numeric_input() {
    let report = check(
        r#"
use std.encode.json as Json

fn invalid() -> Json {
  Json.number("42")
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn json_array_requires_a_list_of_json_values() {
    let report = check(
        r#"
use std.encode.json as Json

fn invalid() -> Json {
  Json.array(["not-json"])
}
"#,
    );
    assert!(!report.violations.is_empty());
}
