//! Phase A schema inference, quality validation, and statistics for `std.encode.schema.*`.
//!
//! Implements the required and extended schema APIs in the
//! [encoding specification](../../../../libraries/std/encode/reference.md) while preserving
//! the public `SchemaBuilder` API.
//! The `std.encode.json` compatibility API and native exports are implemented separately.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ensure::{DiagnosticSeverity, GuardDiagnostic};

use super::schema::{Field, Schema, SchemaDataType};

const DATA_DOMAIN: &str = "data";
const DATA_INFER_EMPTY_CODE: &str = "data.infer.empty_samples";
const DATA_INFER_ROOT_CODE: &str = "data.infer.non_object_sample";
const DATA_STATS_INVALID_BUCKET_CODE: &str = "data.stats.invalid_bucket";
const DATA_QUALITY_VIOLATION_CODE: &str = "data.quality.violation";
const DATA_QUALITY_AUTOFIX_FAILED_CODE: &str = "data.quality.autofix_failed";

type DataDiagnosticResult<T> = Result<T, Box<GuardDiagnostic>>;

fn guard_diagnostic(code: &'static str, message: impl Into<String>) -> GuardDiagnostic {
    GuardDiagnostic {
        code,
        domain: DATA_DOMAIN,
        severity: DiagnosticSeverity::Error,
        message: message.into(),
        notes: Vec::new(),
        extensions: Map::new(),
        audit_metadata: Map::new(),
    }
}

/// Severity of a data quality rule.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum QualitySeverity {
    #[default]
    Info,
    Warning,
    Error,
    Critical,
}

/// A data quality violation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QualityViolation {
    /// Violation code.
    pub code: String,
    /// Violation message.
    pub message: String,
}

impl QualityViolation {
    /// Creates a violation.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Details of a failed automatic quality fix.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QualityError {
    /// Name of the rule whose fix failed.
    pub rule: String,
    /// Reason for the failure.
    pub message: String,
    /// Diagnostic code.
    pub code: &'static str,
}

/// Opaque runtime representation of `std.encode.DataError`.
///
/// The public ABI keeps the internal `Diagnostic` layout private. This type
/// normalizes quality errors without loss of information.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataError {
    source: String,
    payload: Value,
}

impl DataError {
    /// Returns the source category of the error.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Borrows the versioned payload retained without loss of information.
    pub fn payload(&self) -> &Value {
        &self.payload
    }
}

impl DataError {
    /// Stores a consumer-specific diagnostic as a JSON payload.
    pub fn from_diagnostic_payload(diagnostic: impl Serialize) -> Self {
        Self {
            source: "diagnostic".into(),
            payload: serde_json::to_value(diagnostic)
                .expect("Diagnostic serialization is infallible for JSON-compatible fields"),
        }
    }
}

impl From<QualityError> for DataError {
    fn from(error: QualityError) -> Self {
        Self {
            source: "quality_error".into(),
            payload: serde_json::json!({
                "schema_version": "reml.std.encode.data-error/1",
                "code": error.code,
                "message": error.message,
                "rule": error.rule,
            }),
        }
    }
}

impl From<QualityViolation> for DataError {
    fn from(violation: QualityViolation) -> Self {
        Self {
            source: "quality_violation".into(),
            payload: serde_json::json!({
                "schema_version": "reml.std.encode.data-error/1",
                "code": DATA_QUALITY_VIOLATION_CODE,
                "message": violation.message,
                "violation_code": violation.code,
            }),
        }
    }
}

/// One data quality finding.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QualityFinding {
    /// Name of the rule.
    pub rule: String,
    /// Severity of the finding.
    pub severity: QualitySeverity,
    /// Violation code.
    pub code: String,
    /// Display message.
    pub message: String,
    /// Whether the issue was fixed automatically.
    pub auto_fixed: bool,
}

/// Data quality report.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QualityReport {
    /// Number of rules evaluated.
    pub checked: usize,
    /// Number of violations.
    pub violations: usize,
    /// Highest severity.
    pub severity_max: QualitySeverity,
    /// Finding details.
    pub findings: Vec<QualityFinding>,
}

impl QualityReport {
    fn empty() -> Self {
        Self {
            checked: 0,
            violations: 0,
            severity_max: QualitySeverity::Info,
            findings: Vec::new(),
        }
    }
}

type ValidatorFn<T> = dyn Fn(&T) -> Result<(), QualityViolation> + Send + Sync;
type AutoFixFn<T> = dyn Fn(T) -> Result<T, QualityError> + Send + Sync;

