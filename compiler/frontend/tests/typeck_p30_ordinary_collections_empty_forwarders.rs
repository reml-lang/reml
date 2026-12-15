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
fn canonical_and_compatibility_empty_functions_share_a_signature() {
    let report = check(
        r#"
use std.collections.map as Map
use std.collections.set as Set

fn canonical_map<K, V>() -> Map<K, V> { Map.empty() }
fn compatibility_map<K, V>() -> Map<K, V> { Map.empty_map() }
fn canonical_set<T>() -> Set<T> { Set.empty() }
fn compatibility_set<T>() -> Set<T> { Set.empty_set() }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn collections_empty_is_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn invalid_map<K, V>() -> Map<K, V> { empty() }
fn invalid_set<T>() -> Set<T> { empty() }
"#,
    );
    assert!(!report.violations.is_empty());
}
