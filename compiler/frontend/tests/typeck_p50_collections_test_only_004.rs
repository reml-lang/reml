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
fn eight_collection_apis_in_slice_004_accept_canonical_signatures() {
    let report = check(
        r#"
use std.collections.list as List

fn empty() -> List<Int> { List.empty() }
fn filter(xs: List<Int>) -> List<Int> { List.filter(xs, |value| value > 0) }
fn find_index(xs: List<Int>) -> Option<Int> { List.find_index(xs, |value| value == 2) }
fn fold(xs: List<Int>) -> Int { List.fold(xs, 0, |state, value| state + value) }
fn for_each(xs: List<Int>) -> Unit { List.for_each(xs, |value| ()) }
fn get(xs: List<Int>) -> Option<Int> { List.get(xs, 1) }
fn head(xs: List<Int>) -> Option<Int> { List.head(xs) }
fn is_empty(xs: List<Int>) -> Bool { List.is_empty(xs) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn list_get_checks_index_type_and_fold_checks_state_type() {
    for source in [
        r#"
use std.collections.list as List
fn bad(xs: List<Int>) -> Option<Int> { List.get(xs, 1.5) }
"#,
        r#"
use std.collections.list as List
fn bad(xs: List<Int>) -> Int { List.fold(xs, 0, |state, value| "bad") }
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
