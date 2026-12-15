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
            .map(|diagnostic| &diagnostic.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("ASTを取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

fn assert_success(source: &str) {
    let report = typecheck_source(source);
    assert!(
        report.violations.is_empty() && report.can_publish_mir(),
        "collections公開shapeが型検査できること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

fn violation_codes(report: &TypecheckReport) -> Vec<&'static str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn collections_operation_records_expose_canonical_fields() {
    assert_success(
        r#"
fn outcome_value(value: CollectOutcome<Int>) -> Int { value.value }
fn outcome_audit(value: CollectOutcome<Int>) -> std.system.audit.AuditEnvelope { value.audit }

fn error_kind(value: CollectError) -> CollectErrorKind { value.kind }
fn error_message(value: CollectError) -> Str { value.message }
fn error_detail(value: CollectError) -> Option<Str> { value.detail }
fn error_audit(value: CollectError) -> std.system.audit.AuditEnvelope { value.audit }
fn error_key(value: CollectError) -> Option<Str> { value.key }
fn error_capability(value: CollectError) -> Option<Str> { value.capability }

fn generator_error_kind(value: GeneratorError) -> GeneratorErrorKind { value.kind }
fn generator_error_message(value: GeneratorError) -> Str { value.message }
"#,
    );
}

#[test]
fn collections_closed_sums_register_all_canonical_constructors() {
    assert_success(
        r#"
fn out_of_memory() -> CollectErrorKind { CollectErrorKind.OutOfMemory }
fn capacity_overflow() -> CollectErrorKind { CollectErrorKind.CapacityOverflow }
fn duplicate_key() -> CollectErrorKind { CollectErrorKind.DuplicateKey }
fn invalid_encoding() -> CollectErrorKind { CollectErrorKind.InvalidEncoding }
fn iterator_failure() -> CollectErrorKind { CollectErrorKind.IteratorFailure }
fn unstable_order() -> CollectErrorKind { CollectErrorKind.UnstableOrder }
fn capability_denied() -> CollectErrorKind { CollectErrorKind.CapabilityDenied }
fn custom() -> CollectErrorKind { CollectErrorKind.Custom }

fn item_error(value: Str) -> TryCollectError<Str, Int> { TryCollectError.Item(value) }
fn collector_error(value: Int) -> TryCollectError<Str, Int> { TryCollectError.Collector(value) }
fn iter_error(value: CollectError) -> TryCollectError<Str, Int> { TryCollectError.Iter(value) }

fn yielded(value: Int) -> GeneratorState<Int> { GeneratorState.Yielded(value) }
fn complete() -> GeneratorState<Int> { GeneratorState.Complete }
fn failed(value: GeneratorError) -> GeneratorState<Int> { GeneratorState.Failed(value) }

fn already_completed() -> GeneratorErrorKind { GeneratorErrorKind.AlreadyCompleted }
fn invalid_resume() -> GeneratorErrorKind { GeneratorErrorKind.InvalidResume }
fn runtime_violation() -> GeneratorErrorKind { GeneratorErrorKind.RuntimeViolation }
fn unsafe_state() -> GeneratorErrorKind { GeneratorErrorKind.UnsafeGeneratorState }
"#,
    );
}

#[test]
fn collections_generic_arity_and_constructor_payloads_are_enforced() {
    let wrong_type_arity = typecheck_source("fn bad(value: GeneratorState<Int, Str>) -> Int = 0");
    assert!(
        violation_codes(&wrong_type_arity).contains(&"type.generic_arity_mismatch"),
        "GeneratorStateの型引数数不一致を拒否すること: {:?}",
        violation_codes(&wrong_type_arity)
    );

    for source in [
        "fn bad() -> GeneratorState<Int> = GeneratorState.Yielded()",
        "fn bad() -> GeneratorState<Int> = GeneratorState.Complete(1)",
        "fn bad() -> TryCollectError<Str, Int> = TryCollectError.Item()",
        "fn bad() -> CollectErrorKind = CollectErrorKind.OutOfMemory(1)",
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&"type.sum.constructor_arity_mismatch"),
            "constructor payload数不一致を拒否すること ({source}): {:?}",
            violation_codes(&report)
        );
    }
}

#[test]
fn collections_closed_sum_exhaustiveness_is_enforced() {
    for source in [
        r#"
fn bad(value: GeneratorState<Int>) -> Int =
  match value with
  | GeneratorState.Yielded(inner) -> inner
"#,
        r#"
fn bad(value: TryCollectError<Str, Int>) -> Int =
  match value with
  | TryCollectError.Collector(inner) -> inner
"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&"pattern.exhaustiveness.missing"),
            "closed sumの分岐欠落を拒否すること: {:?}",
            violation_codes(&report)
        );
    }
}

