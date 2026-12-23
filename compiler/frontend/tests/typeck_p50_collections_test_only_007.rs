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
fn collection_apis_in_slice_007_and_table_remove_accept_canonical_signatures() {
    let report = check(
        r#"
use std.collections.set as Set
use std.collections.table as Table

fn difference(left: Set<int>, right: Set<int>) -> Set<int> { Set.difference(left, right) }
fn empty() -> Set<int> { Set.empty() }
fn from_list(values: List<int>) -> Set<int> { Set.from_list(values) }
fn insert(set: Set<int>, value: int) -> Set<int> { Set.insert(set, value) }
fn is_empty(set: Set<int>) -> bool { Set.is_empty(set) }
fn len(set: Set<int>) -> int { Set.len(set) }
fn to_list(set: Set<int>) -> List<int> { Set.to_list(set) }
fn table_insert(table: &write Table<int, string>) -> Unit { Table.insert(table, 1, "one") }
fn table_remove(table: &write Table<int, string>) -> Option<string> { Table.remove(table, 1) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn set_difference_and_table_updates_check_their_type_relationships() {
    for source in [
        r#"
use std.collections.set as Set
fn bad(left: Set<int>, right: Set<string>) -> Set<int> { Set.difference(left, right) }
"#,
        r#"
use std.collections.table as Table
fn bad(table: &write Table<int, string>) -> Unit { Table.insert(table, "wrong", "one") }
"#,
        r#"
use std.collections.table as Table
fn bad(table: &write Table<int, string>) -> Option<string> { Table.remove(table, "wrong") }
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

#[test]
fn table_updates_and_snapshots_distinguish_read_and_mut() {
    let report = check(
        r#"
use std.collections.table as Table

fn create() -> Table<int, int> = Table.new_table()
fn change(table: &write Table<int, int>) -> Unit = Table.insert(table, 1, 2)
fn remove(table: &write Table<int, int>) -> Option<int> = Table.remove(table, 1)
fn snapshot(table: &Table<int, int>) -> Iter<(int, int)> = Table.iter(table)
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for (name, effect) in [
        ("create", "mem"),
        ("change", "write"),
        ("remove", "write"),
        ("snapshot", "read"),
    ] {
        let function = report
            .typed_module
            .functions
            .iter()
            .find(|item| item.name == name)
            .unwrap();
        assert!(
            function.effects.iter().any(|actual| actual == effect),
            "{name}: {:?}",
            function.effects
        );
    }
}