/// Data quality validation rule.
pub struct DataQualityRule<T> {
    /// Rule name.
    pub name: String,
    /// Additional description.
    pub description: String,
    /// Severity assigned to violations of this rule.
    pub severity: QualitySeverity,
    validator: Box<ValidatorFn<T>>,
    auto_fix: Option<Box<AutoFixFn<T>>>,
}

impl<T> DataQualityRule<T> {
    /// Builds a rule from a validation function.
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        severity: QualitySeverity,
        validator: impl Fn(&T) -> Result<(), QualityViolation> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            severity,
            validator: Box::new(validator),
            auto_fix: None,
        }
    }

    /// Attaches an automatic fix function.
    pub fn with_auto_fix(
        mut self,
        fix: impl Fn(T) -> Result<T, QualityError> + Send + Sync + 'static,
    ) -> Self {
        self.auto_fix = Some(Box::new(fix));
        self
    }
}

/// Histogram bucket.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistogramBucket {
    /// Display label.
    pub label: String,
    /// Lower bound.
    pub min: f64,
    /// Upper bound.
    pub max: f64,
    /// Count.
    pub count: u64,
}

/// Minimal representation of column statistics.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ColumnStats {
    /// Total number of observations.
    pub count: u64,
    /// Number of distinct values.
    pub distinct: Option<u64>,
    /// Minimum value.
    pub min: Option<f64>,
    /// Maximum value.
    pub max: Option<f64>,
    /// Mean.
    pub mean: Option<f64>,
    /// Standard deviation.
    pub stddev: Option<f64>,
    /// Percentiles.
    #[serde(default)]
    pub percentiles: BTreeMap<String, f64>,
    /// Histogram.
    #[serde(default)]
    pub histogram: Vec<HistogramBucket>,
    /// Last update time as an RFC 3339 string.
    pub last_updated: Option<String>,
}

impl ColumnStats {
    /// Returns empty statistics.
    pub fn zero() -> Self {
        Self {
            count: 0,
            distinct: Some(0),
            min: None,
            max: None,
            mean: None,
            stddev: None,
            percentiles: BTreeMap::new(),
            histogram: Vec::new(),
            last_updated: None,
        }
    }
}

fn build_histogram(values: &[f64], buckets: usize) -> Vec<HistogramBucket> {
    if values.is_empty() || buckets == 0 {
        return Vec::new();
    }
    let min = values.iter().fold(f64::INFINITY, |acc, v| acc.min(*v));
    let max = values.iter().fold(f64::NEG_INFINITY, |acc, v| acc.max(*v));
    let width = ((max - min) / buckets as f64).max(f64::EPSILON);

    let mut counts = vec![0_u64; buckets];
    for value in values {
        let mut idx = ((value - min) / width) as usize;
        if idx >= buckets {
            idx = buckets - 1;
        }
        counts[idx] += 1;
    }

    (0..buckets)
        .map(|idx| {
            let lower = min + width * idx as f64;
            let upper = if idx == buckets - 1 {
                max
            } else {
                min + width * (idx as f64 + 1.0)
            };
            HistogramBucket {
                label: format!("bucket_{idx}"),
                min: lower,
                max: upper,
                count: counts[idx],
            }
        })
        .collect()
}

fn histogram_has_duplicate_bucket(histogram: &[HistogramBucket]) -> bool {
    let mut seen = BTreeSet::new();
    histogram.iter().any(|bucket| {
        !seen.insert((
            bucket.label.clone(),
            bucket.min.to_bits(),
            bucket.max.to_bits(),
        ))
    })
}

fn infer_data_type(value: &Value) -> SchemaDataType {
    match value {
        Value::Null => SchemaDataType::Any,
        Value::Bool(_) => SchemaDataType::Boolean,
        Value::Number(number) => {
            if number.is_i64() || number.is_u64() {
                SchemaDataType::Integer
            } else {
                SchemaDataType::Number
            }
        }
        Value::String(_) => SchemaDataType::String,
        Value::Array(values) => {
            let item = values
                .iter()
                .map(infer_data_type)
                .reduce(merge_data_types)
                .unwrap_or(SchemaDataType::Any);
            SchemaDataType::list(item)
        }
        Value::Object(map) => {
            let mut fields = BTreeMap::new();
            for (name, value) in map {
                fields.insert(
                    name.clone(),
                    Field::builder(name, infer_data_type(value)).finish(),
                );
            }
            SchemaDataType::Object { fields }
        }
    }
}

