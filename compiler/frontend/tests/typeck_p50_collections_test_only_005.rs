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

fn sort_by(xs: List<Int>) -> List<Int> { List.sort_by(xs, |value| value) }
fn zip(xs: List<Int>, ys: List<Str>) -> List<(Int, Str)> { List.zip(xs, ys) }
fn contains_key(map: Map<Int, Str>) -> Bool { Map.contains_key(map, 1) }
fn empty() -> Map<Int, Str> { Map.empty() }
fn from_list(xs: List<(Int, Str)>) -> Map<Int, Str> { Map.from_list(xs) }
fn from_pairs(xs: List<(Int, Str)>) -> Result<Map<Int, Str>, CollectError> { Map.from_pairs(xs) }
fn get(map: Map<Int, Str>) -> Option<Str> { Map.get(map, 1) }
fn insert(map: Map<Int, Str>) -> Map<Int, Str> { Map.insert(map, 1, "one") }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn map_checks_key_type_and_from_pairs_checks_input_shape() {
    for source in [
        r#"
use std.collections.map as Map
fn bad(map: Map<Int, Str>) -> Option<Str> { Map.get(map, "wrong") }
"#,
        r#"
use std.collections.map as Map
fn bad(xs: List<Int>) -> Result<Map<Int, Str>, CollectError> { Map.from_pairs(xs) }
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
