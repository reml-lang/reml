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
use base.builtin.iter as Iter
use std.collections.iter as StdIter
use base.builtin.list as List

type LocalCollector = new int
impl Collector<int, CollectOutcome<List<int>>> for LocalCollector {
  type Error = CollectError
  fn create() -> LocalCollector = LocalCollector(0)
  fn with_capacity(capacity: int) -> LocalCollector !{mem} = LocalCollector(capacity)
  fn push(self: LocalCollector, value: int) -> Result<Unit, CollectError> !{write} = Ok(())
  fn reserve(self: LocalCollector, additional: int) -> Result<Unit, CollectError> !{write, mem} = Ok(())
  fn finish(self: LocalCollector) -> CollectOutcome<List<int>> = Collector.finish(self)
  fn into_inner(self: LocalCollector) -> CollectOutcome<List<int>> = Collector.into_inner(self)
}

fn all(xs: Iter<int>, pred: (int) -> bool) -> bool { Iter.all(xs, pred) }
fn any(xs: Iter<int>, pred: (int) -> bool) -> bool { Iter.any(xs, pred) }
fn find(xs: Iter<int>, pred: (int) -> bool) -> Option<int> { Iter.find(xs, pred) }
fn chunks(xs: Iter<int>) -> Result<Iter<List<int>>, CollectError> { StdIter.chunks(xs, 3) }
fn windows(xs: Iter<int>) -> Result<Iter<List<int>>, CollectError> { StdIter.windows(xs, 2) }
fn collect<C>(
  xs: Iter<int>,
  builder: C
) -> Result<CollectOutcome<List<int>>, CollectError>
where C: Collector<int, CollectOutcome<List<int>>> {
  Iter.collect(xs, builder, 128)
}
fn from_iter(xs: Iter<int>) -> Result<List<int>, CollectError> { List.from_iter(xs) }
fn insert(xs: List<int>) -> Result<List<int>, BoundsError> { List.insert(xs, 0, 42) }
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
                    "base.builtin.iter.collect",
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
fn index(value: BoundsError) -> int { value.index }
fn length(value: BoundsError) -> int { value.length }
fn message(value: BoundsError) -> string { value.message }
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
use std.collections.iter as StdIter
fn bad(xs: Iter<int>) -> Iter<List<int>> { StdIter.chunks(xs, 2) }
"#,
        r#"
use base.builtin.list as List
fn bad(xs: List<int>) -> Option<List<int>> { List.insert(xs, 0, 1) }
"#,
        r#"
use base.builtin.iter as Iter
fn bad<C>(xs: Iter<int>, builder: C) -> Result<List<int>, CollectError>
where C: Collector<int, CollectOutcome<List<int>>> {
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
use base.builtin.iter as Iter
type LocalError = new Diagnostic
type BadCollector = new int

impl IntoDiagnostic<LocalError> for LocalError {
  fn into_diagnostic(LocalError(value): LocalError) -> Diagnostic = value
}
impl Collector<int, CollectOutcome<List<int>>> for BadCollector {
  type Error = LocalError
  fn create() -> BadCollector = BadCollector(0)
  fn with_capacity(capacity: int) -> BadCollector !{mem} = BadCollector(capacity)
  fn push(self: BadCollector, value: int) -> Result<Unit, LocalError> !{write} = Ok(())
  fn reserve(self: BadCollector, additional: int) -> Result<Unit, LocalError> !{write, mem} = Ok(())
  fn finish(self: BadCollector) -> CollectOutcome<List<int>> = Collector.finish(self)
  fn into_inner(self: BadCollector) -> CollectOutcome<List<int>> = Collector.into_inner(self)
}
fn bad(xs: Iter<int>) -> Result<CollectOutcome<List<int>>, CollectError> {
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
