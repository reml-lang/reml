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
fn ordinary_collection_functions_accept_current_signatures() {
    let report = check(
        r#"
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map

fn as_list(xs: Iter<int>) -> Result<CollectOutcome<List<int>>, CollectError> {
  Iter.collect_list(xs)
}

fn as_buffer(xs: Iter<int>) -> Result<CollectOutcome<Buffer<int>>, CollectError> {
  Iter.collect_buffer(xs)
}

fn as_set(xs: Iter<int>) -> Result<CollectOutcome<Set<int>>, CollectError> {
  Iter.collect_set(xs)
}

fn as_map(xs: Iter<(int, string)>) -> Result<CollectOutcome<Map<int, string>>, CollectError> {
  Iter.collect_map(xs)
}

fn as_table(xs: Iter<(int, string)>) -> Result<CollectOutcome<Table<int, string>>, CollectError> {
  Iter.collect_table(xs)
}

fn list_iter(xs: List<int>) -> Iter<int> { List.iter(xs) }
fn list_length(xs: List<int>) -> int { List.length(xs) }
fn map_contains(xs: Map<int, string>, key: int) -> bool { Map.contains(xs, key) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn canonical_contains_key_functions_still_typecheck() {
    let report = check(
        r#"
use std.collections.map as Map

fn contains(xs: Map<int, string>, key: int) -> bool {
  Map.contains_key(xs, key)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn collection_targets_wired_in_p50_use_current_signatures() {
    let obsolete_collect_arity = r#"
use std.collections.iter as Iter
fn invalid(xs: Iter<int>) { let _ = Iter.collect(xs, 16) }
"#;
    assert!(!check(obsolete_collect_arity).violations.is_empty());

    for source in [
        r#"
use std.collections.list as List
fn invalid(xs: List<int>) { let _ = List.to_iter(xs) }
"#,
        r#"
use std.collections.list as List
fn invalid(xs: List<int>) { let _ = List.len(xs) }
"#,
    ] {
        let report = check(source);
        assert!(
            report.violations.is_empty(),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn collection_compatibility_functions_are_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn invalid(xs: Iter<int>, list: List<int>, map: Map<int, string>) {
  let _ = collect_list(xs)
  let _ = length(list)
  let _ = contains(map, 1)
}
"#,
    );
    assert!(!report.violations.is_empty());
}
