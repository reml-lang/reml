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

fn len(xs: List<int>) -> int { List.len(xs) }
fn remove(xs: List<int>, index: int) -> Result<(int, List<int>), BoundsError> { List.remove(xs, index) }
fn slice(xs: List<int>, range: Range<int>) -> Result<List<int>, BoundsError> { List.slice(xs, range) }
fn to_iter(xs: List<int>) -> Iter<int> { List.to_iter(xs) }
fn keys(xs: Map<int, string>) -> Iter<int> { Map.keys(xs) }
fn merge(left: Map<int, string>, right: Map<int, string>) -> Map<int, string> {
  Map.merge(left, right, (base, delta) => base)
}
fn remove_key(xs: Map<int, string>) -> (Option<string>, Map<int, string>) { Map.remove(xs, 1) }
fn values(xs: Map<int, string>) -> Iter<string> { Map.values(xs) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn list_and_map_apis_reject_legacy_usize_and_wrong_map_return_types() {
    for source in [
        r#"
use std.collections.list as List
fn bad(xs: List<int>) -> Option<(int, List<int>)> { List.remove(xs, 0) }
"#,
        r#"
use std.collections.map as Map
fn bad(xs: Map<int, string>) -> List<int> { Map.keys(xs) }
"#,
        r#"
use std.collections.map as Map
fn bad(left: Map<int, string>, right: Map<int, string>) -> Map<int, string> {
  Map.merge(left, right, (key, base, delta) => base)
}
"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "{source}");
    }
}