#[test]
fn operation_generated_records_cannot_be_forged_with_literals() {
    for source in [
        r#"fn bad(audit: std.system.audit.AuditEnvelope) -> CollectOutcome<Int> { { value: 1, audit } }"#,
        r#"fn bad(kind: GeneratorErrorKind) -> GeneratorError { { kind, message: "forged" } }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&"type.mismatch"),
            "operation生成専用recordのliteral偽造を拒否すること: {:?}",
            violation_codes(&report)
        );
    }
}

#[test]
fn standard_collector_trait_can_be_implemented_without_redeclaration() {
    assert_success(
        r#"
type LocalError = new Diagnostic
type LocalCollector = new Int

impl IntoDiagnostic<LocalError> for LocalError {
  fn into_diagnostic(LocalError(value): LocalError) -> Diagnostic = value
}

impl Collector<Int, Int> for LocalCollector {
  type Error = LocalError
  fn create() -> LocalCollector = LocalCollector(0)
  fn with_capacity(capacity: Int) -> LocalCollector !{mem} = LocalCollector(capacity)
  fn push(self: LocalCollector, value: Int) -> Result<Unit, LocalError> !{mut} = Ok(())
  fn reserve(self: LocalCollector, additional: Int) -> Result<Unit, LocalError> !{mut, mem} = Ok(())
  fn finish(self: LocalCollector) -> Int = 0
  fn into_inner(self: LocalCollector) -> Int = 0
}
"#,
    );
}

#[test]
fn standard_collector_trait_enforces_associated_type_and_methods() {
    for (source, expected) in [
        (
            r#"
type IncompleteCollector = new Int
impl Collector<Int, Int> for IncompleteCollector {
  fn create() -> IncompleteCollector = IncompleteCollector(0)
}
"#,
            "typeclass.impl.associated_type_missing",
        ),
        (
            r#"
type MissingMethodsCollector = new Int
type MissingMethodsError = new Diagnostic
impl IntoDiagnostic<MissingMethodsError> for MissingMethodsError {
  fn into_diagnostic(MissingMethodsError(value): MissingMethodsError) -> Diagnostic = value
}
impl Collector<Int, Int> for MissingMethodsCollector {
  type Error = MissingMethodsError
}
"#,
            "typeclass.impl.method_missing",
        ),
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&expected),
            "標準Collector traitの不完全implを拒否すること ({expected}): {:?}",
            violation_codes(&report)
        );
    }
}

#[test]
fn iter_and_generator_unique_owners_allow_single_transfer() {
    assert_success(
        r#"
fn consume_iter(value: Iter<Int>) -> Int = 0
fn forward_iter(value: Iter<Int>) -> Iter<Int> { value }

fn valid_call_transfer(value: Iter<Int>) -> Int {
  let forwarded = forward_iter(value)
  consume_iter(forwarded)
}

fn valid_adapter_transfer(value: Iter<Int>) -> Int {
  let limited = std.collections.iter.take(value, 1)
  consume_iter(limited)
}

fn valid_exclusive_branch(value: Iter<Int>, flag: Bool) -> Int {
  if flag then consume_iter(value) else consume_iter(value)
}

fn valid_return_transfer(value: Iter<Int>) -> Iter<Int> { return value }

fn valid_generator_transfer(value: Generator<Int>) -> Iter<Int> {
  std.collections.iter.from_generator(value)
}
"#,
    );
}

