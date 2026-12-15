//! Builds audit metadata for `std.system.*`.
//!
//! Adds process and signal events to [`AuditEnvelope`](crate::audit::AuditEnvelope).
//! Use [`insert_process_audit_metadata`](crate::system::audit::insert_process_audit_metadata) and [`insert_signal_audit_metadata`](crate::system::audit::insert_signal_audit_metadata).

use serde_json::{Map as JsonMap, Number, Value};

use crate::audit::AuditEnvelope;
use crate::platform::process::{exit_status_value, PlatformChild};
use crate::runtime::Signal;

use super::process::{Command, ExitStatus, ProcessId};
use super::signal::SignalDetail;

/// Event domain for `std.system.*` audit metadata.
const SYSTEM_EVENT_DOMAIN: &str = "platform.system";
/// Sentinel value indicating that the raw signal code was masked.
const RAW_CODE_MASKED: &str = "masked";

/// Process audit event.
///
/// # Examples
///
/// ```
/// use reml_runtime::system::audit::ProcessAuditEvent;
/// let event = ProcessAuditEvent::Spawn;
/// assert!(matches!(event, ProcessAuditEvent::Spawn));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessAuditEvent {
    /// Process startup.
    Spawn,
    /// Waiting for a process.
    Wait,
    /// Process exit.
    Kill,
    /// Ownership transfer between process APIs.
    Transfer,
}

impl ProcessAuditEvent {
    /// Returns the event kind used in audit metadata.
    fn as_str(self) -> &'static str {
        match self {
            ProcessAuditEvent::Spawn => "process.spawn",
            ProcessAuditEvent::Wait => "process.wait",
            ProcessAuditEvent::Kill => "process.kill",
            ProcessAuditEvent::Transfer => "process.transfer",
        }
    }
}

/// Process audit information.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::PathBuf;
/// use reml_runtime::system::audit::{ProcessAuditEvent, ProcessAuditInfo};
/// use reml_runtime::system::process::Command;
///
/// let program = PathBuf::try_from("/bin/echo").expect("valid path");
/// let command = Command::new(program);
/// let info = ProcessAuditInfo {
///     event: ProcessAuditEvent::Spawn,
///     pid: None,
///     command: Some(&command),
///     exit_status: None,
///     signal: None,
/// };
/// assert_eq!(info.event, ProcessAuditEvent::Spawn);
/// ```
pub struct ProcessAuditInfo<'a> {
    /// Audit event kind.
    pub event: ProcessAuditEvent,
    /// Target process ID.
    pub pid: Option<ProcessId>,
    /// Command used to start the process.
    pub command: Option<&'a Command>,
    /// Exit code.
    pub exit_status: Option<ExitStatus>,
    /// Signal that terminated the process.
    pub signal: Option<Signal>,
}

/// Inserts process audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::audit::AuditEnvelope;
/// use reml_runtime::path::PathBuf;
/// use reml_runtime::system::audit::{
///     insert_process_audit_metadata, ProcessAuditEvent, ProcessAuditInfo,
/// };
/// use reml_runtime::system::process::{Command, ProcessId};
///
/// let program = PathBuf::try_from("/bin/echo").expect("valid path");
/// let command = Command::new(program);
/// let mut envelope = AuditEnvelope::new();
/// let info = ProcessAuditInfo {
///     event: ProcessAuditEvent::Spawn,
///     pid: Some(42 as ProcessId),
///     command: Some(&command),
///     exit_status: None,
///     signal: None,
/// };
///
/// insert_process_audit_metadata(&mut envelope, &info);
/// assert_eq!(
///     envelope.metadata.get("event.kind").and_then(|value| value.as_str()),
///     Some("process.spawn"),
/// );
/// ```
///
/// # Notes
///
/// - Replaces any existing key of the same name in `envelope.metadata`.
pub fn insert_process_audit_metadata(envelope: &mut AuditEnvelope, info: &ProcessAuditInfo<'_>) {
    let command_value = info
        .command
        .map(format_command)
        .map(Value::String)
        .unwrap_or(Value::Null);

    envelope.metadata.insert(
        "event.kind".into(),
        Value::String(info.event.as_str().into()),
    );
    envelope.metadata.insert(
        "event.domain".into(),
        Value::String(SYSTEM_EVENT_DOMAIN.into()),
    );
    envelope
        .metadata
        .insert("process.command".into(), command_value);
    insert_optional_i64(&mut envelope.metadata, "process.pid", info.pid);
    insert_optional_i64(
        &mut envelope.metadata,
        "process.exit_status",
        info.exit_status,
    );
    if let Some(signal) = info.signal {
        insert_optional_i64(&mut envelope.metadata, "process.signal", Some(signal));
    }
}

