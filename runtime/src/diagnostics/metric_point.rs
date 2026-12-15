use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Number, Value};

use crate::{
    capability::registry::CapabilityError,
    prelude::ensure::{DiagnosticSeverity, GuardDiagnostic},
    stage::{StageId, StageRequirement},
    time::{self, Duration, Timestamp},
};

use super::{
    audit_bridge::{metric_audit_metadata, stage_requirement_label},
    stage_guard::{
        metric_required_effects, MetricsStageGuard, METRIC_CAPABILITY_ID, METRIC_STAGE_REQUIREMENT,
    },
};

/// Domain for metric diagnostics.
const METRIC_DOMAIN: &str = "runtime";
/// Diagnostic code for a metric emission failure.
const METRIC_EMIT_DIAGNOSTIC_CODE: &str = "diagnostics.metric_emit_failed";

/// Metric point shared by `std.errors.diagnostic` and `std.system.audit`.
///
/// Smallest metric record passed to diagnostics auditing. Optional `tags`
/// and `audit_id` supplement the audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::diagnostics::metric_point;
///
/// let metric = metric_point("latency.mean", 12.5_f64).with_tag("unit", "ms");
/// assert_eq!(metric.tags.get("unit").map(String::as_str), Some("ms"));
/// ```
///
/// # Notes
///
/// - Initializes the timestamp to the current time.
/// - Tags and audit IDs are optional.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MetricPoint {
    /// Metric name.
    pub name: String,
    /// Measured value.
    pub value: MetricValue,
    /// Time of recording.
    pub timestamp: Timestamp,
    /// Optional tags.
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
    /// Identifier used to correlate audit metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit_id: Option<String>,
}

impl MetricPoint {
    /// Creates a `MetricPoint` with a name and value.
    ///
    /// Uses `time::now()` as the timestamp.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::diagnostics::{MetricPoint, MetricValue};
    ///
    /// let metric = MetricPoint::new("latency.mean", MetricValue::Float(12.5));
    /// assert_eq!(metric.name, "latency.mean");
    /// ```
    pub fn new(name: impl Into<String>, value: MetricValue) -> Self {
        let timestamp = time::now().unwrap_or_else(|_| Timestamp::unix_epoch());
        Self {
            name: name.into(),
            value,
            timestamp,
            tags: BTreeMap::new(),
            audit_id: None,
        }
    }

    /// Returns the metric point with the specified recording time.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::diagnostics::metric_point;
    /// use reml_runtime::time::Timestamp;
    ///
    /// let timestamp = Timestamp::from_parts(1_700_000_000, 0);
    /// let metric = metric_point("latency.mean", 12.5_f64).with_timestamp(timestamp);
    /// assert_eq!(metric.timestamp, timestamp);
    /// ```
    pub fn with_timestamp(mut self, timestamp: Timestamp) -> Self {
        self.timestamp = timestamp;
        self
    }

    /// Adds one tag and returns the metric point.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::diagnostics::metric_point;
    ///
    /// let metric = metric_point("latency.mean", 12.5_f64).with_tag("unit", "ms");
    /// assert_eq!(metric.tags.get("unit").map(String::as_str), Some("ms"));
    /// ```
    pub fn with_tag(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.tags.insert(key.into(), value.into());
        self
    }

    /// Adds multiple tags and returns the metric point.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::diagnostics::metric_point;
    ///
    /// let tags = vec![("unit", "ms"), ("component", "frontend")];
    /// let metric = metric_point("latency.mean", 12.5_f64).with_tags(tags);
    /// assert_eq!(metric.tags.len(), 2);
    /// ```
    pub fn with_tags<I, K, V>(mut self, tags: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        for (key, value) in tags {
            self.tags.insert(key.into(), value.into());
        }
        self
    }

    /// Adds an audit correlation ID and returns the metric point.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::diagnostics::metric_point;
    ///
    /// let metric = metric_point("latency.mean", 12.5_f64).with_audit_id("audit-123");
    /// assert_eq!(metric.audit_id.as_deref(), Some("audit-123"));
    /// ```
    pub fn with_audit_id(mut self, audit_id: impl Into<String>) -> Self {
        self.audit_id = Some(audit_id.into());
        self
    }

    /// Converts to an internal record with audit metadata.
    fn into_record(self, guard: &MetricsStageGuard) -> MetricAuditRecord {
        let metadata = metric_audit_metadata(
            &self,
            guard.requirement(),
            guard.actual_stage(),
            guard.required_effects(),
        );
        MetricAuditRecord {
            metric: self,
            metadata,
        }
    }
}