#[test]
fn iter_and_generator_unique_owners_reject_reuse_after_transfer() {
    for (source, case) in [
        (
            r#"
fn consume_iter(value: Iter<Int>) -> Int = 0
fn invalid(value: Iter<Int>) -> Int {
  let _ = consume_iter(value)
  consume_iter(value)
}
"#,
            "terminal/call",
        ),
        (
            r#"
fn consume_iter(value: Iter<Int>) -> Int = 0
fn invalid(value: Iter<Int>) -> Int {
  let forwarded = value
  let _ = consume_iter(forwarded)
  consume_iter(value)
}
"#,
            "alias",
        ),
        (
            r#"
fn consume_iter(value: Iter<Int>) -> Int = 0
fn invalid(value: Iter<Int>, flag: Bool) -> Int {
  let _ = if flag then consume_iter(value) else 0
  consume_iter(value)
}
"#,
            "branch join",
        ),
        (
            r#"
fn invalid(value: Iter<Int>) -> Int {
  let _ = std.collections.iter.take(value, 1)
  let _ = std.collections.iter.collect_list(value)
  0
}
"#,
            "adapter then terminal",
        ),
        (
            r#"
fn invalid(value: Generator<Int>) -> Int {
  let _ = std.collections.iter.from_generator(value)
  let _ = std.collections.iter.from_generator(value)
  0
}
"#,
            "from_generator",
        ),
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&"ownership.unique.use_after_move"),
            "{case}後のunique owner再利用を拒否すること: {:?}",
            report.violations
        );
    }
}

#[test]
fn storage_ownership_join_ignores_branches_that_return() {
    assert_success(
        r#"
use std.collections.buffer as Work

fn build(flag: bool) -> Buffer<int> {
  let buffer = Buffer([1])
  if flag then {
    return buffer
  }
  Work.push(buffer, 2)
  buffer
}

fn after_match(flag: bool) -> Buffer<int> {
  let buffer = Buffer([1])
  let _ = match flag with
    | true -> { return buffer }
    | false -> ()
  Work.push(buffer, 2)
  buffer
}
"#,
    );

    let report = typecheck_source(
        r#"
use std.collections.buffer as Work

fn build(flag: bool) -> Buffer<int> {
  let buffer = Buffer([1])
  if flag then {
    let moved = buffer
    let _ = moved
  }
  Work.push(buffer, 2)
  Buffer([3])
}
"#,
    );
    assert_eq!(
        violation_codes(&report),
        ["ownership.unique.use_after_move"]
    );
}

#[test]
fn inferred_cursor_owners_reject_reuse_through_import_aliases_and_pipes() {
    let imports = "use std.collections.list as List\nuse std.collections.iter as Cursor";
    for (body, reused) in [
        (
            "let cursor = List.iter(List.singleton(7))\nlet _ = Cursor.collect_list(cursor)\nCursor.collect_list(cursor)",
            "cursor",
        ),
        (
            "let cursor = List.singleton(7) |> List.iter()\nlet moved = (cursor)\nlet _ = moved |> Cursor.collect_list()\ncursor |> Cursor.collect_list()",
            "cursor",
        ),
        (
            "let cursor = List.iter(List.singleton(7))\nlet limited = cursor |> Cursor.take(1)\nCursor.collect_list(cursor)",
            "cursor",
        ),
        (
            "let generator = Generator.from_fn(|| Some(7))\nlet _ = generator |> Cursor.from_generator()\nlet cursor = Cursor.from_generator(generator)\nCursor.collect_list(cursor)",
            "generator",
        ),
        (
            "let cursor = Generator.from_fn(|| Some(7)) |> Cursor.from_generator() |> Cursor.take(1)\nlet _ = Cursor.collect_list(cursor)\nCursor.collect_list(cursor)",
            "cursor",
        ),
    ] {
        let source = format!("{imports}\nfn invalid() {{\n{body}\n}}");
        let report = typecheck_source(&source);
        assert_eq!(
            violation_codes(&report),
            ["ownership.unique.use_after_move"],
            "移動済みの束縛を型検査で拒否すること",
        );
        let offset = body.rfind(reused).unwrap() + source.find(body).unwrap();
        let span = report.violations[0].span.unwrap();
        assert_eq!(span.start as usize, offset);
        assert_eq!(span.end as usize, offset + reused.len());
    }
}

