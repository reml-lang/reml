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

fn difference(left: Set<Int>, right: Set<Int>) -> Set<Int> { Set.difference(left, right) }
fn empty() -> Set<Int> { Set.empty() }
fn from_list(values: List<Int>) -> Set<Int> { Set.from_list(values) }
fn insert(set: Set<Int>, value: Int) -> Set<Int> { Set.insert(set, value) }
fn is_empty(set: Set<Int>) -> Bool { Set.is_empty(set) }
fn len(set: Set<Int>) -> Int { Set.len(set) }
fn to_list(set: Set<Int>) -> List<Int> { Set.to_list(set) }
fn table_insert(table: &mut Table<Int, Str>) -> Unit { Table.insert(table, 1, "one") }
fn table_remove(table: &mut Table<Int, Str>) -> Option<Str> { Table.remove(table, 1) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn set_difference_and_table_updates_check_their_type_relationships() {
    for source in [
        r#"
use std.collections.set as Set
fn bad(left: Set<Int>, right: Set<Str>) -> Set<Int> { Set.difference(left, right) }
"#,
        r#"
use std.collections.table as Table
fn bad(table: &mut Table<Int, Str>) -> Unit { Table.insert(table, "wrong", "one") }
"#,
        r#"
use std.collections.table as Table
fn bad(table: &mut Table<Int, Str>) -> Option<Str> { Table.remove(table, "wrong") }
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
fn change(table: &mut Table<int, int>) -> Unit = Table.insert(table, 1, 2)
fn remove(table: &mut Table<int, int>) -> Option<int> = Table.remove(table, 1)
fn snapshot(table: &Table<int, int>) -> Iter<(int, int)> = Table.iter(table)
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for (name, effect) in [
        ("create", "mem"),
        ("change", "mut"),
        ("remove", "mut"),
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
