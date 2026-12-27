//! Series statistics shared by the native runtime and the MIR engine.
use std::collections::{HashSet, VecDeque};

use serde_json::{json, Map, Value};

use super::sorted_linear_quantile;

const INVALID_BUCKET_CODE: &str = "data.stats.invalid_bucket";
const OUT_OF_RANGE_CODE: &str = "math.statistics.out_of_range";

/// Returns the linearly interpolated percentile. The rank is clamped to `0.0..=1.0`.
pub fn percentile(mut samples: Vec<f64>, percentile: f64) -> Option<f64> {
    if percentile.is_nan() || samples.is_empty() {
        return None;
    }
    samples.sort_by(f64::total_cmp);
    Some(sorted_linear_quantile(&samples, percentile.clamp(0.0, 1.0)))
}

/// Averages the most recent values of a series.
#[derive(Clone, Debug, PartialEq)]
pub struct RollingAverage {
    window: usize,
    sum: f64,
    values: VecDeque<f64>,
}

impl RollingAverage {
    /// Returns `None` for an empty window, which produces no averages.
    pub fn new(window: usize) -> Option<Self> {
        (window != 0).then(|| Self {
            window,
            sum: 0.0,
            values: VecDeque::new(),
        })
    }

    /// Adds a value and returns the average once the window is full.
    pub fn push(&mut self, value: f64) -> Option<f64> {
        if !value.is_finite() {
            self.values.clear();
            self.sum = f64::NAN;
            return Some(f64::NAN);
        }
        self.values.push_back(value);
        self.sum += value;
        if self.values.len() > self.window {
            if let Some(removed) = self.values.pop_front() {
                self.sum -= removed;
            }
        }
        (self.values.len() == self.window).then(|| self.sum / self.window as f64)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeriesErrorKind {
    InsufficientData,
    InvalidParameter,
    NonFiniteInput,
    NumericalInstability,
}

impl SeriesErrorKind {
    /// Name of the public `StatisticsErrorKind` constructor.
    pub fn constructor(self) -> &'static str {
        match self {
            Self::InsufficientData => "InsufficientData",
            Self::InvalidParameter => "InvalidParameter",
            Self::NonFiniteInput => "NonFiniteInput",
            Self::NumericalInstability => "NumericalInstability",
        }
    }

    /// Name used in diagnostic codes and metadata.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InsufficientData => "insufficient_data",
            Self::InvalidParameter => "invalid_parameter",
            Self::NonFiniteInput => "non_finite_input",
            Self::NumericalInstability => "numerical_instability",
        }
    }
}

/// Public diagnostic fields of a `SeriesError`.
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesDiagnostic {
    pub code: String,
    pub message: String,
    pub extensions: Map<String, Value>,
    pub audit_metadata: Map<String, Value>,
}

/// Failure of a series operation, with the details that its diagnostic reports.
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesError {
    pub kind: SeriesErrorKind,
    pub message: String,
    /// Index and label of the rejected histogram bucket.
    pub bucket: Option<(usize, String)>,
    pub rule: Option<&'static str>,
    pub value: Option<f64>,
    pub context_code: Option<&'static str>,
}

impl SeriesError {
    fn new(kind: SeriesErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            bucket: None,
            rule: None,
            value: None,
            context_code: None,
        }
    }

    pub fn diagnostic(&self) -> SeriesDiagnostic {
        let mut details = Map::from_iter([("kind".to_owned(), json!(self.kind.as_str()))]);
        if let Some((index, label)) = &self.bucket {
            details.insert("bucket_index".into(), json!(index));
            details.insert("bucket_label".into(), json!(label));
        }
        if let Some(rule) = self.rule {
            details.insert("violated_rule".into(), json!(rule));
        }
        if let Some(value) = self.value {
            details.insert("sample_value".into(), sample_value(value));
        }
        let audit_metadata = details
            .iter()
            .map(|(name, value)| {
                let name = if name == "violated_rule" {
                    "rule"
                } else {
                    name
                };
                (format!("numeric.statistics.{name}"), value.clone())
            })
            .collect();
        SeriesDiagnostic {
            code: self.context_code.map_or_else(
                || format!("math.statistics.{}", self.kind.as_str()),
                str::to_owned,
            ),
            message: format!("math.statistics: {}", self.message),
            extensions: Map::from_iter([
                ("numeric.statistics".to_owned(), Value::Object(details)),
                ("message".to_owned(), json!(self.message)),
            ]),
            audit_metadata,
        }
    }
}