/// Metric value.
///
/// # Examples
///
/// ```
/// use reml_runtime::diagnostics::MetricValue;
///
/// let value = MetricValue::Int(42);
/// match value {
///     MetricValue::Int(v) => assert_eq!(v, 42),
///     _ => unreachable!(),
/// }
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum MetricValue {
    /// Floating-point value.
    Float(f64),
    /// Integer value.
    Int(i64),
    /// Duration.
    Duration(Duration),
    /// Timestamp.
    Timestamp(Timestamp),
}

impl MetricValue {
    /// Returns a kind label for audit metadata.
    pub(crate) fn kind_label(&self) -> &'static str {
        match self {
            MetricValue::Float(_) => "float",
            MetricValue::Int(_) => "int",
            MetricValue::Duration(_) => "duration",
            MetricValue::Timestamp(_) => "timestamp",
        }
    }

    /// Builds a JSON value for audit metadata.
    pub(crate) fn metadata_value(&self) -> Value {
        match self {
            MetricValue::Float(value) => match Number::from_f64(*value) {
                Some(number) => Value::Number(number),
                None => Value::String(value.to_string()),
            },
            MetricValue::Int(value) => Value::Number(Number::from(*value)),
            MetricValue::Duration(duration) => json!({
                "seconds": duration.seconds(),
                "nanos": duration.nanos(),
            }),
            MetricValue::Timestamp(timestamp) => json!({
                "seconds": timestamp.seconds(),
                "nanos": timestamp.nanos(),
            }),
        }
    }
}

/// Type that can be converted into a metric point.
///
/// # Examples
///
/// ```
/// use reml_runtime::diagnostics::IntoMetricValue;
///
/// let value = 12_i64.into_metric_value();
/// ```
pub trait IntoMetricValue {
    /// Converts to a metric value.
    fn into_metric_value(self) -> MetricValue;
}

impl IntoMetricValue for f64 {
    fn into_metric_value(self) -> MetricValue {
        MetricValue::Float(self)
    }
}

impl IntoMetricValue for f32 {
    fn into_metric_value(self) -> MetricValue {
        MetricValue::Float(self as f64)
    }
}

impl IntoMetricValue for i64 {
    fn into_metric_value(self) -> MetricValue {
        MetricValue::Int(self)
    }
}

impl IntoMetricValue for i32 {
    fn into_metric_value(self) -> MetricValue {
        MetricValue::Int(self as i64)
    }
}

impl IntoMetricValue for Duration {
    fn into_metric_value(self) -> MetricValue {
        MetricValue::Duration(self)
    }
}

impl IntoMetricValue for Timestamp {
    fn into_metric_value(self) -> MetricValue {
        MetricValue::Timestamp(self)
    }
}

impl IntoMetricValue for &Duration {
    fn into_metric_value(self) -> MetricValue {
        MetricValue::Duration(*self)
    }
}

impl IntoMetricValue for &Timestamp {
    fn into_metric_value(self) -> MetricValue {
        MetricValue::Timestamp(*self)
    }
}

/// Record sent to the audit sink.
///
/// # Examples
///
/// ```
/// use reml_runtime::diagnostics::{MetricAuditRecord, MetricPoint, MetricValue};
/// use serde_json::Map;
///
/// let record = MetricAuditRecord {
///     metric: MetricPoint::new("latency.mean", MetricValue::Float(1.0)),
///     metadata: Map::new(),
/// };
/// assert_eq!(record.metric.name, "latency.mean");
/// ```
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MetricAuditRecord {
    /// Metric point.
    pub metric: MetricPoint,
    /// Formatted audit metadata.
    #[serde(rename = "audit_metadata")]
    pub metadata: Map<String, Value>,
}

impl MetricAuditRecord {
    /// Borrows the audit metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::diagnostics::{MetricAuditRecord, MetricPoint, MetricValue};
    /// use serde_json::Map;
    ///
    /// let record = MetricAuditRecord {
    ///     metric: MetricPoint::new("latency.mean", MetricValue::Float(1.0)),
    ///     metadata: Map::new(),
    /// };
    /// assert!(record.metadata().is_empty());
    /// ```
    pub fn metadata(&self) -> &Map<String, Value> {
        &self.metadata
    }
}

