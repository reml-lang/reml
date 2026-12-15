use insta::assert_yaml_snapshot;
use reml_runtime::{
    audit::AuditEnvelope,
    io::{
        copy_runtime_bridge_paths, log_io, log_io_event, IoAuditRecord, IoContext, IoError,
        IoErrorKind, IoLogEvent, Reader as IoReader, Writer as IoWriter,
    },
    prelude::{
        ensure::{DiagnosticSeverity, IntoDiagnostic},
        iter::EffectLabels,
    },
};
use serde_json::{json, Value};
use std::io::{self, Read as StdRead, Write as StdWrite};
use std::path::Path;
use std::time::Duration;

const EXPECTED_JSON: &str = include_str!("expected/io_error_open.json");
const COPY_MISSING_SOURCE_EXPECTED_JSON: &str =
    include_str!("expected/io_error_copy_missing_source.json");
#[cfg(target_family = "unix")]
const COPY_WRITE_FAILURE_EXPECTED_JSON: &str =
    include_str!("expected/io_error_copy_write_failure.json");
const SAMPLE_PATH: &str = "/tmp/config.toml";
const LOG_IO_BRIDGE_FIXTURE_PATH: &str =
    "reports/build-artifacts/stdlib-rebuild-pipeline/core-io-log-bridge/runtime-fixture/config.toml";

#[test]
fn io_error_into_diagnostic_matches_expected_subset() {
    let timestamp = IoContext::new("with_reader").timestamp();
    let mut context = IoContext::new("with_reader")
        .with_path(SAMPLE_PATH)
        .with_capability("io.fs.read")
        .with_bytes_processed(128)
        .with_timestamp(timestamp);
    context.set_effects(sample_effects());

    let actual = IoError::new(IoErrorKind::NotFound, "failed to open file")
        .with_path(SAMPLE_PATH)
        .with_context(context)
        .into_diagnostic()
        .into_json();

    let expected: Value =
        serde_json::from_str(EXPECTED_JSON).expect("expected diagnostic JSON should parse");

    assert_contains(&actual, &expected);
}

#[test]
fn io_error_with_glob_context_includes_metadata() {
    let mut context = IoContext::new("path.glob")
        .with_capability("io.fs.read")
        .with_glob_pattern("/tmp/**/*.reml");
    context.set_glob_offending_path("/tmp/missing");
    let diagnostic = IoError::new(IoErrorKind::NotFound, "glob failure")
        .with_context(context)
        .into_diagnostic()
        .into_json();

    let expected = json!({
        "code": "path.glob.io_error",
        "extensions": {
            "io": {
                "glob": {
                    "pattern": "/tmp/**/*.reml",
                    "offending_path": "/tmp/missing"
                }
            }
        },
        "audit": {
            "io.glob.pattern": "/tmp/**/*.reml",
            "io.glob.offending_path": "/tmp/missing"
        }
    });

    assert_contains(&diagnostic, &expected);
}

#[test]
fn copy_bridge_missing_source_diagnostic_matches_expected_subset() {
    let temp = tempfile::tempdir().expect("temp dir");
    let src = temp.path().join("missing.txt");
    let dst = temp.path().join("output.txt");

    let actual = copy_runtime_bridge_paths(&src, &dst)
        .expect_err("missing source should surface IoError")
        .into_diagnostic()
        .into_json();
    let escaped_src = serde_json::to_string(&src.display().to_string())
        .expect("source path should encode as JSON");
    let expected_json = COPY_MISSING_SOURCE_EXPECTED_JSON.replace("\"__SRC__\"", &escaped_src);
    let expected: Value =
        serde_json::from_str(&expected_json).expect("expected diagnostic JSON should parse");

    assert_contains(&actual, &expected);
}

