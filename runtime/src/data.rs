//! Connects the native-independent data provider to runtime diagnostics.

pub use reml_runtime_core::data::{
    auto_fix_quality_issues, infer_schema, merge_stats, update_stats, ChangeEntry, ChangeOperation,
    ChangeSet, ChangeSeverity, ChangeSummary, ColumnStats, DataError, DataQualityRule, Field,
    FieldAttribute, FieldBuilder, HistogramBucket, QualityError, QualityFinding, QualityReport,
    QualitySeverity, QualityViolation, Schema, SchemaBuilder, SchemaDataType, SchemaDiff,
    SchemaVersion, ValidationRule, ValidationRuleBuilder, ValidationRuleKind,
    ValidationRuleSeverity,
};
pub use reml_runtime_core::data::{change_set, json, quality_stats, schema, schema_mapping};

#[cfg(not(feature = "metrics"))]
pub use reml_runtime_core::data::{as_metric, ColumnMetricPoint};

/// With the runtime's `metrics` feature, returns the canonical diagnostic type.
#[cfg(feature = "metrics")]
pub type ColumnMetricPoint = crate::diagnostics::MetricPoint;

/// Adapter for the runtime's `metrics` feature.
#[cfg(feature = "metrics")]
pub fn as_metric(points: ColumnStats) -> Vec<ColumnMetricPoint> {
    use crate::diagnostics::metric_point;

    let mut out =
        vec![metric_point("data.stats.count", points.count as f64).with_tag("source", "data")];
    for (name, value) in [
        ("distinct", points.distinct.map(|value| value as f64)),
        ("min", points.min),
        ("max", points.max),
        ("mean", points.mean),
        ("stddev", points.stddev),
    ] {
        if let Some(value) = value {
            out.push(metric_point(format!("data.stats.{name}"), value).with_tag("source", "data"));
        }
    }
    out
}

#[cfg(feature = "metrics")]
impl From<crate::diagnostics::Diagnostic> for DataError {
    fn from(diagnostic: crate::diagnostics::Diagnostic) -> Self {
        Self::from_diagnostic_payload(diagnostic)
    }
}