/// Emits a `MetricPoint` to the audit sink.
///
/// # Examples
///
/// ```
/// use reml_runtime::diagnostics::{emit_metric, metric_point, MetricAuditRecord};
///
/// let metric = metric_point("latency.mean", 12.5_f64);
/// let mut captured = None;
/// let mut sink = |record: &MetricAuditRecord| {
///     captured = Some(record.metric.name.clone());
///     Ok(())
/// };
/// emit_metric(metric, &mut sink).expect("emit metric");
/// assert_eq!(captured.as_deref(), Some("latency.mean"));
/// ```
///
/// # Errors
///
/// - Returns a `GuardDiagnostic` if stage or effect validation fails.
/// - Propagates errors returned by `MetricAuditSink`.
pub fn emit_metric<S>(metric: MetricPoint, sink: &mut S) -> Result<(), GuardDiagnostic>
where
    S: MetricAuditSink,
{
    let required_effects = metric_required_effects();
    let guard = match MetricsStageGuard::verify(METRIC_STAGE_REQUIREMENT, &required_effects) {
        Ok(guard) => guard,
        Err(err) => {
            return Err(stage_mismatch_diagnostic(
                &metric,
                METRIC_STAGE_REQUIREMENT,
                &required_effects,
                err,
            ))
        }
    };
    let record = metric.into_record(&guard);
    sink.emit_metric(&record)
}

/// Creates a `MetricPoint`.
///
/// # Examples
///
/// ```
/// use reml_runtime::diagnostics::metric_point;
///
/// let metric = metric_point("latency.mean", 12.5_f64);
/// assert_eq!(metric.name, "latency.mean");
/// ```
pub fn metric_point(name: impl Into<String>, value: impl IntoMetricValue) -> MetricPoint {
    MetricPoint::new(name, value.into_metric_value())
}

/// Audit sink for a `MetricAuditRecord`.
///
/// # Examples
///
/// ```
/// use reml_runtime::diagnostics::{MetricAuditRecord, MetricAuditSink, MetricPoint, MetricValue};
/// use serde_json::Map;
///
/// let mut sink = |record: &MetricAuditRecord| {
///     let _ = record.metric.name.as_str();
///     Ok(())
/// };
/// let record = MetricAuditRecord {
///     metric: MetricPoint::new("latency.mean", MetricValue::Float(1.0)),
///     metadata: Map::new(),
/// };
/// MetricAuditSink::emit_metric(&mut sink, &record).expect("emit");
/// ```
pub trait MetricAuditSink {
    /// Processes the metric audit record and returns a result.
    fn emit_metric(&mut self, record: &MetricAuditRecord) -> Result<(), GuardDiagnostic>;
}

impl<F> MetricAuditSink for F
where
    F: FnMut(&MetricAuditRecord) -> Result<(), GuardDiagnostic>,
{
    fn emit_metric(&mut self, record: &MetricAuditRecord) -> Result<(), GuardDiagnostic> {
        self(record)
    }
}

/// Default implementation of the audit sink.
///
/// # Examples
///
/// ```
/// use reml_runtime::diagnostics::{default_emit_sink, MetricAuditRecord, MetricPoint, MetricValue};
/// use serde_json::Map;
///
/// let record = MetricAuditRecord {
///     metric: MetricPoint::new("latency.mean", MetricValue::Float(1.0)),
///     metadata: Map::new(),
/// };
/// let diagnostic = default_emit_sink(&record).expect_err("no sink");
/// assert_eq!(diagnostic.code, "diagnostics.metric_emit_failed");
/// ```
///
/// # Errors
///
/// Always returns a `GuardDiagnostic` reporting that no audit sink is registered.
pub fn default_emit_sink(record: &MetricAuditRecord) -> Result<(), GuardDiagnostic> {
    let mut extensions = Map::new();
    extensions.insert(
        "metrics.emit".into(),
        Value::Object(record.metadata().clone()),
    );
    Err(GuardDiagnostic {
        code: METRIC_EMIT_DIAGNOSTIC_CODE,
        domain: METRIC_DOMAIN,
        severity: DiagnosticSeverity::Warning,
        message: format!("no AuditSink registered for metric {}", record.metric.name),
        notes: Vec::new(),
        extensions,
        audit_metadata: record.metadata().clone(),
    })
}

