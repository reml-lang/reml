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
fn eight_list_apis_accept_canonical_signatures() {
    let report = check(
        r#"
use std.collections.list as List

fn map(xs: List<int>) -> List<string> { List.map(xs, |value| "item") }
fn pop_back(xs: List<int>) -> Option<(List<int>, int)> { List.pop_back(xs) }
fn pop_front(xs: List<int>) -> Option<(int, List<int>)> { List.pop_front(xs) }
fn push_back(xs: List<int>) -> List<int> { List.push_back(xs, 3) }
fn push_front(xs: List<int>) -> List<int> { List.push_front(xs, 0) }
fn range() -> List<int> { List.range(1, 4) }
fn reverse(xs: List<int>) -> List<int> { List.reverse(xs) }
fn singleton(value: string) -> List<string> { List.singleton(value) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn list_range_checks_bounds_and_list_map_checks_callback_return_type() {
    for source in [
        r#"
use std.collections.list as List
fn bad() -> List<int> { List.range(0, 1.5) }
"#,
        r#"
use std.collections.list as List
fn bad(xs: List<int>) -> List<int> { List.map(xs, |value| "item") }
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
