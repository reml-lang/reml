use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "parser diagnostics: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

fn find_function<'a>(
    report: &'a TypecheckReport,
    name: &str,
) -> &'a reml_frontend::semantics::typed::TypedFunction {
    report
        .typed_module
        .functions
        .iter()
        .find(|func| func.name == name)
        .unwrap_or_else(|| panic!("{name} 関数が存在すること"))
}

#[test]
fn array_literal_infers_fixed_lengths() {
    let report = typecheck_source(
        r#"
fn array_single() = [1]
fn array_multi() = [1, 2, 3]
fn array_nested() = [[1, 2], [3, 4]]
"#,
    );

    let single = find_function(&report, "array_single");
    assert_eq!(single.body.ty, "[Int; 1]");

    let multi = find_function(&report, "array_multi");
    assert_eq!(multi.body.ty, "[Int; 3]");

    let nested = find_function(&report, "array_nested");
    assert_eq!(nested.body.ty, "[[Int; 2]; 2]");
}

#[test]
fn empty_array_literal_infers_length_zero_with_an_unbound_element_type() {
    let report = typecheck_source("fn array_empty() = []");
    let empty = find_function(&report, "array_empty");
    assert!(
        empty.body.ty.starts_with("['t") && empty.body.ty.ends_with("; 0]"),
        "空配列の要素型が未確定の固定長配列になっていません: {}",
        empty.body.ty
    );
}