/// Creates a diagnostic for a stage requirement mismatch.
fn stage_mismatch_diagnostic(
    metric: &MetricPoint,
    requirement: StageRequirement,
    required_effects: &[String],
    err: CapabilityError,
) -> GuardDiagnostic {
    let actual_stage = err.actual_stage().unwrap_or(StageId::Experimental);
    let mut extensions = Map::new();
    extensions.insert(
        "effects.contract.capability".into(),
        Value::String(METRIC_CAPABILITY_ID.into()),
    );
    extensions.insert(
        "effects.contract.stage.required".into(),
        Value::String(stage_requirement_label(requirement)),
    );
    extensions.insert(
        "effects.contract.stage.actual".into(),
        Value::String(actual_stage.as_str().into()),
    );
    if !required_effects.is_empty() {
        extensions.insert(
            "effects.contract.required_effects".into(),
            Value::Array(
                required_effects
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        );
    }
    extensions.insert(
        "effects.contract.detail".into(),
        Value::String(err.detail().to_string()),
    );

    let mut audit_metadata =
        metric_audit_metadata(metric, requirement, actual_stage, required_effects);
    audit_metadata.insert(
        "effects.contract.detail".into(),
        Value::String(err.detail().to_string()),
    );

    GuardDiagnostic {
        code: "effects.contract.stage_mismatch",
        domain: METRIC_DOMAIN,
        severity: DiagnosticSeverity::Error,
        message: format!(
            "metrics capability '{}' denied: {}",
            METRIC_CAPABILITY_ID,
            err.detail()
        ),
        notes: Vec::new(),
        extensions,
        audit_metadata,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::{MetricsStageGuard, METRIC_CAPABILITY_ID};

    fn sample_timestamp() -> Timestamp {
        Timestamp::from_parts(1_700_000_000, 123_000_000)
    }

    #[test]
    fn metric_point_builder_sets_tags() {
        let metric = metric_point("latency.mean", 12.5_f64)
            .with_timestamp(sample_timestamp())
            .with_tag("unit", "ms")
            .with_tag("component", "frontend");
        assert_eq!(metric.tags.len(), 2);
        assert_eq!(metric.tags.get("unit").unwrap(), "ms");
    }

    #[test]
    fn with_audit_id_sets_identifier() {
        let metric = metric_point("latency.p95", 99_i64).with_audit_id("audit-123");
        assert_eq!(metric.audit_id.as_deref(), Some("audit-123"));
    }

    #[test]
    fn emit_metric_populates_metadata() {
        let metric = metric_point("latency.mean", 14.0_f32)
            .with_timestamp(sample_timestamp())
            .with_tag("unit", "ms")
            .with_audit_id("audit-xyz");
        let mut captured = None;
        let mut sink = |record: &MetricAuditRecord| {
            captured = Some(record.clone());
            Ok(())
        };
        emit_metric(metric, &mut sink).expect("emit");
        let record = captured.expect("metric captured");
        assert_eq!(record.metric.name, "latency.mean");
        let required_stage = stage_requirement_label(METRIC_STAGE_REQUIREMENT);
        assert_eq!(
            record
                .metadata()
                .get("effect.capability")
                .and_then(Value::as_str),
            Some(METRIC_CAPABILITY_ID)
        );
        assert_eq!(
            record
                .metadata()
                .get("effect.stage.required")
                .and_then(Value::as_str),
            Some(required_stage.as_str())
        );
        assert_eq!(
            record
                .metadata()
                .get("effect.stage.actual")
                .and_then(Value::as_str),
            Some("stable")
        );
        assert!(
            record
                .metadata()
                .get("effect.required_effects")
                .and_then(Value::as_array)
                .map(|array| array.iter().any(|value| value == "audit"))
                .unwrap_or(false),
            "required effects should include audit"
        );
        assert_eq!(
            record
                .metadata()
                .get("metric_point.tag.unit")
                .and_then(Value::as_str),
            Some("ms")
        );
        assert_eq!(
            record
                .metadata()
                .get("metric_point.audit_id")
                .and_then(Value::as_str),
            Some("audit-xyz")
        );
    }

    #[test]
    fn stage_mismatch_produces_guard_diagnostic() {
        let metric = metric_point("latency.mean", 21.0_f64);
        let required_effects = metric_required_effects();
        let error =
            MetricsStageGuard::verify(StageRequirement::Exact(StageId::Beta), &required_effects)
                .expect_err("beta requirement should fail");
        let diagnostic = stage_mismatch_diagnostic(
            &metric,
            StageRequirement::Exact(StageId::Beta),
            &required_effects,
            error,
        );
        assert_eq!(diagnostic.code, "effects.contract.stage_mismatch");
        assert!(
            diagnostic
                .audit_metadata
                .get("metric_point.name")
                .and_then(Value::as_str)
                .is_some(),
            "metric metadata should be present"
        );
        assert_eq!(
            diagnostic
                .extensions
                .get("effects.contract.capability")
                .and_then(Value::as_str),
            Some(METRIC_CAPABILITY_ID)
        );
    }
}
