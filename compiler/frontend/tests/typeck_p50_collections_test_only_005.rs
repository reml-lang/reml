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
fn eight_collection_apis_in_slice_005_accept_canonical_signatures() {
    let report = check(
        r#"
use std.collections.list as List
use std.collections.map as Map

fn sort_by(xs: List<int>) -> List<int> { List.sort_by(xs, |value| value) }
fn zip(xs: List<int>, ys: List<string>) -> List<(int, string)> { List.zip(xs, ys) }
fn contains_key(map: Map<int, string>) -> bool { Map.contains_key(map, 1) }
fn empty() -> Map<int, string> { Map.empty() }
fn from_list(xs: List<(int, string)>) -> Map<int, string> { Map.from_list(xs) }
fn from_pairs(xs: List<(int, string)>) -> Result<Map<int, string>, CollectError> { Map.from_pairs(xs) }
fn get(map: Map<int, string>) -> Option<string> { Map.get(map, 1) }
fn insert(map: Map<int, string>) -> Map<int, string> { Map.insert(map, 1, "one") }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn map_checks_key_type_and_from_pairs_checks_input_shape() {
    for source in [
        r#"
use std.collections.map as Map
fn bad(map: Map<int, string>) -> Option<string> { Map.get(map, "wrong") }
"#,
        r#"
use std.collections.map as Map
fn bad(xs: List<int>) -> Result<Map<int, string>, CollectError> { Map.from_pairs(xs) }
"#,
    ] {
        let report = check(source);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}