#[cfg(target_family = "unix")]
#[test]
fn copy_bridge_write_failure_diagnostic_matches_expected_subset() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().expect("temp dir");
    let src = temp.path().join("input.txt");
    let protected_root = temp.path().join("protected-root");
    let dst = protected_root.join("output.txt");
    std::fs::write(&src, b"blocked").expect("write source fixture");
    std::fs::create_dir_all(&protected_root).expect("create protected root");
    let mut permissions = std::fs::metadata(&protected_root)
        .expect("metadata should exist")
        .permissions();
    permissions.set_mode(0o555);
    std::fs::set_permissions(&protected_root, permissions).expect("chmod protected root");

    let actual = copy_runtime_bridge_paths(&src, &dst)
        .expect_err("unwritable destination should surface IoError")
        .into_diagnostic()
        .into_json();

    let mut restore_permissions = std::fs::metadata(&protected_root)
        .expect("metadata should exist")
        .permissions();
    restore_permissions.set_mode(0o755);
    std::fs::set_permissions(&protected_root, restore_permissions)
        .expect("restore protected root permissions");

    let expected: Value = serde_json::from_str(
        &COPY_WRITE_FAILURE_EXPECTED_JSON.replace("__DST__", &dst.display().to_string()),
    )
    .expect("expected diagnostic JSON should parse");

    assert_contains(&actual, &expected);
}

#[test]
fn unsupported_platform_error_includes_platform_metadata() {
    let context = IoContext::new("watch").with_capability("watcher.fschange");
    let diagnostic = IoError::new(IoErrorKind::UnsupportedPlatform, "watcher feature disabled")
        .with_context(context)
        .with_platform("test-os")
        .with_feature("watcher.fschange")
        .into_diagnostic()
        .into_json();

    let io_extensions = diagnostic
        .get("extensions")
        .and_then(|value| value.get("io"))
        .expect("diagnostic should have io extensions");
    assert_eq!(
        io_extensions
            .get("platform")
            .and_then(Value::as_str)
            .expect("platform key missing"),
        "test-os"
    );
    assert_eq!(
        io_extensions
            .get("feature")
            .and_then(Value::as_str)
            .expect("feature key missing"),
        "watcher.fschange"
    );

    let audit_metadata = diagnostic
        .get("audit")
        .expect("diagnostic should contain audit metadata");
    assert_eq!(
        audit_metadata
            .get("io.platform")
            .and_then(Value::as_str)
            .expect("audit io.platform missing"),
        "test-os"
    );
    assert_eq!(
        audit_metadata
            .get("io.feature")
            .and_then(Value::as_str)
            .expect("audit io.feature missing"),
        "watcher.fschange"
    );
}

#[test]
fn reader_error_carries_bytes_processed_in_context() {
    let mut reader = ForcedReadFailure;
    let mut buffer = [0_u8; 16];
    let error = <ForcedReadFailure as IoReader>::read(&mut reader, &mut buffer)
        .expect_err("reader failure should propagate");
    let context = error
        .context()
        .expect("IoContext must be attached to read failure");
    assert_eq!(
        context.bytes_processed(),
        Some(buffer.len() as u64),
        "bytes_processed should match requested buffer length"
    );
}

#[test]
fn writer_write_all_reports_bytes_processed_on_failure() {
    let mut writer = PartialWriteFailure::new(5);
    let payload = [0_u8; 10];
    let error = <PartialWriteFailure as IoWriter>::write_all(&mut writer, &payload)
        .expect_err("write_all should fail after partial progress");
    let context = error
        .context()
        .expect("IoContext must be attached to write failure");
    assert_eq!(
        context.bytes_processed(),
        Some(5),
        "bytes_processed should capture the committed bytes"
    );
}

#[test]
fn log_io_emits_core_metadata_contract() {
    let mut captured: Option<IoAuditRecord> = None;
    let mut sink = |record: &IoAuditRecord| {
        captured = Some(record.clone());
        Ok(())
    };

    log_io(
        "config.load",
        Some(Path::new("/tmp/config.toml")),
        Duration::from_millis(7),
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
        record.metadata.get("io.event").and_then(Value::as_str),
        Some("config.load")
    );
    assert_eq!(
        record.metadata.get("io.path").and_then(Value::as_str),
        Some("/tmp/config.toml")
    );
    assert_eq!(
        record.metadata.get("io.helper").and_then(Value::as_str),
        Some("log_io")
    );
}