#[test]
fn list_expectation_preserves_ragged_literal_elements() {
    let report = typecheck_source(
        r#"
fn accept(rows: List<List<int>>) = rows
fn argument() = accept([[1], [2, 3]])
fn returned(flag: bool) -> List<List<int>> {
  if flag { [[1], [2, 3]] } else { [[4]] }
}
fn assigned() -> List<List<int>> {
  var rows: List<List<int>> = []
  rows = [[1], [2, 3]]
  rows
}
type Rows = { values: List<List<int>> }
fn in_record() -> Rows = { values: [[1], [2, 3]] }
fn in_tuple() -> (List<List<int>>, int[2]) = ([[1], [2, 3]], [4, 5])
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for name in ["argument", "returned", "assigned"] {
        assert_eq!(find_function(&report, name).body.ty, "List<List<Int>>");
    }
}

#[test]
fn an_already_typed_fixed_array_is_not_converted_to_list() {
    let report = typecheck_source(
        r#"
fn accept(items: List<int>) = items
fn bad() {
  let array = [1, 2]
  accept(array)
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|error| error.code == "type.mismatch"),
        "{:?}",
        report.violations,
    );
}

#[test]
fn fixed_integer_local_indices_accept_writes_to_var_only() {
    let report = typecheck_source(
        r#"
fn updated(index: int) -> int {
  var array = [3, 1, 2]
  array[index] = 9
  array[1]
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);

    let report = typecheck_source(
        r#"
fn readonly() {
  let array = [3, 1, 2]
  array[1] = 9
}
fn too_high() {
  var array = [3, 1, 2]
  array[3] = 9
}
fn negative() {
  var array = [3, 1, 2]
  array[-1] = 9
}
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|error| error.code == "language.collection.immutable_assignment"));
    assert_eq!(
        report
            .violations
            .iter()
            .filter(|error| error.code == "language.collection.index_out_of_bounds")
            .count(),
        2,
        "{:?}",
        report.violations,
    );
}

#[test]
fn postfix_arrays_expand_before_references_arrows_and_unions() {
    let postfix = parse_module(
        r#"
type alias Cube = u16[2][3][4]
type alias Grouped = (u16[3])[4]
type alias Shared = &u16[4]
type alias Mutable = &write u16[4]
type alias References = (&u16)[4]
type alias Rows = &[u16[4]]
type alias Pointer = Ptr<u16[4]>
type alias Callback = u16[4] -> u32
type alias Union = u16[4] | u32
"#,
    );
    let bracketed = parse_module(
        r#"
type alias Cube = [[[u16; 4]; 3]; 2]
type alias Grouped = [[u16; 3]; 4]
type alias Shared = &[u16; 4]
type alias Mutable = &write [u16; 4]
type alias References = [&u16; 4]
type alias Rows = &[[u16; 4]]
type alias Pointer = Ptr<[u16; 4]>
type alias Callback = [u16; 4] -> u32
type alias Union = [u16; 4] | u32
"#,
    );
    assert_eq!(postfix.render(), bracketed.render());
}

#[test]
fn mir_array_element_assignment_preserves_value_copies() {
    let report = typecheck_source(
        r#"
fn updated(index: int) -> int {
  var array = [3, 1, 2]
  let original = array
  array[index] = 39
  array[1] + original[0]
}
fn main() -> int = updated(1)
fn out_of_bounds() -> int = updated(-1)
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));

    let result = program.run(
        "out_of_bounds",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert_eq!(
        result.diagnostic.unwrap().code.as_ref(),
        "execution.program.panic"
    );
}

#[test]
fn mir_fixed_integer_array_borrows_see_the_callers_slot() {
    let report = typecheck_source(
        r#"
fn set_second(values: &write int[2], number: int) {
  values[1] = number
}
fn first(values: &int[2]) -> int { values[0] }
fn reborrow(values: &write int[2]) {
  let number = first(values) + 39
  set_second(values, number)
}
fn main() -> int {
  var values = [1, 2]
  reborrow(values)
  let copied = values
  values = [4, 5]
  set_second(values, 7)
  if values[1] == 7 { copied[1] + first([2, 9]) } else { 0 }
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn fixed_integer_array_borrows_reject_aliasing_read_only_writes_and_escape() {
    let report = typecheck_source(
        r#"
fn transfer(to: &write int[2], from: &int[2]) { to[0] = from[1] }
fn conflict() {
  var values = [1, 2]
  transfer(values, values)
}
fn readonly_target(values: &int[2]) { values[0] = 0 }
fn immutable_target() {
  let values = [1, 2]
  transfer(values, [3, 4])
}
fn escape(values: &int[2]) -> &int[2] { values }
"#,
    );
    for code in [
        "ownership.storage.borrow_conflict",
        "ownership.storage.borrow_escape",
        "language.collection.immutable_assignment",
        "ownership.borrow.mutable_local_required",
    ] {
        assert!(
            report.violations.iter().any(|error| error.code == code),
            "{code}: {:?}",
            report.violations,
        );
    }
}

#[test]
fn postfix_arrays_share_the_resolved_type_and_mir_dimensions() {
    let report = typecheck_source(
        r#"
fn row(value: [u16; 4]) -> u16[4] = value
fn grid(value: u16[3][4]) -> [[u16; 4]; 3] = value
fn empty(value: u16[0]) -> [u16; 0] = value
fn main() -> int {
  let values: u16[3][4] = [[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 42]]
  let same: [[u16; 4]; 3] = grid(values)
  let identity = fn(value: u16[4]) -> u16[4] { value }
  let last: [u16; 4] = identity(row(same[2]))
  if last[3] == 42 { 42 } else { 1 }
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let grid = report
        .mir
        .functions
        .iter()
        .find(|fun| fun.name == "grid")
        .unwrap();
    assert_eq!(grid.params[0].ty, "[[u16; 4]; 3]");
    assert_eq!(grid.return_type, grid.params[0].ty);
}

#[test]
fn postfix_arrays_reject_missing_lengths_and_wrong_dimensions() {
    for source in ["type alias Row = u16[", "type alias Row = u16[4"] {
        assert!(
            !ParserDriver::parse(source).diagnostics.is_empty(),
            "{source}"
        );
    }
    let report = typecheck_source(
        r#"
fn wrong_order(value: u16[3][4]) -> u16[4][3] = value
fn wrong_count() -> u16[3] = [1, 2]
"#,
    );
    assert_eq!(
        report
            .violations
            .iter()
            .filter(|error| error.code == "type.mismatch")
            .count(),
        2,
        "{:?}",
        report.violations,
    );
}

#[test]
fn postfix_slice_types_match_the_bracketed_forms_in_mir() {
    let report = typecheck_source(
        r#"
fn count(values: &int[]) -> int = len(values)
fn count_bracketed(values: &[int]) -> int = len(values)
fn fill(values: &write int[]) -> Unit { values[0] = 42; }
fn fill_bracketed(values: &write [int]) -> Unit { values[0] = 42; }
fn count_rows(rows: &int[][3]) -> int = len(rows)
fn count_rows_bracketed(rows: &[int[3]]) -> int = len(rows)
fn count_rows_grouped(rows: &(int[3])[]) -> int = len(rows)
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for (name, expected) in [
        ("count", "&[i64]"),
        ("count_bracketed", "&[i64]"),
        ("fill", "&write [i64]"),
        ("fill_bracketed", "&write [i64]"),
        ("count_rows", "&[[i64; 3]]"),
        ("count_rows_bracketed", "&[[i64; 3]]"),
        ("count_rows_grouped", "&[[i64; 3]]"),
    ] {
        let function = report
            .mir
            .functions
            .iter()
            .find(|fun| fun.name == name)
            .unwrap();
        assert_eq!(function.params[0].ty, expected, "{name}");
    }
}

#[test]
fn postfix_slice_dimension_requires_a_borrow() {
    for source in [
        "fn invalid(values: int[]) -> int = 0",
        "fn invalid(values: [int]) -> int = 0",
        "fn invalid(rows: &int[3][]) -> int = 0",
        "fn invalid(rows: &int[][]) -> int = 0",
    ] {
        let report = typecheck_source(source);
        assert!(
            report
                .violations
                .iter()
                .any(|error| error.code == "type.sequence.dynamic_array_removed"),
            "{source}: {:?}",
            report.violations,
        );
    }
}

#[test]
fn write_borrows_and_effect_annotations_share_the_existing_mir_contract() {
    let report = typecheck_source(
        r#"
type alias write = int
fn shared(a: &write[3]) -> int = len(a)
fn replace(a: &write int[]) -> Unit !{write} { a[0] = 42; }
fn bracketed(a: &write [int]) -> Unit !{write} { a[0] = 42; }
fn legacy(a: &write int[]) -> Unit !{write} { a[0] = 42; }
fn read_into<R: Reader>(reader: R, dst: &write u8[*]) -> Result<int, IoError> !{io, read, write, panic} {
  reader.read_into(dst)
}
@pure
fn length(a: &write int[]) -> int = len(a)
fn main() -> int {
  var a = [0, 1, 2];
  replace(a);
  let write = a[0];
  write
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let mir = |name: &str| {
        report
            .mir
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap()
    };
    assert_eq!(mir("shared").params[0].ty, "&[i64; 3]");
    for name in ["replace", "bracketed", "legacy"] {
        let function = mir(name);
        assert_eq!(function.params[0].ty, "&write [i64]");
        assert_eq!(function.declared_effects, ["write"]);
        assert_eq!(function.call_effects.as_ref().unwrap().effects, ["write"]);
    }
    assert_eq!(mir("read_into").params[1].ty, "&write Buffer<u8>");
    assert_eq!(
        mir("read_into").declared_effects,
        ["write", "io", "panic", "read"]
    );
    assert!(mir("length").effects.is_empty());

    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn write_borrow_and_effect_keep_existing_safety_checks() {
    let report = typecheck_source(
        r#"
fn replace(a: &write int[]) -> Unit !{write} { a[0] = 42; }
fn immutable_binding() {
  let a = [0];
  replace(a);
}
@pure
fn write_in_pure_function(a: &write int[]) -> Unit { replace(a); }
"#,
    );
    for code in [
        "ownership.borrow.mutable_local_required",
        "effects.purity.violated",
    ] {
        assert!(
            report.violations.iter().any(|error| error.code == code),
            "{code}: {:?}",
            report.violations,
        );
    }
}

#[test]
fn trait_effect_contracts_accept_both_write_and_mut() {
    let report = typecheck_source(
        r#"
type Marker = new int
trait Change {
  fn old_form(self: Self, a: &write int[]) -> Unit !{write};
  fn new_form(self: Self, a: &write int[]) -> Unit !{write};
}
impl Change for Marker {
  fn old_form(self: Marker, a: &write int[]) -> Unit !{write} { a[0] = 42; }
  fn new_form(self: Marker, a: &write int[]) -> Unit !{write} { a[0] = 42; }
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
}

#[test]
fn buffer_literals_and_postfix_buffer_types_have_the_same_type() {
    let report = typecheck_source(
        r#"
fn inferred() = [3, 1, 2, *]
fn empty() -> int[*] = [*]
fn identity(value: int[*]) -> Buffer<int> = value
fn fill() -> Buffer<bool> {
  let flags = [*]
  std.collections.buffer.push(flags, true)
  flags
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    assert_eq!(find_function(&report, "inferred").body.ty, "Buffer<Int>");
    assert_eq!(find_function(&report, "empty").body.ty, "Buffer<Int>");
    assert_eq!(find_function(&report, "fill").body.ty, "Buffer<Bool>");
}

#[test]
fn buffer_marker_is_unambiguous_with_ordinary_element_expressions() {
    parse_module(
        r#"
fn empty() = [*]
fn buffer() = [2 * 3, *]
fn array(ptr: &int) = [*ptr, 2 * 3]
fn index(mut: int[1]) = mut[0]
"#,
    );
    for source in [
        "fn bad() = [*, 1]",
        "fn bad() = [1, *, *]",
        "fn bad() = [*,]",
    ] {
        assert!(
            !ParserDriver::parse(source).diagnostics.is_empty(),
            "{source}"
        );
    }
}

#[test]
fn buffer_methods_delegate_to_existing_operations_in_mir() {
    let report = typecheck_source(
        r#"
fn first_length(buffer: &Buffer<int>) -> int { buffer.len() }
fn main() -> int {
  let work = [39, *]
  work.push(3)
  work.swap(0, 1)
  work.swap(0, 0)
  work.swap(0, 1)
  let previous = first_length(work)
  let _ = work.pop()
  work[0] + previous + work.len()
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn one_mutable_slice_sort_updates_arrays_of_different_lengths() {
    let report = typecheck_source(include_str!(
        "../../../docs/examples/sorting/fixed_slices/main.reml"
    ));
    assert!(report.is_success(), "{:?}", report.violations);
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("0"));
}

#[test]
fn length_preserves_argument_evaluation_and_tracks_buffer_size() {
    let report = typecheck_source(
        r#"
fn make(trace: &write int[*]) -> int[2] {
  trace.push(1);
  [4, 5]
}
fn count(items: &[int]) -> int = len(items)
fn main() -> int {
  let trace: int[*] = [*];
  let width = len(make(trace));
  let shared = [3, 4, 5];
  width * 10 + len(trace) * 19 + count(shared)
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn mutable_integer_slice_requires_an_exclusive_compatible_borrow() {
    for (source, code) in [
        (
            "fn use_it(a: &write [int]) -> int = len(a)\nfn bad() { let a = [1]; use_it(a) }",
            "ownership.borrow.mutable_local_required",
        ),
        (
            "fn use_it(a: &write [int], b: &write [int]) -> int = len(a) + len(b)\nfn bad() { var a = [1]; use_it(a, a) }",
            "ownership.storage.borrow_conflict",
        ),
        (
            "fn use_it(a: &write [i32]) -> int = len(a)\nfn bad() { var a: int[1] = [1]; use_it(a) }",
            "type.mismatch",
        ),
        (
            "fn bad(a: &write [int]) -> &write [int] = a",
            "ownership.storage.borrow_escape",
        ),
    ] {
        let report = typecheck_source(source);
        assert!(
            report.violations.iter().any(|error| error.code == code),
            "{source}: {:?}",
            report.violations,
        );
    }
}

#[test]
fn shuffle_method_uses_the_same_random_source_and_evaluates_the_receiver_first() {
    let report = typecheck_source(
        r#"
fn receiver(trace: &write int[*]) -> int[*] {
  trace.push(1);
  [3, 1, 2, *]
}
fn random_source(trace: &write int[*]) -> Rng {
  trace.push(2);
  std.random.seeded(42, RandomAlgorithm.Stable)
}
fn main() -> int {
  let trace: int[*] = [*];
  receiver(trace).shuffle(random_source(trace));
  let a = [7, 3, 3, 1, *];
  let b = [7, 3, 3, 1, *];
  let ra = std.random.seeded(42, RandomAlgorithm.Stable);
  let rb = std.random.seeded(42, RandomAlgorithm.Stable);
  a.shuffle(ra);
  std.random.shuffle(rb, b);
  if trace[0] == 1 && trace[1] == 2 && a[0] == b[0] && a[1] == b[1] &&
      a[2] == b[2] && a[3] == b[3] && std.random.next_u64(ra) == std.random.next_u64(rb) {
    42
  } else {
    0
  }
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn buffer_generation_and_iteration_release_loans_after_early_exit() {
    let report = typecheck_source(include_str!(
        "../../../spec/control/cases/buffer/buffer-generate-and-for.reml"
    ));
    assert!(report.is_success(), "{:?}", report.violations);
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
    assert_eq!(result.stdout, "0\n1\n2\n");
}

#[test]
fn buffer_iteration_blocks_alias_writes_and_releases_the_loan_on_panic() {
    let report = typecheck_source(include_str!(
        "../../../spec/control/cases/buffer/buffer-iteration-conflict.reml"
    ));
    assert!(report.is_success(), "{:?}", report.violations);
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    let diagnostic = result.diagnostic.expect("排他的な書き込みの失敗");
    assert_eq!(diagnostic.code.as_ref(), "execution.program.panic");
    assert_eq!(
        diagnostic.details.get("reason"),
        Some(&serde_json::json!("ownership.storage.borrow_conflict"))
    );
    assert_eq!(result.stdout, "released\n");
}

#[test]
fn a_repeated_array_keeps_its_value_once_and_has_a_fixed_length() {
    use reml_frontend::semantics::typed::TypedExprKind;

    let report = typecheck_source("fn grid() -> float[2][3] = [[0; 3]; 2]\n");
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let body = &find_function(&report, "grid").body;
    assert_eq!(body.ty, "[[Float; 3]; 2]");
    let TypedExprKind::ArrayRepeat { value, length } = &body.kind else {
        panic!("繰り返しの配列ではない: {:?}", body.kind);
    };
    assert_eq!((*length, value.ty.as_str()), (2, "[Float; 3]"));
}

/// 行頭の `.` は、小文字の名前なら前の行に続き、大文字の名前なら新しい式を始める。
#[test]
fn only_an_uppercase_name_after_a_leading_dot_starts_an_expression() {
    use reml_frontend::parser::ast::{ExprKind, StmtKind};

    for (body, statements) in [
        ("value\n  .Next", 2),
        ("value\n\n  // 説明\n  .Next(1)", 2),
        ("value as int\n  .Next", 2),
        ("value\n  .next", 1),
        ("value\n  .next()\n  .again()", 1),
        ("value.Next", 1),
        ("(value\n  .Next)", 1),
        ("f(value\n  .Next)", 1),
        ("value.\n  Next", 1),
    ] {
        let module = parse_module(&format!("fn main() {{\n  {body}\n}}\n"));
        let ExprKind::Block {
            statements: found, ..
        } = &module.functions[0].body.kind
        else {
            panic!("ブロックではない: {body}");
        };
        assert_eq!(found.len(), statements, "{body}");
        assert!(
            found
                .iter()
                .all(|stmt| matches!(stmt.kind, StmtKind::Expr { .. })),
            "{body}"
        );
    }
}
