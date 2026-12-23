use reml_api_ids::StdApiId;
use reml_frontend::parser::ast::{LiteralKind, Module};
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
fn eight_collection_apis_in_slice_002_typecheck() {
    let source = r#"
use std.collections.iter as Iter
use std.collections.list as List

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

fn map(xs: Iter<int>) -> Iter<string> { Iter.map(xs, |x| "value") }
fn take(xs: Iter<int>) -> Iter<int> { Iter.take(xs, -1) }
fn fold(xs: Iter<int>) -> Result<int, string> {
  Iter.try_fold(xs, 0, |acc, x| if x < 0 then Err("negative") else Ok(acc + x))
}
fn zip(xs: Iter<int>, ys: Iter<string>) -> Iter<(int, string)> { Iter.zip(xs, ys) }
fn any(xs: List<int>) -> bool { List.any(xs, |x| x == 2) }
fn append(xs: List<int>, ys: List<int>) -> List<int> { List.append(xs, ys) }
fn contains(xs: List<int>) -> bool { List.contains(xs, 2) }
fn collect(
  xs: Iter<Result<int, string>>,
  builder: LocalCollector
) -> Result<CollectOutcome<List<int>>, CollectFailure<TryCollectError<string, CollectError>>> {
  Iter.try_collect(xs, builder)
}
"#;
    let report = check(source);
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let function = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "collect")
        .expect("collect MIR");
    let call = function
        .exprs
        .iter()
        .find(|expr| {
            expr.std_api_id
                == Some(StdApiId::from_canonical_path(
                    "std.collections.iter.try_collect",
                ))
                && matches!(expr.kind, MirExprKind::Call { .. })
        })
        .expect("try_collect call");
    let MirExprKind::Call { args, .. } = &call.kind else {
        panic!("try_collect must remain a call");
    };
    let [_, _, push, finish, audit] = args.as_slice() else {
        panic!("実装のpush、finish、監査モードを渡す: {args:?}");
    };
    let argument = |id| {
        &function
            .exprs
            .iter()
            .find(|expr| expr.id == id)
            .expect("MIR呼び出しの引数")
            .kind
    };
    for (id, suffix) in [
        (*push, "__LocalCollector__push"),
        (*finish, "__LocalCollector__finish"),
    ] {
        assert!(
            matches!(argument(id), MirExprKind::Identifier { ident } if ident.name.ends_with(suffix)),
            "{:?}",
            argument(id)
        );
    }
    assert!(matches!(
        argument(*audit),
        MirExprKind::Literal(literal) if matches!(literal.value, LiteralKind::Int { value: 1, .. })
    ));
    let wrong_error = source.replace(
        "TryCollectError<string, CollectError>",
        "TryCollectError<string, bool>",
    );
    let rejected = check(&wrong_error);
    assert!(
        rejected
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "{:?}",
        rejected.violations
    );
}

#[test]
fn iter_take_rejects_a_float_count() {
    let report = check(
        r#"
use std.collections.iter as Iter
fn bad(xs: Iter<int>) -> Iter<int> { Iter.take(xs, 1.5) }
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "type.mismatch"));
}
