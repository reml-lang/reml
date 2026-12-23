use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};
use std::fs;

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
fn std_math_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
fn numeric_contract(
  samples_for_mean: Iter<float>,
  samples_for_variance: Iter<float>,
  samples_for_percentile: Iter<float>
) -> float {
  let rounded: float = std.math.round_to(12.345, 2)
  let truncated: float = std.math.truncate_to(12.349, 2)
  let clamped: float = std.math.clamp(2.5, 0.0, 2.0)
  let _: Option<float> = std.math.z_score(50.0, 40.0, 5.0)
  let _: Result<float, StatisticsError> = std.math.mean(samples_for_mean)
  let _: Result<float, StatisticsError> = std.math.variance(samples_for_variance)
  let _: Option<float> = std.math.percentile(samples_for_percentile, 0.5)
  rounded + truncated + clamped
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.math binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_statistics_error_types_are_registered() {
    let report = typecheck_source(
        r#"
fn keep_statistics_error(error: StatisticsError) -> StatisticsError = error

fn keep_statistics_error_kind(kind: StatisticsErrorKind) -> StatisticsErrorKind = kind
"#,
    );

    assert!(
        report.violations.is_empty(),
        "StatisticsError / StatisticsErrorKind type surfaceで違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_z_score_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
fn z_score_contract() {
  let ok: Option<float> = std.math.z_score(50.0, 40.0, 5.0)
  let invalid: Option<float> = std.math.z_score(1.0, 0.0, 0.0)
  let richer_invalid: Option<float> = std.math.z_score(1.0, 0.0, 0.0 - 10.0)
  let _ = (ok, invalid, richer_invalid)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.math.z_score binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_rolling_average_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.iter as Iter
use std.collections.list as List

fn samples() -> Iter<float> {
  List.iter(
    List.push_back(
      List.push_back(
        List.push_back(
          List.push_back(List.empty(), 1.0),
          2.0
        ),
        3.0
      ),
      4.0
    )
  )
}

fn rolling_average_contract() {
  let averaged: Iter<float> = std.math.rolling_average(3, samples())
  let _: Result<CollectOutcome<List<float>>, CollectError> = Iter.collect_list(averaged)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.math.rolling_average binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_quantiles_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.list as List

fn percentile_points() -> List<float> {
  List.push_back(List.push_back(List.empty(), 0.5), 0.75)
}

fn quantile_contract(samples: Iter<float>) {
  let _ = std.math.quantiles(samples, percentile_points())
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.math.quantiles binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_histogram_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.list as List

fn sample_values() -> Iter<float> {
  List.iter(
    List.push_back(
      List.push_back(List.empty(), 1.0),
      12.0
    )
  )
}

fn buckets() -> List<HistogramBucket> {
  List.push_back(
    List.push_back(
      List.empty(),
      { label: "low", min: 0.0, max: 10.0 }
    ),
    { label: "high", min: 10.0, max: 20.0 }
  )
}

fn histogram_contract() {
  let _: Result<List<HistogramBucketState>, Diagnostic> =
    std.math.histogram(sample_values(), buckets())
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.math.histogram binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_correlation_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.list as List

fn x_values() -> Iter<float> {
  List.iter(
    List.push_back(
      List.push_back(List.empty(), 1.0),
      2.0
    )
  )
}

fn y_values() -> Iter<float> {
  List.iter(
    List.push_back(
      List.push_back(List.empty(), 2.0),
      4.0
    )
  )
}

fn correlation_contract() {
  let _ = std.math.correlation(x_values(), y_values())
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.math.correlation binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_linear_regression_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.list as List

fn points() -> Iter<(float, float)> {
  List.iter(
    List.push_back(
      List.push_back(
        List.push_back(List.empty(), (1.0, 2.0)),
        (2.0, 4.0)
      ),
      (3.0, 6.1)
    )
  )
}

fn regression_contract() {
  let _ = std.math.linear_regression(points())
}

"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.math.linear_regression binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_operation_generated_record_fields_are_readable() {
    let report = typecheck_source(
        r#"
fn bucket_label(state: HistogramBucketState) -> string { state.bucket.label }
fn bucket_count(state: HistogramBucketState) -> uint { state.count }
fn bucket_sum(state: HistogramBucketState) -> Option<float> { state.sum }
fn model_slope(model: LinearModel) -> float { model.slope }
fn model_intercept(model: LinearModel) -> float { model.intercept }
fn model_r_squared(model: LinearModel) -> float { model.r_squared }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn std_math_operation_generated_records_cannot_be_forged() {
    for source in [
        r#"
fn invalid() -> HistogramBucketState {
  { bucket: { label: "forged", min: 0.0, max: 1.0 }, count: 0, sum: None }
}
"#,
        r#"
fn invalid() -> LinearModel {
  { slope: 1.0, intercept: 0.0, r_squared: 1.0 }
}
"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "type.mismatch"),
            "operation-generated math recordを偽造できないこと: {:?}",
            report.violations
        );
    }
}

#[test]
fn std_math_practical_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_math/base_numeric/canonical.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std_math practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_z_score_runtime_smoke_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/runtime_smoke/std-canonical-math-z-score-smoke.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.math.z_score runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_z_score_invalid_runtime_smoke_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-math-z-score-invalid-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.math.z_score invalid runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_rolling_average_runtime_smoke_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-math-rolling-average-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.math.rolling_average runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_math_lifecycle_field_projection_runtime_smoke_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/runtime_smoke/std-canonical-math-lifecycle-smoke.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "math State / LinearModel field projection smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn p50_math_test_first_aot_smoke_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/p50-math-portable-test-first-aot-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "P50 std.math test-first AOT smokeで違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn first_math_batch_rejects_invalid_argument_types() {
    for source in [
        "fn invalid() -> float { std.math.clamp(1, 0.0, 2.0) }",
        "fn invalid(values: Iter<float>) { let _ = std.math.percentile(values, true) }",
        "fn invalid(values: Iter<float>) { let _ = std.math.rolling_average(1.0, values) }",
        "fn invalid() -> float { std.math.round_to(1.0, false) }",
    ] {
        let report = typecheck_source(source);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "type.mismatch"),
            "不正なstd.math concrete引数を拒否すること: {:?}",
            report.violations
        );
    }
}

#[test]
fn p50_math_test_second_aot_smoke_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/p50-math-portable-test-second-aot-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "P50 std.math test-second AOT smokeで違反が出ないこと: {:?}",
        report.violations
    );
}

#[test]
fn second_math_batch_rejects_invalid_argument_types() {
    for source in [
        "fn invalid() -> float { std.math.truncate_to(1, 2) }",
        "fn invalid() -> float { std.math.truncate_to(1.0, 2.0) }",
        "fn invalid() -> Option<float> { std.math.z_score(1.0, 0, 1.0) }",
    ] {
        let report = typecheck_source(source);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "type.mismatch"),
            "不正なstd.math test-second引数を拒否すること: {:?}",
            report.violations
        );
    }
}
