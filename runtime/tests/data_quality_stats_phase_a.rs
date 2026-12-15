#[cfg(feature = "metrics")]
use reml_runtime::data::as_metric;
use reml_runtime::data::{
    auto_fix_quality_issues, infer_schema, update_stats, ColumnStats, DataQualityRule,
    QualitySeverity, QualityViolation,
};
use serde_json::json;

#[test]
fn infer_schema_empty_samples_returns_contract_diagnostic() {
    let err = infer_schema("Empty", std::iter::empty()).expect_err("must fail");
    assert_eq!(err.code, "data.infer.empty_samples");
    assert_eq!(err.domain, "data");
}

#[test]
fn auto_fix_quality_issues_without_fixer_returns_violation_error() {
    let rule = DataQualityRule::new(
        "non_empty",
        "must not be empty",
        QualitySeverity::Error,
        |value: &String| {
            if value.is_empty() {
                Err(QualityViolation::new("data.text.empty", "empty value"))
            } else {
                Ok(())
            }
        },
    );
    let err = auto_fix_quality_issues(String::new(), &[rule]).expect_err("must fail");
    assert_eq!(err.code, "data.quality.violation");
}

#[test]
fn update_stats_aggregates_numeric_values() {
    let stats = update_stats(
        ColumnStats::zero(),
        vec![json!(1.0), json!(2.0), json!(3.0), json!(4.0)],
    )
    .expect("stats update should succeed");
    assert_eq!(stats.count, 4);
    assert_eq!(stats.min, Some(1.0));
    assert_eq!(stats.max, Some(4.0));
    assert_eq!(stats.mean, Some(2.5));
    assert!(!stats.histogram.is_empty());
}

#[cfg(feature = "metrics")]
#[test]
fn as_metric_with_metrics_feature_emits_metric_points() {
    use reml_runtime::diagnostics::MetricValue;

    let stats = ColumnStats {
        count: 8,
        distinct: Some(3),
        mean: Some(2.0),
        ..ColumnStats::zero()
    };
    let metrics = as_metric(stats);
    assert!(!metrics.is_empty());
    assert!(metrics.iter().any(|p| p.name == "data.stats.count"));
    let count = metrics
        .iter()
        .find(|p| p.name == "data.stats.count")
        .expect("count metric must exist");
    match count.value {
        MetricValue::Float(value) => assert!((value - 8.0).abs() < f64::EPSILON),
        _ => panic!("count metric must be float"),
    }
}
