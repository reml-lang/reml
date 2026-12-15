#![cfg(feature = "time")]
#![expect(
    clippy::result_large_err,
    reason = "tests exercise the complete structured time diagnostic payload by value"
)]

use reml_runtime::{
    diagnostics::{emit_metric, metric_point},
    parse::combinator::{InputPosition, Span},
    time::{
        time_error_to_diagnostic, time_error_to_parse_error, time_result_to_diagnostic, Duration,
        TimeError, TimeResult, Timestamp,
    },
};
use serde_json::Value;

#[test]
fn time_error_to_diagnostic_records_phase_and_kind() {
    let error = TimeError::invalid_format("unsupported pattern").with_format_pattern("[year]");
    let diagnostic = time_error_to_diagnostic(error, "format");
    assert_eq!(diagnostic.code, "time.invalid_format");
    assert_eq!(diagnostic.domain, "time");
    assert_eq!(
        diagnostic
            .extensions
            .get("time.phase")
            .and_then(Value::as_str),
        Some("format")
    );
    assert_eq!(
        diagnostic
            .extensions
            .get("time.kind")
            .and_then(Value::as_str),
        Some("invalid_format")
    );
}

#[test]
fn time_error_to_parse_error_carries_time_extensions() {
    let span = Span::new(
        InputPosition {
            byte: 10,
            line: 2,
            column: 5,
        },
        InputPosition {
            byte: 12,
            line: 2,
            column: 7,
        },
    );
    let error = TimeError::invalid_timezone("bad tz").with_timezone("UTC+99:99");
    let parse_error = time_error_to_parse_error(span, &error, "parse");
    assert_eq!(parse_error.code, Some("time.invalid_timezone"));
    assert_eq!(
        parse_error
            .extensions
            .get("time.phase")
            .and_then(Value::as_str),
        Some("parse")
    );
    let time = parse_error
        .extensions
        .get("time")
        .and_then(Value::as_object)
        .expect("time metadata");
    assert_eq!(
        time.get("timezone").and_then(Value::as_str),
        Some("UTC+99:99")
    );
}

#[test]
fn time_result_to_diagnostic_converts_err_path() {
    let result: TimeResult<()> = Err(TimeError::time_overflow("overflow"));
    let diagnostic = time_result_to_diagnostic(result, "parse").expect_err("err path");
    assert_eq!(diagnostic.code, "time.overflow");
    assert_eq!(diagnostic.domain, "parser");
}

#[test]
fn time_error_to_diagnostic_code_mapping_is_stable() {
    let cases = [
        (
            TimeError::system_clock_unavailable("clock unavailable"),
            "time.system_clock_unavailable",
        ),
        (
            TimeError::invalid_timezone("invalid timezone"),
            "time.invalid_timezone",
        ),
        (TimeError::time_overflow("overflow"), "time.overflow"),
        (
            TimeError::invalid_format("invalid format"),
            "time.invalid_format",
        ),
    ];

    for (error, expected_code) in cases {
        let diagnostic = time_error_to_diagnostic(error, "timezone");
        assert_eq!(diagnostic.code, expected_code);
        assert_eq!(diagnostic.domain, "time");
    }
}

#[test]
fn time_error_to_diagnostic_preserves_format_metadata() {
    let error = TimeError::invalid_format("bad pattern")
        .with_format_pattern("[year]-[month]")
        .with_locale("ja-JP");
    let diagnostic = time_error_to_diagnostic(error, "format");

    assert_eq!(diagnostic.code, "time.invalid_format");
    assert_eq!(diagnostic.domain, "time");
    assert_eq!(
        diagnostic
            .extensions
            .get("time.phase")
            .and_then(Value::as_str),
        Some("format")
    );
    assert_eq!(
        diagnostic
            .extensions
            .get("time.kind")
            .and_then(Value::as_str),
        Some("invalid_format")
    );

    let time = diagnostic
        .extensions
        .get("time")
        .and_then(Value::as_object)
        .expect("time metadata");
    assert_eq!(
        time.get("format_pattern").and_then(Value::as_str),
        Some("[year]-[month]")
    );
    assert_eq!(time.get("locale").and_then(Value::as_str), Some("ja-JP"));
}

#[test]
fn metric_point_time_values_emit_required_metadata() {
    let metric = metric_point("time.sleep.duration", Duration::from_millis(120))
        .with_tag("unit", "ms")
        .with_audit_id("audit-time-1");
    let mut captured = None;
    let mut sink = |record: &reml_runtime::diagnostics::MetricAuditRecord| {
        captured = Some(record.clone());
        Ok(())
    };
    emit_metric(metric, &mut sink).expect("emit metric");
    let record = captured.expect("captured metric audit record");
    assert_eq!(record.metric.name, "time.sleep.duration");
    assert_eq!(
        record
            .metadata
            .get("metric_point.kind")
            .and_then(Value::as_str),
        Some("duration")
    );
    assert_eq!(
        record
            .metadata
            .get("effect.stage.required")
            .and_then(Value::as_str),
        Some("stable")
    );
    assert_eq!(
        record
            .metadata
            .get("effect.stage.actual")
            .and_then(Value::as_str),
        Some("stable")
    );
}

#[test]
fn metric_point_timestamp_value_is_supported() {
    let ts = Timestamp::from_parts(42, 5);
    let metric = metric_point("time.now.timestamp", ts);
    let mut captured = None;
    let mut sink = |record: &reml_runtime::diagnostics::MetricAuditRecord| {
        captured = Some(record.clone());
        Ok(())
    };
    emit_metric(metric, &mut sink).expect("emit metric");
    let record = captured.expect("captured");
    assert_eq!(
        record
            .metadata
            .get("metric_point.kind")
            .and_then(Value::as_str),
        Some("timestamp")
    );
}