#[test]
fn log_io_event_propagates_sink_failure() {
    let mut sink = |_record: &IoAuditRecord| {
        Err(Box::new(reml_runtime::prelude::ensure::GuardDiagnostic {
            code: "io.audit_sink_failed",
            domain: "runtime",
            severity: DiagnosticSeverity::Error,
            message: "forced sink failure".to_string(),
            notes: Vec::new(),
            extensions: serde_json::Map::new(),
            audit_metadata: serde_json::Map::new(),
        }))
    };

    let event = IoLogEvent::new("io.copy")
        .with_capability("io.fs.write")
        .with_bytes(128)
        .with_message("copy failed");
    let error = log_io_event(event, Duration::from_millis(3), &mut sink)
        .expect_err("sink error should propagate");
    assert_eq!(error.code, "io.audit_sink_failed");
}

#[test]
fn log_io_metadata_is_valid_audit_envelope() {
    let mut captured: Option<IoAuditRecord> = None;
    let mut sink = |record: &IoAuditRecord| {
        captured = Some(record.clone());
        Ok(())
    };

    log_io(
        "config.load",
        Some(Path::new("/tmp/config.toml")),
        Duration::from_millis(5),
        &mut sink,
    )
    .expect("log_io should succeed");

    let record = captured.expect("record should be captured");
    let envelope = AuditEnvelope::from_parts(
        record.metadata.clone(),
        None,
        None,
        Some("io.log_io".into()),
    );
    envelope
        .validate()
        .expect("log_io metadata should satisfy std.system.audit envelope contract");
}

#[test]
fn log_io_metadata_contract_snapshot_is_stable() {
    let mut captured: Option<IoAuditRecord> = None;
    let mut sink = |record: &IoAuditRecord| {
        captured = Some(record.clone());
        Ok(())
    };

    log_io(
        "config.load",
        Some(Path::new("/tmp/config.toml")),
        Duration::from_millis(5),
        &mut sink,
    )
    .expect("log_io should succeed");

    let record = captured.expect("record should be captured");
    let snapshot = log_io_contract_snapshot(&record);
    assert_yaml_snapshot!("log_io_metadata_contract", snapshot);
}

#[test]
fn log_io_matches_file_copy_bridge_metadata_subset() {
    let mut captured: Option<IoAuditRecord> = None;
    let mut sink = |record: &IoAuditRecord| {
        captured = Some(record.clone());
        Ok(())
    };

    log_io(
        "examples.practical.std_io.file_copy",
        Some(Path::new("/tmp/reml/sandbox/output.txt")),
        Duration::from_millis(11),
        &mut sink,
    )
    .expect("log_io should succeed");

    let record = captured.expect("record should be captured");
    assert_eq!(record.event, "examples.practical.std_io.file_copy");
    assert_eq!(
        record.metadata.get("io.event").and_then(Value::as_str),
        Some("examples.practical.std_io.file_copy")
    );
    assert_eq!(
        record.metadata.get("io.path").and_then(Value::as_str),
        Some("/tmp/reml/sandbox/output.txt")
    );
    assert_eq!(
        record.metadata.get("io.helper").and_then(Value::as_str),
        Some("log_io")
    );
    assert_eq!(
        record
            .metadata
            .get("io.duration_ms")
            .and_then(Value::as_u64),
        Some(11)
    );
    assert!(
        record
            .metadata
            .get("io.duration_ns")
            .and_then(Value::as_u64)
            .is_some(),
        "nanosecond duration should be recorded"
    );
    assert!(
        record
            .metadata
            .get("io.platform")
            .and_then(Value::as_str)
            .is_some(),
        "platform metadata should be attached"
    );
}

#[test]
fn log_io_matches_practical_log_bridge_contract() {
    let mut captured: Option<IoAuditRecord> = None;
    let mut sink = |record: &IoAuditRecord| {
        captured = Some(record.clone());
        Ok(())
    };

    log_io(
        "config.load",
        Some(Path::new(LOG_IO_BRIDGE_FIXTURE_PATH)),
        Duration::from_millis(7),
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
        record.metadata.get("io.event").and_then(Value::as_str),
        Some("config.load")
    );
    assert_eq!(
        record.metadata.get("io.path").and_then(Value::as_str),
        Some(LOG_IO_BRIDGE_FIXTURE_PATH)
    );
    assert_eq!(
        record.metadata.get("io.helper").and_then(Value::as_str),
        Some("log_io")
    );
    assert!(
        record.metadata.contains_key("io.duration_ms"),
        "millisecond duration metadata should be attached"
    );
    assert!(
        record.metadata.contains_key("io.duration_ns"),
        "nanosecond duration metadata should be attached"
    );
}