fn merge_data_types(left: SchemaDataType, right: SchemaDataType) -> SchemaDataType {
    match (left, right) {
        (SchemaDataType::Any, other) | (other, SchemaDataType::Any) => other,
        (SchemaDataType::Integer, SchemaDataType::Number)
        | (SchemaDataType::Number, SchemaDataType::Integer) => SchemaDataType::Number,
        (
            SchemaDataType::List { items: left_items },
            SchemaDataType::List { items: right_items },
        ) => SchemaDataType::list(merge_data_types(*left_items, *right_items)),
        (
            SchemaDataType::Object {
                fields: mut left_fields,
            },
            SchemaDataType::Object {
                fields: right_fields,
            },
        ) => {
            for (name, right_field) in right_fields {
                match left_fields.remove(&name) {
                    Some(left_field) => {
                        let merged = Field::builder(
                            &name,
                            merge_data_types(left_field.data_type, right_field.data_type),
                        )
                        .finish();
                        left_fields.insert(name, merged);
                    }
                    None => {
                        left_fields.insert(name, right_field);
                    }
                }
            }
            SchemaDataType::Object {
                fields: left_fields,
            }
        }
        (a, b) if a == b => a,
        _ => SchemaDataType::Any,
    }
}

/// Infers a minimal schema from JSON samples.
pub fn infer_schema(
    name: impl Into<String>,
    samples: impl IntoIterator<Item = Value>,
) -> DataDiagnosticResult<Schema> {
    let mut root = BTreeMap::<String, SchemaDataType>::new();
    let mut presence = BTreeMap::<String, usize>::new();
    let mut observed_null = BTreeSet::<String>::new();
    let mut observed = 0usize;

    for sample in samples {
        observed += 1;
        let Value::Object(map) = sample else {
            return Err(Box::new(guard_diagnostic(
                DATA_INFER_ROOT_CODE,
                "infer_schema の各サンプルはJSON objectでなければなりません",
            )));
        };
        for (field_name, value) in map {
            *presence.entry(field_name.clone()).or_default() += 1;
            if value.is_null() {
                observed_null.insert(field_name.clone());
            }
            let inferred = infer_data_type(&value);
            match root.remove(&field_name) {
                Some(prev) => {
                    root.insert(field_name, merge_data_types(prev, inferred));
                }
                None => {
                    root.insert(field_name, inferred);
                }
            }
        }
    }

    if observed == 0 {
        return Err(Box::new(guard_diagnostic(
            DATA_INFER_EMPTY_CODE,
            "infer_schema にサンプルが渡されていません",
        )));
    }

    let mut builder = Schema::builder(name);
    for (field_name, data_type) in root {
        let required = presence.get(&field_name).copied() == Some(observed)
            && !observed_null.contains(&field_name);
        builder = builder.field(
            Field::builder(field_name, data_type)
                .required(required)
                .finish(),
        );
    }
    Ok(builder.finish())
}

/// Evaluates data quality rules and returns a report.
pub fn validate_data_quality<T>(
    data: impl IntoIterator<Item = T>,
    rules: &[DataQualityRule<T>],
) -> QualityReport {
    let mut report = QualityReport::empty();
    for item in data {
        for rule in rules {
            report.checked += 1;
            if let Err(violation) = (rule.validator)(&item) {
                report.violations += 1;
                report.severity_max = report.severity_max.max(rule.severity);
                report.findings.push(QualityFinding {
                    rule: rule.name.clone(),
                    severity: rule.severity,
                    code: violation.code,
                    message: violation.message,
                    auto_fixed: false,
                });
            }
        }
    }
    report
}

/// Applies data quality rules and fixes violations for rules that provide a fix.
pub fn auto_fix_quality_issues<T>(
    mut data: T,
    rules: &[DataQualityRule<T>],
) -> Result<T, QualityError> {
    for rule in rules {
        if (rule.validator)(&data).is_ok() {
            continue;
        }
        if let Some(fix) = &rule.auto_fix {
            data = fix(data).map_err(|mut err| {
                if err.code.is_empty() {
                    err.code = DATA_QUALITY_AUTOFIX_FAILED_CODE;
                }
                err
            })?;
            continue;
        }
        return Err(QualityError {
            rule: rule.name.clone(),
            message: format!("ルール `{}` は自動修正に対応していません", rule.name),
            code: DATA_QUALITY_VIOLATION_CODE,
        });
    }
    Ok(data)
}

