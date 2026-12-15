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
fn eight_list_and_map_apis_accept_canonical_signatures() {
    let report = check(
        r#"
use std.collections.list as List
use std.collections.map as Map

fn len(xs: List<Int>) -> Int { List.len(xs) }
fn remove(xs: List<Int>, index: Int) -> Result<(Int, List<Int>), BoundsError> { List.remove(xs, index) }
fn slice(xs: List<Int>, range: Range<Int>) -> Result<List<Int>, BoundsError> { List.slice(xs, range) }
fn to_iter(xs: List<Int>) -> Iter<Int> { List.to_iter(xs) }
fn keys(xs: Map<Int, String>) -> Iter<Int> { Map.keys(xs) }
fn merge(left: Map<Int, String>, right: Map<Int, String>) -> Map<Int, String> {
  Map.merge(left, right, |base, delta| base)
}
fn remove_key(xs: Map<Int, String>) -> (Option<String>, Map<Int, String>) { Map.remove(xs, 1) }
fn values(xs: Map<Int, String>) -> Iter<String> { Map.values(xs) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn list_and_map_apis_reject_legacy_usize_and_wrong_map_return_types() {
    for source in [
        r#"
use std.collections.list as List
fn bad(xs: List<Int>) -> Option<(Int, List<Int>)> { List.remove(xs, 0) }
"#,
        r#"
use std.collections.map as Map
fn bad(xs: Map<Int, String>) -> List<Int> { Map.keys(xs) }
"#,
        r#"
use std.collections.map as Map
fn bad(left: Map<Int, String>, right: Map<Int, String>) -> Map<Int, String> {
  Map.merge(left, right, |key, base, delta| base)
}
"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "{source}");
    }
}
