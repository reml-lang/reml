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
fn six_collection_apis_in_slice_008_accept_canonical_signatures() {
    let report = check(
        r#"
use std.collections.table as Table
use std.collections.buffer as Work

fn load_csv(path: Path) -> Result<Table<string, string>, Diagnostic> { Table.load_csv(path) }
fn new_table() -> Table<int, string> { Table.new_table() }
fn freeze(table: Table<int, string>) -> Map<int, string> { Table.freeze(table) }
fn collect_from(iter: Iter<int>) -> Result<Buffer<int>, CollectError> { Work.from_iter(iter) }
fn new_buffer() -> Buffer<int> { Buffer([]) }
fn push(buffer: &write Buffer<int>) -> Unit { Work.push(buffer, 1) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn table_freeze_and_buffer_from_iter_check_their_type_relationships() {
    for source in [
        r#"
use std.collections.table as Table
fn bad(table: Table<int, string>) -> Map<string, string> { Table.freeze(table) }
"#,
        r#"
use std.collections.buffer as Work
fn bad(iter: Iter<string>) -> Result<Buffer<int>, CollectError> { Work.from_iter(iter) }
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
