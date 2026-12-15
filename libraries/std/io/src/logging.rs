//! Minimal `std.io` audit logging integration.

use std::path::Path;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Number, Value};

use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};

use super::{facade::IoLogEvent, time_env_snapshot};

type IoLogDiagnosticResult<T> = Result<T, Box<GuardDiagnostic>>;

/// Record sent to the audit sink by `log_io`.
#[derive(Debug, Clone, PartialEq)]
pub struct IoAuditRecord {
    /// Event name.
    pub event: String,
    /// Audit metadata.
    pub metadata: Map<String, Value>,
}

/// Sink for an `IoAuditRecord`.
pub trait IoAuditSink {
    /// Processes an audit record.
    fn emit_io(&mut self, record: &IoAuditRecord) -> IoLogDiagnosticResult<()>;
}

impl<F> IoAuditSink for F
where
    F: FnMut(&IoAuditRecord) -> IoLogDiagnosticResult<()>,
{
    fn emit_io(&mut self, record: &IoAuditRecord) -> IoLogDiagnosticResult<()> {
        self(record)
    }
}

/// Emits an I/O audit record from the event, path, and duration.
pub fn log_io<S>(
    event: impl AsRef<str>,
    path: Option<&Path>,
    duration: Duration,
    audit: &mut S,
) -> IoLogDiagnosticResult<()>
where
    S: IoAuditSink,
{
    let mut io_event = IoLogEvent::new(event.as_ref().to_string());
    if let Some(path) = path {
        io_event = io_event.with_path(path.to_path_buf());
    }
    log_io_event(io_event, duration, audit)
}

/// Emits an I/O audit record from an `IoLogEvent`.
pub fn log_io_event<S>(
    event: IoLogEvent,
    duration: Duration,
    audit: &mut S,
) -> IoLogDiagnosticResult<()>
where
    S: IoAuditSink,
{
    let record = build_record(event, duration);
    audit.emit_io(&record)
}

fn build_record(event: IoLogEvent, duration: Duration) -> IoAuditRecord {
    let env = time_env_snapshot();
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis().to_string())
        .unwrap_or_else(|_| "0".to_string());
    let mut metadata = Map::new();
    metadata.insert("event.kind".into(), Value::String("io.log".into()));
    metadata.insert("io.event".into(), Value::String(event.operation.clone()));
    metadata.insert(
        "io.duration_ns".into(),
        Value::Number(Number::from(
            u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX),
        )),
    );
    metadata.insert(
        "io.duration_ms".into(),
        Value::Number(Number::from(duration.as_millis() as u64)),
    );
    metadata.insert("io.helper".into(), Value::String("log_io".into()));
    metadata.insert("timestamp".into(), Value::String(timestamp));
    metadata.insert(
        "io.severity".into(),
        Value::String(severity_label(event.severity).into()),
    );

    if let Some(path) = event.path {
        metadata.insert(
            "io.path".into(),
            Value::String(path.to_string_lossy().into_owned()),
        );
    }
    if let Some(bytes) = event.bytes {
        metadata.insert("io.bytes".into(), Value::Number(Number::from(bytes)));
    }
    if let Some(capability) = event.capability {
        metadata.insert("io.capability".into(), Value::String(capability));
    }
    if let Some(message) = event.message {
        metadata.insert("io.message".into(), Value::String(message));
    }
    if let Some(timezone) = env.timezone_env() {
        metadata.insert(
            "io.timezone_env".into(),
            Value::String(timezone.to_string()),
        );
    }
    if let Some(locale) = env.locale_env() {
        metadata.insert("io.locale_env".into(), Value::String(locale.to_string()));
    }
    metadata.insert(
        "io.platform".into(),
        Value::String(env.platform().to_string()),
    );

    IoAuditRecord {
        event: event.operation,
        metadata,
    }
}

fn severity_label(severity: DiagnosticSeverity) -> &'static str {
    match severity {
        DiagnosticSeverity::Error => "error",
        DiagnosticSeverity::Warning => "warning",
        DiagnosticSeverity::Info => "info",
        DiagnosticSeverity::Hint => "hint",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::ensure::DiagnosticSeverity;

    #[test]
    fn log_io_emits_expected_metadata_keys() {
        let mut captured: Option<IoAuditRecord> = None;
        let mut sink = |record: &IoAuditRecord| {
            captured = Some(record.clone());
            Ok(())
        };

        log_io(
            "config.load",
            Some(Path::new("/tmp/config.toml")),
            Duration::from_millis(12),
            &mut sink,
        )
        .expect("log_io should succeed");

        let record = captured.expect("record should be captured");
        assert_eq!(record.event, "config.load");
        assert_eq!(
            record.metadata.get("event.kind").and_then(Value::as_str),
            Some("io.log")
        );
        assert_eq!(
            record.metadata.get("io.path").and_then(Value::as_str),
            Some("/tmp/config.toml")
        );
        assert_eq!(
            record.metadata.get("io.severity").and_then(Value::as_str),
            Some("info")
        );
    }

    #[test]
    fn log_io_event_keeps_capability_and_message() {
        let mut captured: Option<IoAuditRecord> = None;
        let mut sink = |record: &IoAuditRecord| {
            captured = Some(record.clone());
            Ok(())
        };

        let event = IoLogEvent::new("io.copy")
            .with_capability("io.fs.write")
            .with_bytes(64)
            .with_severity(DiagnosticSeverity::Warning)
            .with_message("partial write");

        log_io_event(event, Duration::from_millis(1), &mut sink).expect("emit");
        let record = captured.expect("record should be captured");
        assert_eq!(
            record.metadata.get("io.capability").and_then(Value::as_str),
            Some("io.fs.write")
        );
        assert_eq!(
            record.metadata.get("io.message").and_then(Value::as_str),
            Some("partial write")
        );
        assert_eq!(
            record.metadata.get("io.severity").and_then(Value::as_str),
            Some("warning")
        );
    }
}
