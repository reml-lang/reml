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
fn std_iter_spec_signatures_are_typechecked() {
    let report = typecheck_source(
        r#"
use base.builtin.iter as Iter
use std.collections.iter as StdIter

fn map_filter(xs: Iter<int>) -> Iter<int> {
  xs
    |> Iter.map(x => x + 1)
    |> Iter.filter(x => x > 0)
    |> Iter.drop(1)
    |> Iter.take(2)
}

fn flatten(xss: Iter<Iter<int>>) -> Iter<int> {
  Iter.flat_map(xss, inner => inner)
}

fn zip_pairs(xs: Iter<int>, ys: Iter<int>) -> Iter<(int, int)> {
  Iter.zip(xs, ys)
}

fn collect_all(xs: Iter<int>) -> Result<CollectOutcome<List<int>>, CollectError> {
  Iter.collect_list(xs)
}

fn collect_buffer(xs: Iter<int>) -> Result<CollectOutcome<Buffer<int>>, CollectError> {
  Iter.collect_buffer(xs)
}

fn collect_set(xs: Iter<int>) -> Result<CollectOutcome<Set<int>>, CollectError> {
  StdIter.collect_set(xs)
}

fn collect_map(xs: Iter<(int, int)>) -> Result<CollectOutcome<Map<int, int>>, CollectError> {
  Iter.collect_map(xs)
}

fn collect_table(xs: Iter<(int, int)>) -> Result<CollectOutcome<Table<int, int>>, CollectError> {
  StdIter.collect_table(xs)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "base.builtin.iter 仕様シグネチャで違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_iter_try_fold_failure_path_is_typechecked() {
    let report = typecheck_source(
        r#"
use base.builtin.iter as Iter

fn sum_until_error(xs: Iter<int>) -> Result<int, string> {
  Iter.try_fold(xs, 0, (acc, x) => if x > 10 then Err("too_large") else Ok(acc + x))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "try_fold の失敗経路を含むシグネチャが型検査を通ること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_iter_try_collect_rejects_non_result_iter() {
    let report = typecheck_source(
        r#"
use base.builtin.iter as Iter

fn invalid_try_collect<C>(
  xs: Iter<int>,
  builder: C
) -> Result<CollectOutcome<Vec<int>>, CollectFailure<TryCollectError<string, via(Collector<int, CollectOutcome<Vec<int>>> for C)::Error>>>
where C: Collector<int, CollectOutcome<Vec<int>>> {
  Iter.try_collect(xs, builder)
}
"#,
    );

    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "Result 非包含 Iter を try_collect に渡すと type.mismatch になること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_iter_first_gate_representative_pipeline_is_typechecked() {
    let report = typecheck_source(
        r#"
use base.builtin.iter as Iter
use base.builtin.list as List

fn labels() -> List<string> {
  let values = List.empty()
  let values = List.push_back(values, "four")
  List.push_back(values, "five")
}

fn window(xs: List<int>) -> Result<CollectOutcome<List<int>>, CollectError> {
  let iter0 = List.iter(xs)
  let iter1 = Iter.map(iter0, x => x + 1)
  let iter2 = Iter.filter(iter1, x => x > 2)
  let iter3 = Iter.drop(iter2, 1)
  let iter4 = Iter.take(iter3, 2)
  Iter.collect_list(iter4)
}

fn zipped(xs: List<int>) -> Result<CollectOutcome<List<(int, string)>>, CollectError> {
  let iter0 = List.iter(xs)
  let iter1 = Iter.map(iter0, x => x + 1)
  let iter2 = Iter.filter(iter1, x => x > 2)
  let iter3 = Iter.drop(iter2, 1)
  let iter4 = Iter.take(iter3, 2)
  Iter.collect_list(Iter.zip(iter4, List.iter(labels())))
}

fn total(xs: List<int>) -> Result<int, string> {
  Iter.try_fold(List.iter(xs), 0, (acc, x) => Ok(acc + x))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "base.builtin.iter first gate representative の pipeline で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
