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
fn slot_map_and_set_use_canonical_signatures() {
    let report = check(
        r#"
use std.collections.map as Map
use std.collections.slot as SlotOps
use std.collections.set as Set

fn to_list(map: Map<int, string>) -> List<(int, string)> { Map.to_list(map) }
fn share(slot: Slot<int>) -> Slot<int> { SlotOps.share(slot) }
fn get(slot: &Slot<int>) -> int { slot.value }
fn new_slot(value: int) -> Slot<int> { Slot(value) }
fn set(slot: &write Slot<int>, value: int) -> Unit { slot.value = value }
fn contains(set: Set<int>, value: int) -> bool { Set.contains(set, value) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn slot_assignment_and_set_contains_check_element_types() {
    for source in [
        r#"
fn bad(slot: &write Slot<int>) -> Unit { slot.value = "wrong" }
"#,
        r#"
use std.collections.set as Set
fn bad(set: Set<int>) -> bool { Set.contains(set, "wrong") }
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
