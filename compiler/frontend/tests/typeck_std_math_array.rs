//! `std.math.array` の型検査。引数の型、型の条件、渡す関数の効果を確かめる。
use reml_api_ids::StdApiId;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

#[test]
fn every_operation_checks_with_its_types() {
    let report = check(
        r#"use std.math.array as Array
fn broadcast(left: NdArray<float>, right: NdArray<float>) -> Result<(NdArray<float>, NdArray<float>), ShapeError> { Array.broadcast(left, right) }
fn correlation(left: NdArray<float>, right: NdArray<float>, options: StatsOptions) -> Result<float, StatsError> { Array.correlation(left, right, options) }
fn map(values: NdArray<float>, f: (float) -> string) -> Result<NdArray<string>, StatsError> { Array.map(values, f) }
fn mean(values: NdArray<float>, options: StatsOptions) -> Result<float, StatsError> { Array.mean(values, options) }
fn quantile(values: NdArray<float>, probability: float, method: QuantileMethod) -> Result<float, StatsError> { Array.quantile(values, probability, method) }
fn reduce(values: NdArray<float>, reducer: Reducer<float, int>) -> Result<int, StatsError> { Array.reduce(values, reducer) }
fn variance(values: NdArray<float>, options: VarianceOptions) -> Result<float, StatsError> { Array.variance(values, options) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.math.array.broadcast",
        "std.math.array.correlation",
        "std.math.array.map",
        "std.math.array.mean",
        "std.math.array.quantile",
        "std.math.array.reduce",
        "std.math.array.variance",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}にStdApiIdが必要"
        );
    }
}

#[test]
fn options_and_element_types_are_checked() {
    for body in [
        "fn bad(values: NdArray<float>) -> Result<float, StatsError> { Array.mean(values) }",
        "fn bad(values: NdArray<float>) -> Result<float, StatsError> { Array.variance(values) }",
        "fn bad(values: NdArray<float>, options: StatsOptions) -> Result<float, StatsError> { Array.variance(values, options) }",
        "fn bad(values: NdArray<string>, options: StatsOptions) -> Result<string, StatsError> { Array.mean(values, options) }",
        "fn bad(values: [float; 2], options: StatsOptions) -> Result<float, StatsError> { Array.mean(values, options) }",
    ] {
        let report = check(&format!("use std.math.array as Array\n{body}\n"));
        assert!(!report.is_success(), "{body}");
    }
}

#[test]
fn old_names_point_to_their_replacements() {
    for (old, new) in [
        ("official.math.array.broadcast", "std.math.array.broadcast"),
        ("official.math.mean", "std.math.array.mean"),
    ] {
        assert_eq!(
            reml_contracts::stdlib_api::moved_library_path(old).as_deref(),
            Some(new)
        );
    }
}