fn sample_effects() -> EffectLabels {
    EffectLabels {
        mem: false,
        mutating: false,
        debug: false,
        async_pending: false,
        audit: false,
        cell: false,
        rc: false,
        unicode: false,
        io: true,
        io_blocking: true,
        io_async: false,
        security: false,
        transfer: false,
        fs_sync: false,
        mem_bytes: 0,
        predicate_calls: 0,
        rc_ops: 0,
        time: false,
        time_calls: 0,
        io_blocking_calls: 1,
        io_async_calls: 0,
        fs_sync_calls: 0,
        security_events: 0,
    }
}

fn assert_contains(actual: &Value, expected: &Value) {
    match expected {
        Value::Object(expected_map) => {
            let actual_map = actual
                .as_object()
                .expect("actual JSON should contain an object");
            for (key, expected_value) in expected_map {
                let actual_value = actual_map
                    .get(key)
                    .unwrap_or_else(|| panic!("missing key `{key}` in diagnostic JSON"));
                assert_contains(actual_value, expected_value);
            }
        }
        Value::Array(expected_array) => {
            let actual_array = actual
                .as_array()
                .expect("actual JSON should contain an array");
            for (index, expected_value) in expected_array.iter().enumerate() {
                let actual_value = actual_array
                    .get(index)
                    .unwrap_or_else(|| panic!("missing index {index} in diagnostic JSON array"));
                assert_contains(actual_value, expected_value);
            }
        }
        _ => assert_eq!(
            actual, expected,
            "diagnostic value mismatch (expected {expected:?}, got {actual:?})"
        ),
    }
}

fn log_io_contract_snapshot(record: &IoAuditRecord) -> Value {
    let mut metadata = serde_json::Map::new();
    metadata.insert(
        "event.kind".to_string(),
        record
            .metadata
            .get("event.kind")
            .cloned()
            .unwrap_or(Value::Null),
    );
    metadata.insert(
        "io.event".to_string(),
        record
            .metadata
            .get("io.event")
            .cloned()
            .unwrap_or(Value::Null),
    );
    metadata.insert(
        "io.path".to_string(),
        record
            .metadata
            .get("io.path")
            .cloned()
            .unwrap_or(Value::Null),
    );
    metadata.insert(
        "io.helper".to_string(),
        record
            .metadata
            .get("io.helper")
            .cloned()
            .unwrap_or(Value::Null),
    );
    metadata.insert(
        "io.severity".to_string(),
        record
            .metadata
            .get("io.severity")
            .cloned()
            .unwrap_or(Value::Null),
    );
    metadata.insert(
        "io.duration_ms".to_string(),
        record
            .metadata
            .get("io.duration_ms")
            .cloned()
            .unwrap_or(Value::Null),
    );
    metadata.insert(
        "io.duration_ns".to_string(),
        record
            .metadata
            .get("io.duration_ns")
            .cloned()
            .unwrap_or(Value::Null),
    );
    metadata.insert(
        "timestamp".to_string(),
        Value::String("<dynamic>".to_string()),
    );

    let mut required_keys = vec![
        "event.kind".to_string(),
        "io.duration_ms".to_string(),
        "io.duration_ns".to_string(),
        "io.event".to_string(),
        "io.helper".to_string(),
        "io.path".to_string(),
        "io.severity".to_string(),
        "timestamp".to_string(),
    ];
    required_keys.sort();

    json!({
        "event": record.event,
        "required_keys": required_keys,
        "metadata": Value::Object(metadata),
    })
}

struct ForcedReadFailure;

impl StdRead for ForcedReadFailure {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "forced read failure",
        ))
    }
}

struct PartialWriteFailure {
    chunk: usize,
    wrote_once: bool,
}

impl PartialWriteFailure {
    fn new(chunk: usize) -> Self {
        Self {
            chunk,
            wrote_once: false,
        }
    }
}

impl StdWrite for PartialWriteFailure {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if !self.wrote_once {
            self.wrote_once = true;
            Ok(self.chunk.min(buf.len()))
        } else {
            Err(io::Error::other("forced write failure"))
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