pub(crate) fn record_process_outcome(
    event: ProcessAuditEvent,
    child: &PlatformChild,
    exit_status: Option<ExitStatus>,
    signal: Option<Signal>,
    error: Option<&str>,
) {
    emit_process_event(
        process_event(event, Some(child), exit_status, signal),
        error,
    );
}

pub(crate) fn record_process_transfer(
    child: Option<&PlatformChild>,
    operation: &str,
    error: Option<&str>,
) {
    let exit_status = child
        .and_then(PlatformChild::cached_exit_status)
        .map(exit_status_value);
    let mut envelope = process_event(ProcessAuditEvent::Transfer, child, exit_status, None);
    envelope.insert_metadata("process.operation", Value::String(operation.into()));
    emit_process_event(envelope, error);
}

fn process_event(
    event: ProcessAuditEvent,
    child: Option<&PlatformChild>,
    exit_status: Option<ExitStatus>,
    signal: Option<Signal>,
) -> AuditEnvelope {
    let identity = child.map(PlatformChild::audit_identity);
    let mut envelope = AuditEnvelope::new();
    insert_process_audit_metadata(
        &mut envelope,
        &ProcessAuditInfo {
            event,
            pid: identity.map(|(pid, _)| i64::from(pid)),
            command: None,
            exit_status,
            signal,
        },
    );
    if let Some((_, program)) = identity {
        envelope.insert_metadata(
            "process.command",
            Value::String(program.to_string_lossy().into_owned()),
        );
    }
    envelope
}

fn emit_process_event(mut envelope: AuditEnvelope, error: Option<&str>) {
    use ::time::{format_description::well_known::Rfc3339, OffsetDateTime};

    if let Some(error) = error {
        envelope.insert_metadata("process.error_kind", Value::String(error.into()));
    }
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    crate::capability::CapabilityRegistry::registry()
        .record_capability_audit_event(crate::audit::AuditEvent::new(timestamp, envelope));
}

/// Signal audit event.
///
/// # Examples
///
/// ```
/// use reml_runtime::system::audit::SignalAuditEvent;
/// let event = SignalAuditEvent::Raise;
/// assert!(matches!(event, SignalAuditEvent::Raise));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalAuditEvent {
    /// Signal sent to another process.
    Send,
    /// Signal received while waiting.
    Wait,
    /// Signal sent to the current process.
    Raise,
}

impl SignalAuditEvent {
    /// Returns the event kind used in audit metadata.
    fn as_str(self) -> &'static str {
        match self {
            SignalAuditEvent::Send => "signal.send",
            SignalAuditEvent::Wait => "signal.wait",
            SignalAuditEvent::Raise => "signal.raise",
        }
    }
}

/// Signal audit information.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::Signal;
/// use reml_runtime::system::audit::{SignalAuditEvent, SignalAuditInfo};
///
/// let info = SignalAuditInfo {
///     event: SignalAuditEvent::Send,
///     signal: 2 as Signal,
///     target_pid: None,
///     detail: None,
///     raw_code_policy: None,
/// };
/// assert_eq!(info.event, SignalAuditEvent::Send);
/// ```
pub struct SignalAuditInfo<'a> {
    /// Audit event kind.
    pub event: SignalAuditEvent,
    /// Target signal.
    pub signal: Signal,
    /// Destination process ID.
    pub target_pid: Option<ProcessId>,
    /// Details of the received signal.
    pub detail: Option<&'a SignalDetail>,
    /// Emits the numeric value only when `signal.raw_code = "allow"`.
    pub raw_code_policy: Option<&'a str>,
}

