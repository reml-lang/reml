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
fn try_collect_accepts_qualified_name_and_generic_result() {
    let source = r#"
use std.collections.iter as Iter

fn retained<C>(
  xs: Iter<Result<Int, Str>>,
  builder: C
) -> Result<CollectOutcome<Vec<Int>>, CollectFailure<TryCollectError<Str, via(Collector<Int, CollectOutcome<Vec<Int>>> for C)::Error>>>
where C: Collector<Int, CollectOutcome<Vec<Int>>> {
  Iter.try_collect(xs, builder)
}
"#;
    let report = check(source);
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let fixed_error = source.replace(
        "via(Collector<Int, CollectOutcome<Vec<Int>>> for C)::Error",
        "CollectError",
    );
    assert!(check(&fixed_error)
        .violations
        .iter()
        .any(|violation| violation.code == "type.mismatch"));
}

#[test]
fn try_collect_is_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn shallow<C>(
  xs: Iter<Result<Int, Str>>,
  builder: C
) -> Result<CollectOutcome<Vec<Int>>, CollectFailure<TryCollectError<Str, via(Collector<Int, CollectOutcome<Vec<Int>>> for C)::Error>>>
where C: Collector<Int, CollectOutcome<Vec<Int>>> {
  try_collect(xs, builder)
}
"#,
    );
    assert!(!report.violations.is_empty());
}
