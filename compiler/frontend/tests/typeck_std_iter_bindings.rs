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
use std.collections.iter as Iter

fn map_filter(xs: Iter<Int>) -> Iter<Int> {
  xs
    |> Iter.map(|x| x + 1)
    |> Iter.filter(|x| x > 0)
    |> Iter.drop(1)
    |> Iter.take(2)
}

fn flatten(xss: Iter<Iter<Int>>) -> Iter<Int> {
  Iter.flat_map(xss, |inner| inner)
}

fn zip_pairs(xs: Iter<Int>, ys: Iter<Int>) -> Iter<(Int, Int)> {
  Iter.zip(xs, ys)
}

fn collect_all(xs: Iter<Int>) -> Result<CollectOutcome<List<Int>>, CollectError> {
  Iter.collect_list(xs)
}

fn collect_buffer(xs: Iter<Int>) -> Result<CollectOutcome<Buffer<Int>>, CollectError> {
  Iter.collect_buffer(xs)
}

fn collect_set(xs: Iter<Int>) -> Result<CollectOutcome<Set<Int>>, CollectError> {
  Iter.collect_set(xs)
}

fn collect_map(xs: Iter<(Int, Int)>) -> Result<CollectOutcome<Map<Int, Int>>, CollectError> {
  Iter.collect_map(xs)
}

fn collect_table(xs: Iter<(Int, Int)>) -> Result<CollectOutcome<Table<Int, Int>>, CollectError> {
  Iter.collect_table(xs)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.collections.iter 仕様シグネチャで違反が出ないこと: {:?}",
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
use std.collections.iter as Iter

fn sum_until_error(xs: Iter<Int>) -> Result<Int, Str> {
  Iter.try_fold(xs, 0, |acc, x| if x > 10 then Err("too_large") else Ok(acc + x))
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
use std.collections.iter as Iter

fn invalid_try_collect<C>(
  xs: Iter<Int>,
  builder: C
) -> Result<CollectOutcome<Vec<Int>>, CollectFailure<TryCollectError<Str, via(Collector<Int, CollectOutcome<Vec<Int>>> for C)::Error>>>
where C: Collector<Int, CollectOutcome<Vec<Int>>> {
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
use std.collections.iter as Iter
use std.collections.list as List

fn labels() -> List<Str> {
  let values = List.empty()
  let values = List.push_back(values, "four")
  List.push_back(values, "five")
}

fn window(xs: List<Int>) -> Result<CollectOutcome<List<Int>>, CollectError> {
  let iter0 = List.iter(xs)
  let iter1 = Iter.map(iter0, |x| x + 1)
  let iter2 = Iter.filter(iter1, |x| x > 2)
  let iter3 = Iter.drop(iter2, 1)
  let iter4 = Iter.take(iter3, 2)
  Iter.collect_list(iter4)
}

fn zipped(xs: List<Int>) -> Result<CollectOutcome<List<(Int, Str)>>, CollectError> {
  let iter0 = List.iter(xs)
  let iter1 = Iter.map(iter0, |x| x + 1)
  let iter2 = Iter.filter(iter1, |x| x > 2)
  let iter3 = Iter.drop(iter2, 1)
  let iter4 = Iter.take(iter3, 2)
  Iter.collect_list(Iter.zip(iter4, List.iter(labels())))
}

fn total(xs: List<Int>) -> Result<Int, Str> {
  Iter.try_fold(List.iter(xs), 0, |acc, x| Ok(acc + x))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.collections.iter first gate representative の pipeline で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