#[test]
fn inferred_cursor_owners_allow_fresh_and_shadowed_bindings() {
    assert_success(
        r#"
use std.collections.list as List
use std.collections.iter as Cursor

fn consume(cursor: Iter<Int>) -> Int = Cursor.fold(cursor, 0, |a: Int, b: Int| { a + b })

fn valid(flag: Bool) -> Int {
  let cursor = List.singleton(7) |> List.iter()
  let _ = if flag then consume(cursor) else consume(cursor)
  let cursor = List.iter(List.singleton(9))
  let _ = if flag then {
    let cursor = List.iter(List.singleton(11))
    consume(cursor)
  } else { 0 }
  let moved = cursor |> Cursor.take(1)
  consume(moved)
}

fn valid_replacement() -> Int {
  var cursor = List.iter(List.singleton(7))
  let _ = consume(cursor)
  cursor =  List.iter(List.singleton(9))
  consume(cursor)
}
"#,
    );
}

#[test]
fn box_unbox_and_dereference_allow_one_consuming_transfer() {
    assert_success(
        r#"
fn via_helper(value: Int) -> Int {
  let boxed = Box.of(value)
  Box.unbox(boxed)
}

fn via_deref(boxed: Box<Int>) -> Int { *boxed }
"#,
    );
}

#[test]
fn immutable_box_does_not_allow_retain_based_snapshots() {
    assert_success(include_str!(
        "../../../tests/examples/runtime_smoke/language-immutable-box-owner-smoke.reml"
    ));

    for namespace in ["Buffer", "Buffers"] {
        let report = typecheck_source(&format!(
            r#"
use std.collections.buffer as {namespace}
fn invalid(buffer: Buffer<Box<int>>) -> List<Box<int>> = {namespace}.freeze(buffer)
"#
        ));
        let codes = violation_codes(&report);
        assert!(
            codes.contains(&"type.shareable.requires_owned_transfer"),
            "{namespace}: {codes:?}"
        );
    }

    let report = typecheck_source(
        r#"
use std.collections.list as List
fn invalid(left: List<Box<int>>, right: List<Box<int>>) -> List<Box<int>> =
  List.append(left, right)
"#,
    );
    assert!(violation_codes(&report).contains(&"type.shareable.requires_owned_transfer"));
}

#[test]
fn unique_sequence_elements_require_consuming_extraction_even_in_generic_code() {
    for (sequence, input, code) in [
        (
            "List<T>",
            "[Box.of(21)]",
            "ownership.unique.list_element_requires_take",
        ),
        (
            "[T; 1]",
            "values",
            "ownership.unique.array_element_requires_destructure",
        ),
    ] {
        let report = typecheck_source(&format!(
            r#"
fn extract<T>(items: {sequence}) -> T = items[0]
fn main() -> int {{
  let values: [Box<int>; 1] = [Box.of(21)]
  Box.unbox(extract({input}))
}}
"#
        ));
        let codes = violation_codes(&report);
        assert!(codes.contains(&code), "{sequence}: {codes:?}");
    }

    assert_success(
        r#"
fn get<T>(items: [T; 1]) -> T = items[0]
fn main() -> int {
  let numbers: [int; 1] = [21]
  let boxes: [Box<int>; 1] = [Box.of(21)]
  match boxes with
    | [only] -> get(numbers) + Box.unbox(only)
    | _ -> 1
}
"#,
    );
}

#[test]
fn box_unbox_and_dereference_reject_use_after_move() {
    for (source, case) in [
        (
            r#"
fn invalid(boxed: Box<Int>) -> Int {
  let _ = Box.unbox(boxed)
  Box.unbox(boxed)
}
"#,
            "Box.unbox",
        ),
        (
            r#"
fn invalid(boxed: Box<Int>) -> Int {
  let _ = *boxed
  Box.unbox(boxed)
}
"#,
            "dereference",
        ),
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&"ownership.unique.use_after_move"),
            "{case}後のBox再利用を拒否すること: {:?}",
            report.violations
        );
    }
}
