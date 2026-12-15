use reml_api_ids::StdApiId;
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::semantics::mir::MirExprKind;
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
fn eight_collections_apis_accept_canonical_signatures() {
    let report = check(
        r#"
use std.collections.iter as Iter
use std.collections.list as List

type LocalCollector = new Int
impl Collector<Int, CollectOutcome<List<Int>>> for LocalCollector {
  type Error = CollectError
  fn create() -> LocalCollector = LocalCollector(0)
  fn with_capacity(capacity: Int) -> LocalCollector !{mem} = LocalCollector(capacity)
  fn push(self: LocalCollector, value: Int) -> Result<Unit, CollectError> !{mut} = Ok(())
  fn reserve(self: LocalCollector, additional: Int) -> Result<Unit, CollectError> !{mut, mem} = Ok(())
  fn finish(self: LocalCollector) -> CollectOutcome<List<Int>> = Collector.finish(self)
  fn into_inner(self: LocalCollector) -> CollectOutcome<List<Int>> = Collector.into_inner(self)
}

fn all(xs: Iter<Int>, pred: (Int) -> Bool) -> Bool { Iter.all(xs, pred) }
fn any(xs: Iter<Int>, pred: (Int) -> Bool) -> Bool { Iter.any(xs, pred) }
fn find(xs: Iter<Int>, pred: (Int) -> Bool) -> Option<Int> { Iter.find(xs, pred) }
fn chunks(xs: Iter<Int>) -> Result<Iter<List<Int>>, CollectError> { Iter.chunks(xs, 3) }
fn windows(xs: Iter<Int>) -> Result<Iter<List<Int>>, CollectError> { Iter.windows(xs, 2) }
fn collect<C>(
  xs: Iter<Int>,
  builder: C
) -> Result<CollectOutcome<List<Int>>, CollectError>
where C: Collector<Int, CollectOutcome<List<Int>>> {
  Iter.collect(xs, builder, 128)
}
fn from_iter(xs: Iter<Int>) -> Result<List<Int>, CollectError> { List.from_iter(xs) }
fn insert(xs: List<Int>) -> Result<List<Int>, BoundsError> { List.insert(xs, 0, 42) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let typed_collect = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "collect")
        .expect("typed collect");
    assert_eq!(
        typed_collect.dict_params.len(),
        1,
        "Collector dictionary parameter must be preserved: {:?}",
        typed_collect.dict_params
    );
    let collect = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "collect")
        .expect("collect MIR");
    let collect_call = collect
        .exprs
        .iter()
        .find(|expr| {
            expr.std_api_id
                == Some(StdApiId::from_canonical_path(
                    "std.collections.iter.collect",
                ))
                && matches!(expr.kind, MirExprKind::Call { .. })
        })
        .expect("Iter.collect MIR call");
    let MirExprKind::Call { args, .. } = &collect_call.kind else {
        panic!("Iter.collect must lower to a call");
    };
    assert_eq!(args.len(), 5, "runtime callback ABI must have five args");
    for callback_id in &args[3..] {
        let callback = collect
            .exprs
            .iter()
            .find(|expr| expr.id == *callback_id)
            .expect("callback expression");
        let MirExprKind::Lambda { captures, .. } = &callback.kind else {
            panic!("generic Collector callback must be a lambda");
        };
        assert!(captures
            .iter()
            .any(|capture| capture.name == reml_mir::COLLECTOR_DICTIONARY_PARAMETER));
    }
}

#[test]
fn bounds_error_has_public_fields_and_a_closed_sum() {
    let report = check(
        r#"
fn kind(value: BoundsError) -> BoundsErrorKind { value.kind }
fn index(value: BoundsError) -> Int { value.index }
fn length(value: BoundsError) -> Int { value.length }
fn message(value: BoundsError) -> Str { value.message }
fn negative() -> BoundsErrorKind { BoundsErrorKind.NegativeIndex }
fn out_of_bounds() -> BoundsErrorKind { BoundsErrorKind.IndexOutOfBounds }
fn invalid_range() -> BoundsErrorKind { BoundsErrorKind.InvalidRange }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn collection_apis_reject_legacy_usize_shapes_and_wrong_return_types() {
    for source in [
        r#"
use std.collections.iter as Iter
fn bad(xs: Iter<Int>) -> Iter<List<Int>> { Iter.chunks(xs, 2) }
"#,
        r#"
use std.collections.list as List
fn bad(xs: List<Int>) -> Option<List<Int>> { List.insert(xs, 0, 1) }
"#,
        r#"
use std.collections.iter as Iter
fn bad<C>(xs: Iter<Int>, builder: C) -> Result<List<Int>, CollectError>
where C: Collector<Int, CollectOutcome<List<Int>>> {
  Iter.collect(xs, builder, 10)
}
"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "{source}");
    }
}

#[test]
fn iter_collect_rejects_a_mismatched_collector_error() {
    let report = check(
        r#"
use std.collections.iter as Iter
type LocalError = new Diagnostic
type BadCollector = new Int

impl IntoDiagnostic<LocalError> for LocalError {
  fn into_diagnostic(LocalError(value): LocalError) -> Diagnostic = value
}
impl Collector<Int, CollectOutcome<List<Int>>> for BadCollector {
  type Error = LocalError
  fn create() -> BadCollector = BadCollector(0)
  fn with_capacity(capacity: Int) -> BadCollector !{mem} = BadCollector(capacity)
  fn push(self: BadCollector, value: Int) -> Result<Unit, LocalError> !{mut} = Ok(())
  fn reserve(self: BadCollector, additional: Int) -> Result<Unit, LocalError> !{mut, mem} = Ok(())
  fn finish(self: BadCollector) -> CollectOutcome<List<Int>> = Collector.finish(self)
  fn into_inner(self: BadCollector) -> CollectOutcome<List<Int>> = Collector.into_inner(self)
}
fn bad(xs: Iter<Int>) -> Result<CollectOutcome<List<Int>>, CollectError> {
  Iter.collect(xs, BadCollector(0), 10)
}
"#,
    );
    assert!(
        report.violations.iter().any(|violation| {
            violation.code == "type.mismatch"
                && violation
                    .notes
                    .iter()
                    .any(|note| note.message.contains("Collector::Error = CollectError"))
        }),
        "{:?}",
        report.violations
    );
}

#[test]
fn bounds_error_cannot_be_constructed_from_a_record_literal() {
    let report = check(
        r#"
fn bad() -> BoundsError {
  { kind: BoundsErrorKind.NegativeIndex, index: -1, length: 0, message: "forged" }
}
"#,
    );
    assert!(!report.violations.is_empty());
}
