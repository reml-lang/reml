use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "パーサでエラーが発生しました: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST を取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

#[test]
fn concrete_list_binding_rejects_element_type_drift() {
    let report = typecheck_source(
        r#"
use std.collections.list as List

fn main() -> int {
  let numbers = List.push_back(List.empty(), 1)
  let _mixed = List.push_back(numbers, "two")
  0
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "具体化済みListの要素型ドリフトを拒否すること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn concrete_map_binding_rejects_key_type_drift() {
    let report = typecheck_source(
        r#"
use std.collections.map as Map

fn main() -> int {
  let first = Map.insert(Map.empty_map(), "chapter", 6)
  let _second = Map.insert(first, 7, 8)
  0
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "具体化済みMapのkey型ドリフトを拒否すること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn collection_keys_require_stable_value_comparison() {
    let report = typecheck_source(
        r#"
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map
use std.collections.set as Set
use std.collections.table as Table

type Key = { text: string, ordinal: Option<int> }

fn lookup<K>(map: Map<K, int>, key: K) -> Option<int> where K: CollectionKey =
  Map.get(map, key)

fn allowed() -> Option<int> {
  let key: Key = { text: "label", ordinal: Some(2) }
  lookup(Map.insert(Map.empty(), key, 42), key)
}

fn reject_identity() -> Unit {
  let table: Table<Slot<int>, int> = Table.new_table()
  Table.insert(table, Slot(1), 42)
}

fn reject_immutable_without_comparison() -> Set<List<int>> =
  Set.insert(Set.empty(), List.singleton(1))

fn reject_affine_payload() -> Map<Option<Slot<int>>, int> =
  Map.insert(Map.empty(), Some(Slot(1)), 42)

fn reject_collected_keys(keys: List<List<int>>) -> Result<CollectOutcome<Set<List<int>>>, CollectError> =
  Iter.collect_set(List.iter(keys))

fn reject_general<K>(map: Map<K, int>, key: K) -> Option<int> =
  Map.get(map, key)
"#,
    );
    let key_diagnostics = report
        .violations
        .iter()
        .filter(|violation| violation.code == "type.collection_key.unstable")
        .collect::<Vec<_>>();
    assert_eq!(key_diagnostics.len(), 5, "{:?}", report.violations);
    assert_eq!(
        report.violations.len(),
        key_diagnostics.len(),
        "{:?}",
        report.violations
    );
}

#[test]
fn buffer_push_requires_the_buffer_element_type() {
    let report = typecheck_source(
        r#"
use std.collections.buffer as Work

fn wrong() -> Unit {
  let values: Buffer<int> = Buffer([])
  Work.push(values, "not-an-int")
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "Buffer<T> の要素型と異なる値を拒否すること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn vec_cannot_be_constructed_from_a_record_literal() {
    let report = typecheck_source(
        r#"
fn forged() -> Vec<int> {
  { items = [] }
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "opaque Vecをrecord literalで構築できないこと"
    );
}

#[test]
fn std_collections_list_canonical_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.iter as Iter
use std.collections.list as List

fn build(xs: List<int>) -> List<int> {
  let ys = List.singleton(1)
  let _ = List.is_empty(xs)
  let _ = List.length(xs)
  let _ = List.head(xs)
  let _ = List.get(xs, 0)
  let _ = List.pop_back(xs)
  let _ = List.pop_front(xs)
  let _ = List.reverse(xs)
  let _ = List.contains(xs, 1)
  let _ = List.find_index(xs, |x| x > 0)
  let _ = List.map(xs, |x| x)
  let _ = List.any(xs, |x| x > 0)
  let _ = List.filter(xs, |x| x > 0)
  let zs = List.append(xs, ys)
  let ws = List.push_front(zs, 0)
  List.push_back(ws, 2)
}

fn fold_sum(xs: List<int>) -> int {
  List.fold(xs, 0, |acc, _x| acc)
}

fn iter_view(xs: List<int>) -> Iter<int> {
  List.iter(xs)
}

fn sorted_pairs(xs: List<(int, int)>) -> List<(int, int)> {
  List.sort_by(xs, |(key, _value)| key)
}

fn pair_up(xs: List<int>, ys: List<string>) -> List<(int, string)> {
  List.zip(xs, ys)
}

fn make_empty() -> List<int> {
  List.empty()
}

fn make_range() -> List<int> {
  List.range(0, 5)
}

fn visit_all(xs: List<int>) -> Unit {
  List.for_each(xs, |_x| ())
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.collections.list の正準名で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_collections_box_helper_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
fn boxed(value: int) -> Box<int> {
  Box.of(value)
}

fn unboxed(value: int) -> int {
  *Box.of(value)
}

fn unboxed_via_helper(value: int) -> int {
  Box.unbox(Box.of(value))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Box helper の current canonical binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_collections_table_and_slot_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.map as Map
use std.collections.list as List
use std.collections.table as Table
use std.collections.slot as SlotOps

fn table_roundtrip() -> List<(string, int)> {
  let table: Table<string, int> = Table.new_table()
  Table.insert(table, "alpha", 1)
  Table.insert(table, "beta", 2)
  Map.to_list(Table.freeze(table))
}

fn slot_roundtrip() -> int {
  let slot = Slot(10)
  slot.value = slot.value + 1
  slot.value
}

fn shared_slot_roundtrip() -> int {
  let original = Slot(20)
  let shared = SlotOps.share(original)
  shared.value = shared.value + 2
  original.value
}

"#,
    );

    assert!(
        report.violations.is_empty(),
        "標準の Table と Slot の型検査 で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn retired_storage_operations_are_rejected() {
    for path in [
        "std.collections.cell.new_cell",
        "std.collections.cell.get",
        "std.collections.cell.set",
        "std.collections.ref.new_ref",
        "std.collections.ref.clone_ref",
        "std.collections.ref.get",
        "std.collections.ref.set",
        "std.collections.ref.borrow",
        "std.collections.ref.borrow_mut",
        "std.collections.vec.new",
        "std.collections.vec.push",
        "std.collections.vec.pop",
        "std.collections.vec.with_capacity",
        "std.collections.vec.collect_from",
    ] {
        let source = format!("fn main() -> int {{ let _ = {path}(0); 0 }}");
        let report = typecheck_source(&source);
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.code == "language.scope.unresolved_ident"),
            "{path}: {:?}",
            report.violations
        );
    }
}

#[test]
fn retired_vec_type_has_no_standard_binding() {
    let report = typecheck_source("fn old(value: Vec<int>) -> int = 0");
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "type.unresolved_ident"),
        "{:?}",
        report.violations
    );
}

#[test]
fn slot_read_write_snapshot_smoke_is_typechecked() {
    let source = include_str!(
        "../../../tests/examples/runtime_smoke/std-canonical-collections-ref-get-set-smoke.reml"
    );
    let report = typecheck_source(source);
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn std_collections_table_load_csv_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.map as Map
use std.collections.table as Table
use std.path as Path

fn load_fixture() -> Result<Table<string, string>, Diagnostic> {
  Table.load_csv(Path.from_string("reports/build-artifacts/stdlib-rebuild-pipeline/std-canonical-collections-table-load-csv-smoke/runtime-fixture/input.csv"))
}

fn load_with_header(path: Path) -> Result<Table<string, string>, Diagnostic> !{io} {
  Table.load_csv_with_header(path)
}

fn mainline() -> Result<bool, Diagnostic> {
  Result.map(load_fixture(), |table| Map.contains(Table.freeze(table), "alpha"))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Table.load_csv binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_collections_table_load_csv_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-collections-table-load-csv-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "Table.load_csv runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_collections_table_load_csv_invalid_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-collections-table-load-csv-invalid-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "Table.load_csv invalid runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_collections_map_get_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.map as Map

fn lookup(map: Map<string, int>) -> Option<int> {
  Map.get(map, "answer")
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Map.get の正準名で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_collections_map_contains_and_to_list_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.list as List
use std.collections.map as Map

fn inspect(map: Map<string, int>) -> List<(string, int)> {
  let _: bool = Map.contains(map, "answer")
  Map.to_list(map)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Map.contains / Map.to_list の正準名で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_collections_map_from_list_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.list as List
use std.collections.map as Map

fn build(entries: List<(string, int)>) -> Map<string, int> {
  Map.from_list(entries)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Map.from_list の正準名で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_collections_set_from_list_and_to_list_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.list as List
use std.collections.set as Set

fn roundtrip(xs: List<string>) -> List<string> {
  Set.to_list(Set.from_list(xs))
}

fn difference_and_empty(xs: List<string>, ys: List<string>) -> bool {
  let lhs = Set.from_list(xs)
  let rhs = Set.from_list(ys)
  Set.is_empty(Set.difference(lhs, rhs))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Set.from_list / Set.to_list の正準名で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_collections_first_gate_representative_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map
use std.collections.set as Set

fn entries() -> List<(string, int)> {
  let values = List.empty()
  let values = List.push_back(values, ("alpha", 1))
  List.push_back(values, ("beta", 2))
}

fn index_map() -> Map<string, int> {
  Map.from_list(entries())
}

fn difference_set() -> Set<int> {
  let lhs = Set.from_list(List.push_back(List.push_back(List.empty(), 1), 2))
  let rhs = Set.from_list(List.singleton(2))
  Set.difference(lhs, rhs)
}

fn mainline(xs: List<int>) -> Result<CollectOutcome<List<int>>, CollectError> {
  let iter0 = List.iter(xs)
  let iter1 = Iter.map(iter0, |x| x + 1)
  let iter2 = Iter.filter(iter1, |x| x > 2)
  let iter3 = Iter.drop(iter2, 1)
  let iter4 = Iter.take(iter3, 2)
  let _ = Map.get(index_map(), "alpha")
  let _ = Map.contains(index_map(), "beta")
  let _ = Map.to_list(index_map())
  let _ = Set.to_list(difference_set())
  let _ = Set.is_empty(difference_set())
  Iter.collect_list(iter4)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.collections first gate representative の binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