/// Inserts signal audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::audit::AuditEnvelope;
/// use reml_runtime::runtime::Signal;
/// use reml_runtime::system::audit::{
///     insert_signal_audit_metadata, SignalAuditEvent, SignalAuditInfo,
/// };
///
/// let mut envelope = AuditEnvelope::new();
/// let info = SignalAuditInfo {
///     event: SignalAuditEvent::Raise,
///     signal: 2 as Signal,
///     target_pid: None,
///     detail: None,
///     raw_code_policy: None,
/// };
///
/// insert_signal_audit_metadata(&mut envelope, &info);
/// assert_eq!(
///     envelope.metadata.get("event.kind").and_then(|value| value.as_str()),
///     Some("signal.raise"),
/// );
/// ```
///
/// # Notes
///
/// - Stores null in `signal.raw_code` when `detail` is `None`.
/// - Omits `detail.payload` or `detail.timestamp` if serialization fails.
/// - Replaces any existing key of the same name in `envelope.metadata`.
pub fn insert_signal_audit_metadata(envelope: &mut AuditEnvelope, info: &SignalAuditInfo<'_>) {
    envelope.metadata.insert(
        "event.kind".into(),
        Value::String(info.event.as_str().into()),
    );
    envelope.metadata.insert(
        "event.domain".into(),
        Value::String(SYSTEM_EVENT_DOMAIN.into()),
    );
    insert_optional_i64(&mut envelope.metadata, "signal.signal", Some(info.signal));
    insert_optional_i64(&mut envelope.metadata, "signal.target_pid", info.target_pid);

    if let Some(detail) = info.detail {
        insert_optional_i64(&mut envelope.metadata, "signal.sender", detail.info.sender);
        insert_optional_i64(
            &mut envelope.metadata,
            "signal.source_pid",
            detail.source_pid,
        );
        envelope.metadata.insert(
            "signal.raw_code".into(),
            signal_raw_code_value(detail.raw_code, info.raw_code_policy),
        );
        if let Some(payload) = detail.payload.as_ref() {
            envelope
                .metadata
                .insert("signal.payload".into(), payload.clone());
        }
        if let Some(timestamp) = detail.timestamp {
            if let Ok(value) = serde_json::to_value(timestamp) {
                envelope.metadata.insert("signal.timestamp".into(), value);
            }
        }
    } else {
        envelope
            .metadata
            .insert("signal.raw_code".into(), Value::Null);
    }
}

/// Joins the command and arguments with spaces for display.
fn format_command(command: &Command) -> String {
    let mut parts = Vec::with_capacity(1 + command.args.len());
    parts.push(command.program.to_string_lossy().to_string());
    parts.extend(command.args.iter().cloned());
    parts.join(" ")
}

/// Converts an optional integer to JSON and inserts it.
fn insert_optional_i64(map: &mut JsonMap<String, Value>, key: &str, value: Option<i64>) {
    let value = match value {
        Some(value) => Value::Number(Number::from(value)),
        None => Value::Null,
    };
    map.insert(key.into(), value);
}

/// Selects `signal.raw_code` from the raw code and output policy.
fn signal_raw_code_value(raw_code: Option<i64>, raw_code_policy: Option<&str>) -> Value {
    let allow_raw_code = raw_code_policy
        .map(str::trim)
        .map(|value| value.eq_ignore_ascii_case("allow"))
        .unwrap_or(false);
    match raw_code {
        Some(code) if allow_raw_code => Value::Number(Number::from(code)),
        Some(_) => Value::String(RAW_CODE_MASKED.to_string()),
        None => Value::Null,
    }
}
