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
fn four_set_and_buffer_apis_accept_canonical_signatures() {
    let report = check(
        r#"
use std.collections.set as Set
use std.collections.buffer as Work

fn intersection(left: Set<int>, right: Set<int>) -> Set<int> { Set.intersection(left, right) }
fn union(left: Set<int>, right: Set<int>) -> Set<int> { Set.union(left, right) }
fn pop(items: &write Buffer<int>) -> Option<int> !{mem, write, panic} { Work.pop(items) }
fn with_capacity(capacity: int) -> Result<Buffer<int>, CollectError> !{mem} {
  Work.with_capacity(capacity)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn buffer_apis_reject_wrong_result_and_error_types() {
    for source in [
        r#"
use std.collections.buffer as Work
fn bad(items: &write Buffer<int>) -> Buffer<int> { Work.pop(items) }
"#,
        r#"
use std.collections.buffer as Work
type AllocationError = { message: string }
fn bad(capacity: int) -> Result<Buffer<int>, AllocationError> {
  Work.with_capacity(capacity)
}
"#,
    ] {
        let report = check(source);
        assert!(
            report
                .violations
                .iter()
                .any(|item| item.code == "type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}