/// Encodes a sample for diagnostics. JSON numbers cannot hold nonfinite values.
fn sample_value(value: f64) -> Value {
    if value.is_finite() {
        json!(value)
    } else if value.is_nan() {
        json!("NaN")
    } else if value.is_sign_positive() {
        json!("Infinity")
    } else {
        json!("-Infinity")
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearFit {
    pub slope: f64,
    pub intercept: f64,
    pub r_squared: f64,
}

/// Accumulates the sums of a least-squares line without retaining the points.
#[derive(Clone, Debug, Default)]
pub struct LinearRegression {
    count: usize,
    x: f64,
    y: f64,
    xx: f64,
    yy: f64,
    xy: f64,
}

impl LinearRegression {
    pub fn push(&mut self, x: f64, y: f64) -> Result<(), SeriesError> {
        if !x.is_finite() || !y.is_finite() {
            let mut error = regression_error(
                SeriesErrorKind::NonFiniteInput,
                "linear_regression input must be finite",
            );
            error.value = Some(if x.is_finite() { y } else { x });
            return Err(error);
        }
        self.count += 1;
        self.x += x;
        self.y += y;
        self.xx += x * x;
        self.yy += y * y;
        self.xy += x * y;
        Ok(())
    }

    pub fn finish(&self) -> Result<LinearFit, SeriesError> {
        if self.count < 2 {
            return Err(regression_error(
                SeriesErrorKind::InsufficientData,
                "linear_regression requires at least two samples",
            ));
        }
        let unstable = |message| regression_error(SeriesErrorKind::NumericalInstability, message);
        let n = self.count as f64;
        let denominator = n * self.xx - self.x * self.x;
        let y_variation = n * self.yy - self.y * self.y;
        if !denominator.is_finite()
            || !y_variation.is_finite()
            || denominator < 0.0
            || y_variation < 0.0
        {
            return Err(unstable("linear_regression variance could not be computed"));
        }
        if denominator == 0.0 {
            return Err(regression_error(
                SeriesErrorKind::InvalidParameter,
                "linear_regression cannot fit a vertical line",
            ));
        }
        let numerator = n * self.xy - self.x * self.y;
        let slope = numerator / denominator;
        if !slope.is_finite() {
            return Err(unstable("linear_regression slope became non-finite"));
        }
        let intercept = (self.y - slope * self.x) / n;
        if !intercept.is_finite() {
            return Err(unstable("linear_regression intercept became non-finite"));
        }
        let r = if y_variation == 0.0 {
            0.0
        } else {
            ((numerator / denominator.sqrt()) / y_variation.sqrt()).clamp(-1.0, 1.0)
        };
        Ok(LinearFit {
            slope,
            intercept,
            r_squared: r * r,
        })
    }
}

fn regression_error(kind: SeriesErrorKind, message: &str) -> SeriesError {
    SeriesError {
        context_code: Some("math.statistics.linear_regression"),
        ..SeriesError::new(kind, message)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bucket {
    pub label: String,
    /// Inclusive lower bound.
    pub min: f64,
    /// Upper bound, exclusive except for the final bucket.
    pub max: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BucketCount {
    pub bucket: Bucket,
    pub count: u64,
    /// Sum of the values in the bucket, or `None` when it is empty.
    pub sum: Option<f64>,
}

/// Assigns values to ordered, non-overlapping buckets.
#[derive(Clone, Debug)]
pub struct HistogramCounter {
    states: Vec<BucketCount>,
    samples: usize,
}

impl HistogramCounter {
    pub fn new(buckets: Vec<Bucket>) -> Result<Self, SeriesError> {
        if buckets.is_empty() {
            return Err(SeriesError {
                rule: Some("H-01"),
                context_code: Some(INVALID_BUCKET_CODE),
                ..SeriesError::new(
                    SeriesErrorKind::InvalidParameter,
                    "histogram requires at least one bucket",
                )
            });
        }
        validate_buckets(&buckets)?;
        let states = buckets
            .into_iter()
            .map(|bucket| BucketCount {
                bucket,
                count: 0,
                sum: None,
            })
            .collect();
        Ok(Self { states, samples: 0 })
    }

    pub fn push(&mut self, value: f64) -> Result<(), SeriesError> {
        self.samples = self.samples.saturating_add(1);
        if !value.is_finite() {
            return Err(SeriesError {
                rule: Some("H-05"),
                value: Some(value),
                ..SeriesError::new(
                    SeriesErrorKind::NumericalInstability,
                    format!("encountered non-finite value {value} in histogram input"),
                )
            });
        }
        let last = self.states.len() - 1;
        let state = self
            .states
            .iter_mut()
            .enumerate()
            .find(|(index, BucketCount { bucket, .. })| {
                value >= bucket.min
                    && (value < bucket.max || (*index == last && value == bucket.max))
            })
            .map(|(_, state)| state);
        let Some(state) = state else {
            return Err(SeriesError {
                rule: Some("H-06"),
                value: Some(value),
                context_code: Some(OUT_OF_RANGE_CODE),
                ..SeriesError::new(
                    SeriesErrorKind::InvalidParameter,
                    format!("value {value} does not fit any histogram bucket"),
                )
            });
        };
        state.count = state.count.saturating_add(1);
        state.sum = Some(state.sum.unwrap_or(0.0) + value);
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<BucketCount>, SeriesError> {
        if self.samples == 0 {
            return Err(SeriesError {
                rule: Some("H-07"),
                ..SeriesError::new(
                    SeriesErrorKind::InsufficientData,
                    "histogram requires at least one sample value",
                )
            });
        }
        Ok(self.states)
    }
}

fn validate_buckets(buckets: &[Bucket]) -> Result<(), SeriesError> {
    let mut last_max = f64::NEG_INFINITY;
    let mut labels = HashSet::new();
    for (index, bucket) in buckets.iter().enumerate() {
        let Bucket { label, min, max } = bucket;
        let (rule, message) = if !min.is_finite() || !max.is_finite() {
            (
                "H-02",
                format!("bucket `{label}` contains non-finite bounds ({min}, {max})"),
            )
        } else if min >= max {
            (
                "H-02",
                format!("bucket `{label}` must satisfy min < max (found {min} >= {max})"),
            )
        } else if *min < last_max {
            (
                "H-03",
                format!(
                    "bucket `{label}` overlaps with previous bucket ({min} < previous max {last_max})"
                ),
            )
        } else if !labels.insert(label) {
            ("H-04", format!("bucket label `{label}` is duplicated"))
        } else {
            last_max = *max;
            continue;
        };
        return Err(SeriesError {
            bucket: Some((index, label.clone())),
            rule: Some(rule),
            context_code: Some(INVALID_BUCKET_CODE),
            ..SeriesError::new(SeriesErrorKind::InvalidParameter, message)
        });
    }
    Ok(())
}