/// Updates the statistics to include the input values.
pub fn update_stats(
    mut column: ColumnStats,
    values: impl IntoIterator<Item = Value>,
) -> DataDiagnosticResult<ColumnStats> {
    if histogram_has_duplicate_bucket(&column.histogram) {
        return Err(Box::new(guard_diagnostic(
            DATA_STATS_INVALID_BUCKET_CODE,
            "既存ヒストグラムに重複バケットが含まれています",
        )));
    }

    let mut observed_numbers = Vec::new();
    let mut distinct = BTreeSet::new();

    for value in values {
        column.count += 1;
        distinct.insert(value.to_string());
        if let Some(num) = value.as_f64() {
            observed_numbers.push(num);
        }
    }

    if !observed_numbers.is_empty() {
        let min = observed_numbers
            .iter()
            .fold(f64::INFINITY, |acc, v| acc.min(*v));
        let max = observed_numbers
            .iter()
            .fold(f64::NEG_INFINITY, |acc, v| acc.max(*v));
        let sum: f64 = observed_numbers.iter().sum();
        let mean = sum / observed_numbers.len() as f64;
        let variance = observed_numbers
            .iter()
            .map(|v| {
                let diff = *v - mean;
                diff * diff
            })
            .sum::<f64>()
            / observed_numbers.len() as f64;

        column.min = Some(column.min.map_or(min, |old| old.min(min)));
        column.max = Some(column.max.map_or(max, |old| old.max(max)));
        column.mean = Some(mean);
        column.stddev = Some(variance.sqrt());
        column.histogram = build_histogram(&observed_numbers, 4);
        if histogram_has_duplicate_bucket(&column.histogram) {
            return Err(Box::new(guard_diagnostic(
                DATA_STATS_INVALID_BUCKET_CODE,
                "ヒストグラムに重複バケットが生成されました",
            )));
        }
    }

    column.distinct = Some(match column.distinct {
        Some(base) => base.saturating_add(distinct.len() as u64),
        None => distinct.len() as u64,
    });

    Ok(column)
}

/// Merges statistics.
pub fn merge_stats(left: ColumnStats, right: ColumnStats) -> ColumnStats {
    let count = left.count.saturating_add(right.count);
    let distinct = match (left.distinct, right.distinct) {
        (Some(l), Some(r)) => Some(l.saturating_add(r)),
        (Some(l), None) => Some(l),
        (None, Some(r)) => Some(r),
        (None, None) => None,
    };
    let min = match (left.min, right.min) {
        (Some(l), Some(r)) => Some(l.min(r)),
        (Some(v), None) | (None, Some(v)) => Some(v),
        (None, None) => None,
    };
    let max = match (left.max, right.max) {
        (Some(l), Some(r)) => Some(l.max(r)),
        (Some(v), None) | (None, Some(v)) => Some(v),
        (None, None) => None,
    };
    let mean = match (left.mean, right.mean) {
        (Some(l), Some(r)) => Some((l + r) / 2.0),
        (Some(v), None) | (None, Some(v)) => Some(v),
        (None, None) => None,
    };
    let stddev = match (left.stddev, right.stddev) {
        (Some(l), Some(r)) => Some((l + r) / 2.0),
        (Some(v), None) | (None, Some(v)) => Some(v),
        (None, None) => None,
    };

    let mut percentiles = left.percentiles;
    for (key, value) in right.percentiles {
        percentiles.insert(key, value);
    }

    let mut histogram = left.histogram;
    histogram.extend(right.histogram);

    ColumnStats {
        count,
        distinct,
        min,
        max,
        mean,
        stddev,
        percentiles,
        histogram,
        last_updated: right.last_updated.or(left.last_updated),
    }
}

/// Lightweight metric point that does not depend on the native runtime.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ColumnMetricPoint {
    /// Metric name.
    pub name: String,
    /// Metric value.
    pub value: f64,
    /// Tags.
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
}

/// Converts statistics to metric points without depending on the native runtime.
pub fn as_metric(points: ColumnStats) -> Vec<ColumnMetricPoint> {
    let mut out = Vec::new();
    out.push(ColumnMetricPoint {
        name: "data.stats.count".into(),
        value: points.count as f64,
        tags: BTreeMap::from([("source".into(), "data".into())]),
    });
    if let Some(distinct) = points.distinct {
        out.push(ColumnMetricPoint {
            name: "data.stats.distinct".into(),
            value: distinct as f64,
            tags: BTreeMap::from([("source".into(), "data".into())]),
        });
    }
    if let Some(mean) = points.mean {
        out.push(ColumnMetricPoint {
            name: "data.stats.mean".into(),
            value: mean,
            tags: BTreeMap::from([("source".into(), "data".into())]),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn data_error_preserves_diagnostic_details_of_quality_errors_and_violations() {
        let quality = DataError::from(QualityError {
            rule: "trim.required".into(),
            message: "whitespace exists".into(),
            code: DATA_QUALITY_AUTOFIX_FAILED_CODE,
        });
        assert_eq!(quality.source(), "quality_error");
        assert_eq!(quality.payload()["code"], DATA_QUALITY_AUTOFIX_FAILED_CODE);
        assert_eq!(quality.payload()["message"], "whitespace exists");
        assert_eq!(quality.payload()["rule"], "trim.required");

        let violation = DataError::from(QualityViolation::new("data.text.empty", "empty value"));
        assert_eq!(violation.source(), "quality_violation");
        assert_eq!(violation.payload()["code"], DATA_QUALITY_VIOLATION_CODE);
        assert_eq!(violation.payload()["message"], "empty value");
        assert_eq!(violation.payload()["violation_code"], "data.text.empty");
    }

    #[test]
    fn infer_schema_builds_schema_from_object_samples() {
        let schema = infer_schema(
            "User",
            vec![
                json!({"id": 1, "name": "alice", "active": true}),
                json!({"id": 2, "name": "bob", "active": false}),
            ],
        )
        .expect("schema inference should succeed");
        assert!(schema.field("id").is_some());
        assert!(schema.field("name").is_some());
        assert!(schema.field("active").is_some());
    }

    #[test]
    fn infer_schema_tracks_promotion_presence_and_nullability() {
        let schema = infer_schema(
            "Observation",
            vec![json!({"score": 1, "note": null}), json!({"score": 1.5})],
        )
        .expect("schema inference should succeed");
        assert_eq!(
            schema.field("score").expect("score").data_type,
            SchemaDataType::Number
        );
        assert!(schema.field("score").expect("score").required);
        assert!(!schema.field("note").expect("note").required);
    }

    #[test]
    fn infer_schema_rejects_non_object_root_sample() {
        let error = infer_schema("Invalid", vec![json!({"id": 1}), json!(2)])
            .expect_err("mixed root shapes must be rejected");
        assert_eq!(error.code, DATA_INFER_ROOT_CODE);
    }

    #[test]
    fn validate_data_quality_collects_violation() {
        let rule = DataQualityRule::new(
            "age.non_negative",
            "age must be >= 0",
            QualitySeverity::Error,
            |value: &i64| {
                if *value >= 0 {
                    Ok(())
                } else {
                    Err(QualityViolation::new(
                        "data.age.negative",
                        "age is negative",
                    ))
                }
            },
        );
        let report = validate_data_quality(vec![10_i64, -1_i64], &[rule]);
        assert_eq!(report.violations, 1);
        assert_eq!(report.severity_max, QualitySeverity::Error);
    }

    #[test]
    fn auto_fix_quality_issues_applies_fixer() {
        let rule = DataQualityRule::new(
            "trim",
            "trim leading and trailing spaces",
            QualitySeverity::Warning,
            |value: &String| {
                if value.trim() == value {
                    Ok(())
                } else {
                    Err(QualityViolation::new("data.text.trim", "whitespace exists"))
                }
            },
        )
        .with_auto_fix(|value: String| Ok(value.trim().to_string()));

        let fixed = auto_fix_quality_issues(" hello ".to_string(), &[rule]).expect("must fix");
        assert_eq!(fixed, "hello");
    }

    #[test]
    fn update_stats_rejects_duplicate_bucket() {
        let stats = ColumnStats {
            histogram: vec![
                HistogramBucket {
                    label: "b0".into(),
                    min: 0.0,
                    max: 1.0,
                    count: 1,
                },
                HistogramBucket {
                    label: "b0".into(),
                    min: 0.0,
                    max: 1.0,
                    count: 2,
                },
            ],
            ..ColumnStats::zero()
        };
        let err = update_stats(stats, vec![json!(1)]).expect_err("duplicate buckets");
        assert_eq!(err.code, DATA_STATS_INVALID_BUCKET_CODE);
    }

    #[test]
    fn merge_stats_combines_count() {
        let left = ColumnStats {
            count: 2,
            distinct: Some(2),
            ..ColumnStats::zero()
        };
        let right = ColumnStats {
            count: 3,
            distinct: Some(1),
            ..ColumnStats::zero()
        };
        let merged = merge_stats(left, right);
        assert_eq!(merged.count, 5);
        assert_eq!(merged.distinct, Some(3));
    }

    #[test]
    fn as_metric_emits_points() {
        let stats = ColumnStats {
            count: 10,
            distinct: Some(5),
            mean: Some(3.0),
            ..ColumnStats::zero()
        };
        let metrics = as_metric(stats);
        assert!(!metrics.is_empty());
    }
}
