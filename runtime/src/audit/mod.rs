//! Audit event types and metadata validation for `std.system.audit`.
//!
//! Defines the shared audit log format in [`AuditEnvelope`](crate::audit::AuditEnvelope) and [`AuditEvent`](crate::audit::AuditEvent)
//! and validates required metadata keys by `event.kind`.
//! Audit events correlate with diagnostics, while this module defines audit metadata and policy keys.
//!
//! This module implements the canonical emit, envelope, and policy contracts for `std.system.audit`.
//! The RuntimeAbi compatibility bridge and generated stdout bridge share the module as internal
//! migration layers. The public contract is documented under `std.system.audit`.

use crate::abi::AbiStrInput;
use crate::collections::audit_bridge::ChangeSet;
pub use crate::collections::audit_bridge::{map_diff_to_changes, set_diff_to_changes};
pub use crate::io::WatcherAuditSnapshot;
pub use crate::system::audit::{
    insert_process_audit_metadata, insert_signal_audit_metadata, ProcessAuditEvent,
    ProcessAuditInfo, SignalAuditEvent, SignalAuditInfo,
};
use once_cell::sync::Lazy;
use reml_contracts::net_http_audit;
pub use reml_runtime_core::audit::{
    AuditEnvelope, AuditEvent, AuditEventClassification, AuditEventKind,
};
mod file_sink;
pub(crate) use file_sink::FileAuditSink;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::ffi::c_void;
use std::fmt;
use std::io::Write as _;
use std::result::Result as StdResult;
use std::sync::Mutex;
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

/// Minimal C ABI string for Gate 5.
#[repr(C)]
pub struct RuntimeAbiString {
    pub data: *const i8,
    pub length: i64,
}

/// Temporary registry of RuntimeAbi compatibility audit events.
///
/// Internal state used by runtime tests to observe the RuntimeAbi compatibility path
/// and generated bridge contract separately from the canonical `std.system.audit` provider.
static GATE5_AUDIT_EVENTS: Lazy<Mutex<Vec<AuditEvent>>> = Lazy::new(|| Mutex::new(Vec::new()));

fn runtime_abi_string_to_string(value: RuntimeAbiString) -> String {
    let input = AbiStrInput::new(value.data.cast(), value.length);
    match unsafe { input.decode_utf8_lossy() } {
        Ok(text) => text.into_owned(),
        Err(error) => {
            let _stable_code = error.code().as_str();
            String::new()
        }
    }
}

pub fn take_runtime_abi_audit_events() -> Vec<AuditEvent> {
    let mut events = GATE5_AUDIT_EVENTS.lock().unwrap();
    events.drain(..).collect()
}

/// Audit event kind for `std.net.http`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NetHttpAuditEvent {
    /// 呼び出しの開始を記録する。
    Start,
    /// Records an HTTP request.
    #[default]
    Request,
    /// Records an HTTP response.
    Response,
    /// 呼び出しの終了を記録する。
    Finish,
}

impl NetHttpAuditEvent {
    fn as_kind(self) -> &'static str {
        match self {
            NetHttpAuditEvent::Start => net_http_audit::START,
            NetHttpAuditEvent::Request => net_http_audit::REQUEST,
            NetHttpAuditEvent::Response => net_http_audit::RESPONSE,
            NetHttpAuditEvent::Finish => net_http_audit::FINISH,
        }
    }
}

/// Input for building `std.net.http` audit metadata.
#[derive(Debug, Clone, Default)]
pub struct NetHttpAuditInfo<'a> {
    /// Kind of event to record.
    pub event: NetHttpAuditEvent,
    /// Target URL.
    pub url: Option<&'a str>,
    /// HTTP method.
    pub method: Option<&'a str>,
    /// Response status.
    pub status: Option<u16>,
    /// Request body size in bytes.
    pub request_bytes: Option<u64>,
    /// Response body size in bytes.
    pub response_bytes: Option<u64>,
    /// Elapsed time.
    pub elapsed_ms: Option<u64>,
}

/// Audit event kind for `std.net.socket.udp`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NetUdpAuditEvent {
    /// Records a UDP send.
    #[default]
    Send,
    /// Records a UDP receive.
    Receive,
}

impl NetUdpAuditEvent {
    fn as_kind(self) -> &'static str {
        match self {
            NetUdpAuditEvent::Send => "net.udp.send",
            NetUdpAuditEvent::Receive => "net.udp.receive",
        }
    }
}

/// Input for building `std.net.socket.udp` audit metadata.
#[derive(Debug, Clone, Default)]
pub struct NetUdpAuditInfo<'a> {
    /// Kind of event to record.
    pub event: NetUdpAuditEvent,
    /// Destination peer.
    pub peer: Option<&'a str>,
    /// Request body size in bytes.
    pub request_bytes: Option<u64>,
    /// Response body size in bytes.
    pub response_bytes: Option<u64>,
    /// Elapsed time.
    pub elapsed_ms: Option<u64>,
}

/// Input for building `std.net.socket.tcp.listen` audit metadata.
#[derive(Debug, Clone, Default)]
pub struct NetTcpListenAuditInfo<'a> {
    /// Target URL.
    pub url: Option<&'a str>,
    /// Bound listen port.
    pub listen_port: Option<u16>,
}

pub fn latest_runtime_abi_audit_event_kind() -> Option<String> {
    GATE5_AUDIT_EVENTS
        .lock()
        .unwrap()
        .last()
        .and_then(|event| event.event_kind().map(str::to_owned))
}

fn build_runtime_abi_audit_event(event_name: impl Into<String>) -> AuditEvent {
    let event_name = event_name.into();
    let mut metadata = Map::new();
    metadata.insert(
        EVENT_KIND_KEY.into(),
        Value::String(if event_name.trim().is_empty() {
            "runtime_abi.audit.emit".into()
        } else {
            event_name
        }),
    );
    metadata.insert("severity".into(), Value::String("info".into()));
    let envelope = AuditEnvelope::from_parts(
        metadata,
        Some("00000000-0000-0000-0000-000000000000".into()),
        None,
        Some("std.system.audit".into()),
    );
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut audit_event = AuditEvent::new(timestamp, envelope);
    audit_event.category = Some("std.system.audit".into());
    with_context(
        audit_event,
        AuditContext::new()
            .with_metadata("gate", Value::String("runtime_abi".into()))
            .with_metadata("source", Value::String("std.system.audit".into())),
    )
}

fn optional_str_value(value: Option<&str>) -> Value {
    value
        .map(|text| Value::String(text.to_string()))
        .unwrap_or(Value::Null)
}

fn optional_u64_value(value: Option<u64>) -> Value {
    value
        .map(|number| Value::Number(number.into()))
        .unwrap_or(Value::Null)
}

fn optional_u16_value(value: Option<u16>) -> Value {
    value
        .map(|number| Value::Number(number.into()))
        .unwrap_or(Value::Null)
}

/// Inserts essential audit metadata for an HTTP request or response.
pub fn insert_net_http_audit_metadata(envelope: &mut AuditEnvelope, info: &NetHttpAuditInfo<'_>) {
    envelope.insert_metadata("event.kind", Value::String(info.event.as_kind().into()));
    envelope.insert_metadata("event.domain", Value::String("std.net".into()));
    envelope.insert_metadata("net.url", optional_str_value(info.url));
    envelope.insert_metadata("net.method", optional_str_value(info.method));
    envelope.insert_metadata("net.status", optional_u16_value(info.status));
    envelope.insert_metadata("net.request_bytes", optional_u64_value(info.request_bytes));
    envelope.insert_metadata(
        "net.response_bytes",
        optional_u64_value(info.response_bytes),
    );
    envelope.insert_metadata("net.elapsed_ms", optional_u64_value(info.elapsed_ms));
}

/// Inserts essential audit metadata for a UDP send.
pub fn insert_net_udp_audit_metadata(envelope: &mut AuditEnvelope, info: &NetUdpAuditInfo<'_>) {
    envelope.insert_metadata("event.kind", Value::String(info.event.as_kind().into()));
    envelope.insert_metadata("event.domain", Value::String("std.net".into()));
    envelope.insert_metadata("net.peer", optional_str_value(info.peer));
    envelope.insert_metadata("net.request_bytes", optional_u64_value(info.request_bytes));
    envelope.insert_metadata(
        "net.response_bytes",
        optional_u64_value(info.response_bytes),
    );
    envelope.insert_metadata("net.elapsed_ms", optional_u64_value(info.elapsed_ms));
}

/// Inserts `std.net.socket.tcp.connect` audit metadata.
pub fn insert_net_tcp_connect_audit_metadata(
    envelope: &mut AuditEnvelope,
    url: Option<&str>,
    peer: Option<&str>,
    elapsed_ms: Option<u64>,
) {
    envelope.insert_metadata("event.kind", Value::String("net.tcp.connect".into()));
    envelope.insert_metadata("event.domain", Value::String("std.net".into()));
    envelope.insert_metadata("net.url", optional_str_value(url));
    envelope.insert_metadata("net.peer", optional_str_value(peer));
    envelope.insert_metadata("net.elapsed_ms", optional_u64_value(elapsed_ms));
}

/// Inserts `std.net.socket.tcp.listen` audit metadata.
pub fn insert_net_tcp_listen_audit_metadata(
    envelope: &mut AuditEnvelope,
    info: &NetTcpListenAuditInfo<'_>,
) {
    envelope.insert_metadata("event.kind", Value::String("net.tcp.listen".into()));
    envelope.insert_metadata("event.domain", Value::String("std.net".into()));
    envelope.insert_metadata("net.url", optional_str_value(info.url));
    envelope.insert_metadata("net.listen_port", optional_u16_value(info.listen_port));
}

const NET_HTTP_REQUEST_REQUIRED_KEYS: &[&str] = &[
    "net.url",
    "net.method",
    "net.request_bytes",
    "net.elapsed_ms",
];
const NET_HTTP_RESPONSE_REQUIRED_KEYS: &[&str] = &[
    "net.url",
    "net.status",
    "net.response_bytes",
    "net.elapsed_ms",
];
const NET_UDP_SEND_REQUIRED_KEYS: &[&str] = &["net.peer", "net.request_bytes", "net.elapsed_ms"];
const NET_UDP_RECEIVE_REQUIRED_KEYS: &[&str] =
    &["net.peer", "net.response_bytes", "net.elapsed_ms"];
const NET_TCP_CONNECT_REQUIRED_KEYS: &[&str] = &["net.url", "net.elapsed_ms"];
const NET_TCP_LISTEN_REQUIRED_KEYS: &[&str] = &["net.url", "net.listen_port"];

fn required_net_keys_for_event(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "net.http.request" => Some(NET_HTTP_REQUEST_REQUIRED_KEYS),
        "net.http.response" => Some(NET_HTTP_RESPONSE_REQUIRED_KEYS),
        "net.tcp.connect" => Some(NET_TCP_CONNECT_REQUIRED_KEYS),
        "net.tcp.listen" => Some(NET_TCP_LISTEN_REQUIRED_KEYS),
        "net.udp.send" => Some(NET_UDP_SEND_REQUIRED_KEYS),
        "net.udp.receive" => Some(NET_UDP_RECEIVE_REQUIRED_KEYS),
        _ => None,
    }
}

/// Produces a warning envelope for missing required `std.net` audit metadata.
///
/// Warns only when a key is absent. A key with a `null` value is present.
pub fn build_net_missing_metadata_warning(
    envelope: &AuditEnvelope,
    helper: &str,
) -> Option<AuditEnvelope> {
    let source_kind = envelope.event_kind()?;
    let correlated_http = match source_kind {
        net_http_audit::START | net_http_audit::FINISH => true,
        net_http_audit::REQUEST | net_http_audit::RESPONSE => {
            envelope.audit_id.is_some() || envelope.metadata.contains_key(net_http_audit::ATTEMPT)
        }
        _ => false,
    };
    let required = if correlated_http {
        net_http_audit::required_metadata(source_kind)?
    } else {
        required_net_keys_for_event(source_kind)?
    };
    let mut missing = missing_keys(&envelope.metadata, required);
    if correlated_http && envelope.audit_id.is_none() {
        missing.push("audit_id".into());
    }
    if missing.is_empty() {
        return None;
    }
    missing.sort();
    missing.dedup();

    let mut warning = AuditEnvelope::new();
    warning.capability = envelope.capability.clone();
    warning.audit_id = envelope.audit_id.clone();
    warning.insert_metadata(
        "event.kind",
        Value::String("net.audit.missing_metadata".into()),
    );
    warning.insert_metadata("event.domain", Value::String("std.net".into()));
    warning.insert_metadata("severity", Value::String("warning".into()));
    warning.insert_metadata("helper", Value::String(helper.into()));
    warning.insert_metadata("module", Value::String("std.net".into()));
    warning.insert_metadata("source.event_kind", Value::String(source_kind.into()));
    warning.insert_metadata(
        "missing.keys",
        Value::Array(missing.into_iter().map(Value::String).collect()),
    );
    warning.insert_metadata(
        "net.url",
        envelope
            .metadata
            .get("net.url")
            .cloned()
            .unwrap_or(Value::Null),
    );
    Some(warning)
}

pub(crate) const EVENT_KIND_KEY: &str = "event.kind";
/// Eight audit fields required by `policy_profile = permissive`.
pub const PLUGIN_PERMISSIVE_AUDIT_REQUIRED_KEYS: &[&str] = &[
    "reason_code",
    "reason_detail",
    "actor_id",
    "actor_authn",
    "target_plugin",
    "target_digest",
    "effective_scope",
    "expires_at",
];

/// Public Reml `AuditEvent` sum type with 15 variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicAuditEvent {
    PipelineStarted,
    PipelineCompleted,
    PipelineFailed,
    CapabilityMismatch,
    AsyncSupervisorRestarted,
    AsyncSupervisorExhausted,
    ConfigCompatChanged,
    EnvMutation,
    FiberSpawned,
    FiberYielded,
    FiberParked,
    FiberWoken,
    FiberCompleted,
    FiberDropped,
    Custom(String),
}

impl PublicAuditEvent {
    /// Maps a public constructor to its stable label.
    pub fn as_label(&self) -> Cow<'_, str> {
        match self {
            Self::PipelineStarted => Cow::Borrowed("pipeline_started"),
            Self::PipelineCompleted => Cow::Borrowed("pipeline_completed"),
            Self::PipelineFailed => Cow::Borrowed("pipeline_failed"),
            Self::CapabilityMismatch => Cow::Borrowed("capability_mismatch"),
            Self::AsyncSupervisorRestarted => Cow::Borrowed("async_supervisor_restarted"),
            Self::AsyncSupervisorExhausted => Cow::Borrowed("async_supervisor_exhausted"),
            Self::ConfigCompatChanged => Cow::Borrowed("config_compat_changed"),
            Self::EnvMutation => Cow::Borrowed("env_mutation"),
            Self::FiberSpawned => Cow::Borrowed("fiber_spawned"),
            Self::FiberYielded => Cow::Borrowed("fiber_yielded"),
            Self::FiberParked => Cow::Borrowed("fiber_parked"),
            Self::FiberWoken => Cow::Borrowed("fiber_woken"),
            Self::FiberCompleted => Cow::Borrowed("fiber_completed"),
            Self::FiberDropped => Cow::Borrowed("fiber_dropped"),
            Self::Custom(value) => Cow::Borrowed(value),
        }
    }

    /// Explicitly converts to the internal transport record.
    pub fn into_transport(self, timestamp: impl Into<String>) -> AuditEvent {
        let mut envelope = AuditEnvelope::new();
        envelope.insert_metadata(EVENT_KIND_KEY, Value::String(self.as_label().into_owned()));
        AuditEvent::new(timestamp, envelope)
    }

    /// Reconstructs the public sum value from the internal transport record.
    pub fn try_from_transport(event: &AuditEvent) -> StdResult<Self, AuditPublicAdapterError> {
        let label = event
            .event_kind()
            .ok_or(AuditPublicAdapterError::MissingEventKind)?;
        match label {
            "pipeline_started" => Ok(Self::PipelineStarted),
            "pipeline_completed" => Ok(Self::PipelineCompleted),
            "pipeline_failed" => Ok(Self::PipelineFailed),
            "capability_mismatch" => Ok(Self::CapabilityMismatch),
            "async_supervisor_restarted" => Ok(Self::AsyncSupervisorRestarted),
            "async_supervisor_exhausted" => Ok(Self::AsyncSupervisorExhausted),
            "config_compat_changed" => Ok(Self::ConfigCompatChanged),
            "env_mutation" => Ok(Self::EnvMutation),
            "fiber_spawned" => Ok(Self::FiberSpawned),
            "fiber_yielded" => Ok(Self::FiberYielded),
            "fiber_parked" => Ok(Self::FiberParked),
            "fiber_woken" => Ok(Self::FiberWoken),
            "fiber_completed" => Ok(Self::FiberCompleted),
            "fiber_dropped" => Ok(Self::FiberDropped),
            "capability_check"
            | "bridge.reload"
            | "bridge.rollback"
            | "snapshot.updated"
            | "plugin.resolve"
            | "plugin.install.bundle_rejected"
            | "plugin.signature.policy_violation"
            | "doc.doctest" => Err(AuditPublicAdapterError::InternalEventKind),
            other => Ok(Self::Custom(other.to_string())),
        }
    }
}

/// Failure converting between public audit values and the internal transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditPublicAdapterError {
    MissingEventKind,
    InternalEventKind,
    InvalidAuditId,
    InvalidCapabilityId,
    InvalidContextIdentity,
}

impl AuditPublicAdapterError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::MissingEventKind => "runtime.audit.event_kind_missing",
            Self::InternalEventKind => "runtime.audit.internal_event_not_public",
            Self::InvalidAuditId => "runtime.audit.invalid_uuid",
            Self::InvalidCapabilityId => "runtime.audit.invalid_capability_id",
            Self::InvalidContextIdentity => "runtime.audit.invalid_context_identity",
        }
    }
}

impl fmt::Display for AuditPublicAdapterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for AuditPublicAdapterError {}

#[export_name = "reml_internal_system_audit_emit_text_v1"]
pub extern "C" fn reml_runtime_audit_emit(event: RuntimeAbiString) -> *mut c_void {
    let event_name = runtime_abi_string_to_string(event);
    let audit_event = build_runtime_abi_audit_event(event_name.clone());
    let line = format!(
        "audit.emit event={} category=std.system.audit\n",
        event_name
    );
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(line.as_bytes());
    let _ = stdout.flush();
    GATE5_AUDIT_EVENTS.lock().unwrap().push(audit_event);
    std::ptr::null_mut()
}

/// Canonical callback ABI for `std.system.audit.emit`.
///
/// Borrows the diagnostic and audit sink and returns the owned `Result<Unit, AuditError>`.
/// The legacy text bridge uses
/// `reml_internal_system_audit_emit_text_v1`.
#[export_name = "reml_std_system_audit_emit"]
pub extern "C" fn reml_runtime_audit_emit_canonical(
    diagnostic: *mut c_void,
    sink: *mut c_void,
) -> *mut c_void {
    crate::audit_dispatch_abi::dispatch_diagnostic(diagnostic, sink)
}

/// Adapter that preserves the named identity of public `AuditEnvelope`.
#[derive(Debug, Clone, PartialEq)]
pub struct PublicAuditEnvelope {
    pub audit_id: Option<uuid::Uuid>,
    pub change_set: Option<Value>,
    pub capability: Option<String>,
    pub metadata: Map<String, Value>,
}

impl TryFrom<&AuditEnvelope> for PublicAuditEnvelope {
    type Error = AuditPublicAdapterError;

    fn try_from(value: &AuditEnvelope) -> StdResult<Self, Self::Error> {
        let audit_id = value
            .audit_id
            .as_deref()
            .map(uuid::Uuid::parse_str)
            .transpose()
            .map_err(|_| AuditPublicAdapterError::InvalidAuditId)?;
        if value
            .capability
            .as_deref()
            .is_some_and(|id| id.trim().is_empty())
        {
            return Err(AuditPublicAdapterError::InvalidCapabilityId);
        }
        Ok(Self {
            audit_id,
            change_set: value.change_set.clone(),
            capability: value.capability.clone(),
            metadata: value.metadata.clone(),
        })
    }
}

impl From<PublicAuditEnvelope> for AuditEnvelope {
    fn from(value: PublicAuditEnvelope) -> Self {
        Self {
            audit_id: value.audit_id.map(|id| id.to_string()),
            change_set: value.change_set,
            capability: value.capability,
            metadata: value.metadata,
        }
    }
}

/// Audit context used by `std.system.audit.with_context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AuditContext {
    /// Optional metadata to associate with audit events.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub metadata: Map<String, Value>,
}

impl AuditContext {
    /// Creates an empty audit context.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds metadata to the context.
    pub fn with_metadata(mut self, key: impl Into<String>, value: Value) -> Self {
        self.metadata.insert(key.into(), value);
        self
    }
}

/// Public `AuditContext` provider model holding a valid sink owner.
#[derive(Debug)]
pub struct PublicAuditContext<S> {
    domain: String,
    subject: String,
    sink: S,
    metadata: Map<String, Value>,
}

impl<S> PublicAuditContext<S> {
    /// Validated construction boundary for `new_context`.
    pub fn new(
        domain: impl Into<String>,
        subject: impl Into<String>,
        sink: S,
        metadata: Map<String, Value>,
    ) -> StdResult<Self, AuditPublicAdapterError> {
        let domain = domain.into();
        let subject = subject.into();
        if domain.trim().is_empty() || subject.trim().is_empty() {
            return Err(AuditPublicAdapterError::InvalidContextIdentity);
        }
        Ok(Self {
            domain,
            subject,
            sink,
            metadata,
        })
    }

    pub fn domain(&self) -> &str {
        &self.domain
    }
    pub fn subject(&self) -> &str {
        &self.subject
    }
    pub fn sink(&self) -> &S {
        &self.sink
    }
    pub fn metadata(&self) -> &Map<String, Value> {
        &self.metadata
    }

    /// Moves the internal context metadata and sink owner together.
    pub fn into_internal_parts(self) -> (AuditContext, S) {
        let mut metadata = self.metadata;
        metadata.insert("domain".into(), Value::String(self.domain));
        metadata.insert("subject".into(), Value::String(self.subject));
        (AuditContext { metadata }, self.sink)
    }
}

/// Attaches context to the audit event.
///
/// Stores metadata in `extensions["audit.context"]` and preserves
/// the validation rules for the event's `AuditEnvelope.metadata`.
pub fn with_context(mut event: AuditEvent, context: AuditContext) -> AuditEvent {
    if !context.metadata.is_empty() {
        event
            .extensions
            .insert("audit.context".into(), Value::Object(context.metadata));
    }
    event
}

/// Finds the required keys missing from `metadata`.
fn missing_keys(metadata: &Map<String, Value>, required: &[&str]) -> Vec<String> {
    required
        .iter()
        .filter(|key| !metadata.contains_key(**key))
        .map(|key| (*key).to_string())
        .collect()
}

#[cfg(test)]
mod p13_system_adapter_tests {
    use super::*;

    #[test]
    fn public_audit_event_preserves_custom_payload_and_rejects_internal_kind() {
        let public = PublicAuditEvent::Custom("user.event".into());
        let transport = public.clone().into_transport("2026-09-08T00:00:00Z");
        assert_eq!(PublicAuditEvent::try_from_transport(&transport), Ok(public));

        let internal =
            PublicAuditEvent::Custom("bridge.reload".into()).into_transport("2026-09-08T00:00:00Z");
        assert_eq!(
            PublicAuditEvent::try_from_transport(&internal)
                .unwrap_err()
                .code(),
            "runtime.audit.internal_event_not_public"
        );
    }

    #[test]
    fn public_envelope_validates_uuid_and_clones_nested_json_owner() {
        let mut transport = AuditEnvelope::new();
        transport.audit_id = Some("00000000-0000-0000-0000-000000000001".into());
        transport.capability = Some("io.fs.read".into());
        transport
            .metadata
            .insert("nested".into(), serde_json::json!({"value": [1, 2, 3]}));

        let public = PublicAuditEnvelope::try_from(&transport).unwrap();
        transport
            .metadata
            .insert("nested".into(), serde_json::json!({"value": []}));
        assert_eq!(public.metadata["nested"]["value"][2], 3);
        let round_trip: AuditEnvelope = public.into();
        assert_eq!(
            round_trip.audit_id.as_deref(),
            Some("00000000-0000-0000-0000-000000000001")
        );

        transport.audit_id = Some("not-a-uuid".into());
        assert_eq!(
            PublicAuditEnvelope::try_from(&transport)
                .unwrap_err()
                .code(),
            "runtime.audit.invalid_uuid"
        );
    }

    #[test]
    fn public_context_validates_identity_and_transfers_sink_owner() {
        let sink = std::sync::Arc::new("sink-owner".to_string());
        let context = PublicAuditContext::new(
            "build",
            "pipeline",
            std::sync::Arc::clone(&sink),
            Map::new(),
        )
        .unwrap();
        assert_eq!(context.domain(), "build");
        assert_eq!(context.subject(), "pipeline");
        assert_eq!(std::sync::Arc::strong_count(&sink), 2);
        let (internal, transferred_sink) = context.into_internal_parts();
        assert_eq!(internal.metadata["domain"], "build");
        assert_eq!(internal.metadata["subject"], "pipeline");
        assert_eq!(std::sync::Arc::strong_count(&transferred_sink), 2);

        assert_eq!(
            PublicAuditContext::new("", "pipeline", (), Map::new())
                .unwrap_err()
                .code(),
            "runtime.audit.invalid_context_identity"
        );
    }
}

/// Finds missing audit fields required by `policy_profile = permissive`.
pub fn missing_plugin_permissive_audit_fields(metadata: &Map<String, Value>) -> Vec<String> {
    missing_keys(metadata, PLUGIN_PERMISSIVE_AUDIT_REQUIRED_KEYS)
}

/// Error kind for audit emission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditErrorKind {
    /// Delivery to the sink failed.
    Transport,
    /// Encoding or formatting failed.
    Encoding,
    /// The operation violated the audit policy.
    PolicyViolation,
}

/// Error returned by the audit API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditError {
    /// Error kind.
    pub kind: AuditErrorKind,
    /// Additional message.
    pub message: String,
}

impl AuditError {
    /// Creates an `AuditError`.
    pub fn new(kind: AuditErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// Receives audit events and declares whether it can enforce a retention policy.
pub trait AuditSink {
    /// Applies retention at the destination before dispatch.
    fn configure_retention(&mut self, days: u32) -> StdResult<(), AuditError> {
        Err(unsupported_retention(days))
    }

    /// Emits an audit event.
    fn send(&mut self, event: &AuditEvent) -> StdResult<(), AuditError>;
}

pub(crate) fn unsupported_retention(days: u32) -> AuditError {
    AuditError::new(
        AuditErrorKind::PolicyViolation,
        format!("audit sink cannot enforce retention_days={days}"),
    )
}

/// Connects the public `AuditSink = fn(Diagnostic) -> Result<Unit, AuditError>` to internal event transport.
///
/// The adapter owns the public callable and keeps the identity of the internal [`AuditSink`] trait
/// and same-named FFI struct private.
#[cfg(feature = "metrics")]
pub struct DiagnosticAuditSinkAdapter<S> {
    sink: S,
}

#[cfg(feature = "metrics")]
impl<S> DiagnosticAuditSinkAdapter<S> {
    /// Creates an adapter that owns a public diagnostic sink.
    pub fn new(sink: S) -> Self {
        Self { sink }
    }

    /// Consumes the adapter and returns the public sink owner.
    pub fn into_inner(self) -> S {
        self.sink
    }
}

#[cfg(feature = "metrics")]
impl<S> AuditSink for DiagnosticAuditSinkAdapter<S>
where
    S: crate::diagnostics::AuditSink,
{
    fn send(&mut self, event: &AuditEvent) -> StdResult<(), AuditError> {
        let event_kind = event.event_kind().unwrap_or("unknown");
        let mut builder = crate::diagnostics::diagnostic(format!("audit event `{event_kind}`"))
            .with_code("runtime.audit.event")
            .with_domain(crate::diagnostics::DiagnosticDomain::Runtime)
            .with_audit_metadata("event.kind", Value::String(event_kind.to_string()))
            .with_audit_metadata("event.timestamp", Value::String(event.timestamp.clone()))
            .attach_audit(event.envelope.clone());
        if let Some(category) = &event.category {
            builder =
                builder.with_audit_metadata("event.category", Value::String(category.clone()));
        }
        if !event.extensions.is_empty() {
            builder = builder.with_extension(
                "audit.event.extensions",
                Value::Object(event.extensions.clone()),
            );
        }
        self.sink.emit(&builder.finish()).map_err(|error| {
            let kind = match error.kind {
                crate::diagnostics::AuditErrorKind::Transport => AuditErrorKind::Transport,
                crate::diagnostics::AuditErrorKind::Encoding => AuditErrorKind::Encoding,
                crate::diagnostics::AuditErrorKind::PolicyViolation => {
                    AuditErrorKind::PolicyViolation
                }
            };
            AuditError::new(kind, error.message)
        })
    }
}

impl<F> AuditSink for F
where
    F: FnMut(&AuditEvent) -> StdResult<(), AuditError>,
{
    fn send(&mut self, event: &AuditEvent) -> StdResult<(), AuditError> {
        self(event)
    }
}

/// Audit level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AuditLevel {
    /// Disables auditing.
    Off,
    /// Allows only errors.
    Error,
    /// Allows warnings and more severe events.
    Warning,
    /// Allows info and more severe events.
    Info,
    /// Allows debug and more severe events.
    Debug,
    /// Allows trace and more severe events.
    Trace,
}

impl AuditLevel {
    /// Converts a label into an `AuditLevel`.
    fn from_label(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "error" => Some(Self::Error),
            "warning" | "warn" => Some(Self::Warning),
            "info" => Some(Self::Info),
            "debug" => Some(Self::Debug),
            "trace" => Some(Self::Trace),
            _ => None,
        }
    }
}

/// Basic audit filtering policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditPolicy {
    /// Minimum accepted level.
    pub level: AuditLevel,
    /// Include patterns. An empty list allows all events.
    pub include_patterns: Vec<String>,
    /// Exclude patterns.
    pub exclude_patterns: Vec<String>,
    /// Transport retention period in days. `None` uses the provider default.
    pub retention_days: Option<u32>,
    /// Whether personally identifiable information must be anonymized before external transport.
    pub anonymize_pii: bool,
}

impl Default for AuditPolicy {
    fn default() -> Self {
        Self {
            level: AuditLevel::Info,
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            retention_days: None,
            anonymize_pii: false,
        }
    }
}

/// Emits an audit event, propagating a destination failure.
pub fn emit<S>(event: AuditEvent, sink: &mut S) -> StdResult<(), AuditError>
where
    S: AuditSink,
{
    if event.event_kind().is_none() && event.category.is_none() {
        return Err(AuditError::new(
            AuditErrorKind::Encoding,
            "audit event requires a name",
        ));
    }
    let Some(event) = apply_policy_at_source(
        event,
        &AuditPolicy {
            level: AuditLevel::Trace,
            ..AuditPolicy::default()
        },
        "runtime",
    ) else {
        return Ok(());
    };
    send_audit_event(&event, sink)
}

pub(crate) fn send_audit_event<S: AuditSink>(
    event: &AuditEvent,
    sink: &mut S,
) -> StdResult<(), AuditError> {
    event
        .validate()
        .map_err(|err| AuditError::new(AuditErrorKind::Encoding, err.to_string()))?;
    sink.send(event)
}

pub(super) fn policy_allows(label: &str, level: AuditLevel, policy: &AuditPolicy) -> bool {
    match AuditEventKind::parse_label(label).classification() {
        AuditEventClassification::Mandatory => true,
        AuditEventClassification::Internal => false,
        AuditEventClassification::Suppressible => {
            policy.level != AuditLevel::Off
                && level <= policy.level
                && (policy.include_patterns.is_empty()
                    || policy
                        .include_patterns
                        .iter()
                        .any(|pattern| label.contains(pattern)))
                && !policy
                    .exclude_patterns
                    .iter()
                    .any(|pattern| label.contains(pattern))
        }
    }
}

/// Applies the policy before an event crosses the audit boundary.
pub fn apply_policy(event: AuditEvent, policy: &AuditPolicy) -> Option<AuditEvent> {
    apply_policy_at_source(event, policy, "runtime")
}

pub(crate) fn apply_policy_at_source(
    mut event: AuditEvent,
    policy: &AuditPolicy,
    source: &'static str,
) -> Option<AuditEvent> {
    let label = policy_target(&event);
    if !policy_allows(&label, event_level(&event), policy) {
        return None;
    }
    if AuditEventKind::parse_label(&label)
        .registered_classification()
        .is_none()
    {
        return Some(event.retain_unregistered_header(source));
    }
    if policy.anonymize_pii {
        redact_audit_map(&mut event.envelope.metadata);
        redact_audit_map(&mut event.extensions);
        if let Some(change) = &mut event.envelope.change_set {
            redact_audit_value(change);
        }
    }
    Some(event)
}

static AUDIT_PII_TEXT: Lazy<regex::Regex> = Lazy::new(|| {
    regex::Regex::new(r"(?i)[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}|(?:\+?\d[ .()-]*){9,19}")
        .expect("valid audit PII patterns")
});

pub(crate) fn redact_audit_text(text: &str) -> String {
    AUDIT_PII_TEXT.replace_all(text, "[redacted]").into_owned()
}

fn redact_audit_map(map: &mut Map<String, Value>) {
    let mut sanitized = Map::new();
    for (key, mut value) in std::mem::take(map) {
        let lower = key.to_ascii_lowercase();
        if ["pii", "email", "user", "name", "subject", "token", "secret"]
            .iter()
            .any(|needle| lower.contains(needle))
        {
            value = Value::String("[redacted]".into());
        } else {
            redact_audit_value(&mut value);
        }
        sanitized.insert(redact_audit_text(&key), value);
    }
    *map = sanitized;
}

pub(crate) fn redact_audit_value(value: &mut Value) {
    match value {
        Value::Object(map) => redact_audit_map(map),
        Value::Array(items) => items.iter_mut().for_each(redact_audit_value),
        Value::String(text) => *text = redact_audit_text(text),
        _ => {}
    }
}

/// Applies the audit policy and dispatches with the sink's retention configuration.
pub fn audit_with_policy<S>(
    event: AuditEvent,
    sink: &mut S,
    policy: &AuditPolicy,
) -> StdResult<(), AuditError>
where
    S: AuditSink,
{
    if let Some(days) = policy.retention_days {
        sink.configure_retention(days)?;
    }
    if event.event_kind().is_none() && event.category.is_none() {
        return Err(AuditError::new(
            AuditErrorKind::Encoding,
            "audit event requires a name",
        ));
    }
    match apply_policy(event, policy) {
        Some(filtered) => send_audit_event(&filtered, sink),
        None => Ok(()),
    }
}

/// Builds an audit envelope from a JSON diff.
pub fn from_change(change: Value) -> AuditEnvelope {
    let mut envelope = AuditEnvelope::new();
    envelope.change_set = Some(change);
    envelope.metadata.insert(
        "event.kind".into(),
        Value::String("collections.diff".into()),
    );
    envelope
}

/// Merges two audit envelopes.
pub fn merge_envelope(mut base: AuditEnvelope, extra: AuditEnvelope) -> AuditEnvelope {
    if base.audit_id.is_none() {
        base.audit_id = extra.audit_id;
    }
    if base.change_set.is_none() {
        base.change_set = extra.change_set;
    }
    if base.capability.is_none() {
        base.capability = extra.capability;
    }
    for (key, value) in extra.metadata {
        base.metadata.insert(key, value);
    }
    base
}

/// Records a `ChangeSet` in the audit envelope.
pub fn record_change_set(mut envelope: AuditEnvelope, change_set: &ChangeSet) -> AuditEnvelope {
    let change_value = change_set.to_value();
    if !envelope.metadata.contains_key("event.kind") {
        envelope.metadata.insert(
            "event.kind".into(),
            Value::String("collections.diff".into()),
        );
    }
    envelope.change_set = Some(change_value);
    envelope
}

/// Returns the audit event category from `event.kind` or the category field.
fn policy_target(event: &AuditEvent) -> String {
    event
        .event_kind()
        .map(str::to_string)
        .or_else(|| event.category.clone())
        .unwrap_or_else(|| "unknown".into())
}

/// Infers the audit event level from metadata.
fn event_level(event: &AuditEvent) -> AuditLevel {
    let level_label = event
        .envelope
        .metadata
        .get("error.severity")
        .and_then(Value::as_str)
        .or_else(|| {
            event
                .envelope
                .metadata
                .get("severity")
                .and_then(Value::as_str)
        })
        .unwrap_or("info");
    AuditLevel::from_label(level_label).unwrap_or(AuditLevel::Info)
}

#[cfg(test)]
mod tests {
    use super::{
        apply_policy, emit, from_change, merge_envelope, missing_plugin_permissive_audit_fields,
        record_change_set, reml_runtime_audit_emit, take_runtime_abi_audit_events, with_context,
        AuditContext, AuditEnvelope, AuditErrorKind, AuditEvent, AuditEventKind, AuditLevel,
        AuditPolicy, RuntimeAbiString, PLUGIN_PERMISSIVE_AUDIT_REQUIRED_KEYS,
    };
    use crate::collections::audit_bridge::ChangeSet;
    use serde_json::json;
    use serde_json::{Map, Value};

    #[test]
    fn permissive_required_keys_contains_eight_items() {
        assert_eq!(PLUGIN_PERMISSIVE_AUDIT_REQUIRED_KEYS.len(), 8);
    }

    #[test]
    fn missing_permissive_fields_are_reported() {
        let mut metadata = Map::new();
        metadata.insert(
            "reason_code".into(),
            Value::String("manual_override".into()),
        );
        metadata.insert("actor_id".into(), Value::String("user:alice".into()));

        let missing = missing_plugin_permissive_audit_fields(&metadata);
        assert!(missing.contains(&"reason_detail".to_string()));
        assert!(missing.contains(&"actor_authn".to_string()));
        assert!(missing.contains(&"target_plugin".to_string()));
        assert!(missing.contains(&"target_digest".to_string()));
        assert!(missing.contains(&"effective_scope".to_string()));
        assert!(missing.contains(&"expires_at".to_string()));
    }

    #[test]
    fn signature_policy_violation_event_requires_policy_metadata() {
        let mut metadata = Map::new();
        metadata.insert(
            "event.kind".into(),
            Value::String("plugin.signature.policy_violation".into()),
        );
        metadata.insert("plugin.action".into(), Value::String("verify".into()));
        metadata.insert("plugin.request_id".into(), Value::String("req-test".into()));
        metadata.insert("plugin.ref".into(), Value::String("bundle.json".into()));
        metadata.insert(
            "plugin.action.outcome".into(),
            Value::String("error".into()),
        );
        metadata.insert(
            "plugin.failure_class".into(),
            Value::String("policy_violation".into()),
        );
        metadata.insert("plugin.policy.stage".into(), Value::String("prod".into()));
        metadata.insert(
            "plugin.policy.stage_source".into(),
            Value::String("cli".into()),
        );
        metadata.insert(
            "plugin.policy.mode".into(),
            Value::String("permissive".into()),
        );
        metadata.insert(
            "plugin.policy.mode_source".into(),
            Value::String("cli".into()),
        );

        let envelope =
            AuditEnvelope::from_parts(metadata, None, None, Some("plugin.action".into()));
        assert!(
            envelope.validate().is_ok(),
            "required metadata should satisfy validation"
        );
        assert_eq!(
            AuditEventKind::parse_label("plugin.signature.policy_violation"),
            AuditEventKind::PluginSignaturePolicyViolation
        );
    }

    #[test]
    fn plugin_resolve_event_requires_source_and_legacy_format() {
        let mut metadata = Map::new();
        metadata.insert("event.kind".into(), Value::String("plugin.resolve".into()));
        metadata.insert("plugin.action".into(), Value::String("verify".into()));
        metadata.insert("plugin.request_id".into(), Value::String("req-test".into()));
        metadata.insert("plugin.ref".into(), Value::String("bundle.json".into()));
        metadata.insert(
            "plugin.action.outcome".into(),
            Value::String("success".into()),
        );
        metadata.insert(
            "plugin.install.route".into(),
            Value::String("bundle".into()),
        );
        metadata.insert(
            "plugin.resolve.source".into(),
            Value::String("bundle".into()),
        );
        metadata.insert("plugin.resolve.legacy_format".into(), Value::Bool(true));

        let envelope =
            AuditEnvelope::from_parts(metadata, None, None, Some("plugin.action".into()));
        assert!(
            envelope.validate().is_ok(),
            "plugin.resolve required metadata should satisfy validation"
        );
        assert_eq!(
            AuditEventKind::parse_label("plugin.resolve"),
            AuditEventKind::PluginResolve
        );
    }

    #[test]
    fn plugin_resolve_event_missing_required_key_fails_validation() {
        let mut metadata = Map::new();
        metadata.insert("event.kind".into(), Value::String("plugin.resolve".into()));
        metadata.insert("plugin.action".into(), Value::String("verify".into()));
        metadata.insert("plugin.request_id".into(), Value::String("req-test".into()));
        metadata.insert("plugin.ref".into(), Value::String("bundle.json".into()));
        metadata.insert(
            "plugin.action.outcome".into(),
            Value::String("success".into()),
        );
        metadata.insert(
            "plugin.install.route".into(),
            Value::String("bundle".into()),
        );
        metadata.insert("plugin.resolve.legacy_format".into(), Value::Bool(false));

        let envelope =
            AuditEnvelope::from_parts(metadata, None, None, Some("plugin.action".into()));
        let error = envelope
            .validate()
            .expect_err("plugin.resolve required key 欠落は失敗するべき");
        assert!(
            error.to_string().contains("plugin.resolve.source"),
            "missing key がエラーへ含まれるべき: {error}"
        );
    }

    #[test]
    fn plugin_install_bundle_rejected_event_requires_route_metadata() {
        let mut metadata = Map::new();
        metadata.insert(
            "event.kind".into(),
            Value::String("plugin.install.bundle_rejected".into()),
        );
        metadata.insert("plugin.action".into(), Value::String("verify".into()));
        metadata.insert("plugin.request_id".into(), Value::String("req-test".into()));
        metadata.insert("plugin.ref".into(), Value::String("bundle.json".into()));
        metadata.insert(
            "plugin.action.outcome".into(),
            Value::String("error".into()),
        );
        metadata.insert(
            "plugin.failure_class".into(),
            Value::String("policy_violation".into()),
        );
        metadata.insert(
            "plugin.install.route".into(),
            Value::String("bundle".into()),
        );

        let envelope =
            AuditEnvelope::from_parts(metadata, None, None, Some("plugin.action".into()));
        assert!(
            envelope.validate().is_ok(),
            "bundle_rejected required metadata should satisfy validation"
        );
        assert_eq!(
            AuditEventKind::parse_label("plugin.install.bundle_rejected"),
            AuditEventKind::PluginInstallBundleRejected
        );
    }

    #[test]
    fn plugin_install_bundle_rejected_missing_route_fails_validation() {
        let mut metadata = Map::new();
        metadata.insert(
            "event.kind".into(),
            Value::String("plugin.install.bundle_rejected".into()),
        );
        metadata.insert("plugin.action".into(), Value::String("verify".into()));
        metadata.insert("plugin.request_id".into(), Value::String("req-test".into()));
        metadata.insert("plugin.ref".into(), Value::String("bundle.json".into()));
        metadata.insert(
            "plugin.action.outcome".into(),
            Value::String("error".into()),
        );
        metadata.insert(
            "plugin.failure_class".into(),
            Value::String("policy_violation".into()),
        );

        let envelope =
            AuditEnvelope::from_parts(metadata, None, None, Some("plugin.action".into()));
        let error = envelope
            .validate()
            .expect_err("bundle_rejected required key 欠落は失敗するべき");
        assert!(
            error.to_string().contains("plugin.install.route"),
            "missing key がエラーへ含まれるべき: {error}"
        );
    }

    #[test]
    fn plugin_signature_policy_violation_missing_policy_source_fails_validation() {
        let mut metadata = Map::new();
        metadata.insert(
            "event.kind".into(),
            Value::String("plugin.signature.policy_violation".into()),
        );
        metadata.insert("plugin.action".into(), Value::String("verify".into()));
        metadata.insert("plugin.request_id".into(), Value::String("req-test".into()));
        metadata.insert("plugin.ref".into(), Value::String("bundle.json".into()));
        metadata.insert(
            "plugin.action.outcome".into(),
            Value::String("error".into()),
        );
        metadata.insert(
            "plugin.failure_class".into(),
            Value::String("policy_violation".into()),
        );
        metadata.insert("plugin.policy.stage".into(), Value::String("prod".into()));
        metadata.insert(
            "plugin.policy.stage_source".into(),
            Value::String("cli".into()),
        );
        metadata.insert(
            "plugin.policy.mode".into(),
            Value::String("permissive".into()),
        );

        let envelope =
            AuditEnvelope::from_parts(metadata, None, None, Some("plugin.action".into()));
        let error = envelope
            .validate()
            .expect_err("signature.policy_violation required key 欠落は失敗するべき");
        assert!(
            error.to_string().contains("plugin.policy.mode_source"),
            "missing key がエラーへ含まれるべき: {error}"
        );
    }

    #[test]
    fn emit_forwards_valid_event_to_sink() {
        let mut metadata = Map::new();
        metadata.insert("event.kind".into(), Value::String("doc.doctest".into()));
        let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("audit".into()));
        let event = AuditEvent::new("2026-02-26T12:56:32Z", envelope);
        let mut seen = false;
        let mut sink = |_event: &AuditEvent| {
            seen = true;
            Ok(())
        };
        emit(event, &mut sink).expect("emit は成功するべき");
        assert!(seen, "監査イベントがシンクへ渡されるべき");
    }

    #[test]
    fn emit_rejects_invalid_event_with_encoding_error() {
        let event = AuditEvent::new("  ", AuditEnvelope::new());
        let mut sink = |_event: &AuditEvent| Ok(());
        let err = emit(event, &mut sink).expect_err("無効イベントは失敗するべき");
        assert_eq!(err.kind, AuditErrorKind::Encoding);
    }

    #[test]
    fn apply_policy_filters_by_level_and_pattern() {
        let mut metadata = Map::new();
        metadata.insert("event.kind".into(), Value::String("pipeline_failed".into()));
        metadata.insert("error.severity".into(), Value::String("error".into()));
        metadata.insert("pipeline.id".into(), Value::String("dsl://id".into()));
        metadata.insert("pipeline.dsl_id".into(), Value::String("dsl".into()));
        metadata.insert("pipeline.node".into(), Value::String("node".into()));
        metadata.insert(
            "timestamp".into(),
            Value::String("2026-02-26T12:56:32Z".into()),
        );
        metadata.insert("error.code".into(), Value::String("E1".into()));
        metadata.insert("error.message".into(), Value::String("boom".into()));
        let event = AuditEvent::new(
            "2026-02-26T12:56:32Z",
            AuditEnvelope::from_parts(metadata, None, None, Some("audit".into())),
        );
        let allow_policy = AuditPolicy {
            level: AuditLevel::Error,
            include_patterns: vec!["pipeline".into()],
            exclude_patterns: vec![],
            retention_days: Some(30),
            anonymize_pii: true,
        };
        let blocked_policy = AuditPolicy {
            level: AuditLevel::Error,
            include_patterns: vec!["bridge".into()],
            exclude_patterns: vec![],
            retention_days: None,
            anonymize_pii: false,
        };
        assert!(apply_policy(event.clone(), &allow_policy).is_some());
        assert!(
            apply_policy(event, &blocked_policy).is_some(),
            "mandatory failure event must bypass suppressing policy"
        );

        let mut optional_metadata = Map::new();
        optional_metadata.insert("event.kind".into(), Value::String("doc.doctest".into()));
        let optional = AuditEvent::new(
            "2026-02-26T12:56:32Z",
            AuditEnvelope::from_parts(optional_metadata, None, None, Some("audit".into())),
        );
        assert!(apply_policy(optional, &blocked_policy).is_none());
    }

    #[test]
    fn audit_registry_classifies_known_and_unknown_events_fail_closed() {
        use super::AuditEventClassification::{Internal, Mandatory, Suppressible};
        assert_eq!(AuditEventKind::CapabilityCheck.classification(), Mandatory);
        assert_eq!(AuditEventKind::PluginResolve.classification(), Mandatory);
        assert_eq!(AuditEventKind::DocTest.classification(), Suppressible);
        assert_eq!(
            AuditEventKind::Custom("internal.counter".into()).classification(),
            Internal
        );
        assert_eq!(
            AuditEventKind::Custom("unregistered.event".into()).classification(),
            Mandatory
        );
    }

    #[test]
    fn unregistered_debug_event_keeps_only_trusted_header() {
        let mut envelope = AuditEnvelope::new();
        envelope.insert_metadata("event.kind", json!("debug.unregistered"));
        envelope.insert_metadata("event.source", json!("claimed source"));
        envelope.insert_metadata("body", json!({"details": "sensitive"}));
        let timestamp = "2026-12-07T00:00:00Z";
        let mut event = AuditEvent::new(timestamp, envelope);
        event
            .extensions
            .insert("payload".into(), json!("sensitive"));
        let filtered = apply_policy(
            event,
            &AuditPolicy {
                level: AuditLevel::Off,
                include_patterns: vec!["allow.other".into()],
                exclude_patterns: vec!["debug".into()],
                ..AuditPolicy::default()
            },
        )
        .expect("unregistered event is mandatory");
        assert_eq!(filtered.timestamp, timestamp);
        assert_eq!(filtered.event_kind(), Some("debug.unregistered"));
        assert_eq!(filtered.envelope.metadata.len(), 2);
        assert_eq!(filtered.envelope.metadata["event.source"], "runtime");
        assert!(filtered.extensions.is_empty());
    }

    #[test]
    fn merge_envelope_prefers_base_option_and_merges_metadata() {
        let mut base = AuditEnvelope::new();
        base.capability = Some("audit".into());
        base.metadata
            .insert("event.kind".into(), Value::String("base".into()));
        let mut extra = AuditEnvelope::new();
        extra.audit_id = Some("00000000-0000-0000-0000-000000000000".into());
        extra.capability = Some("extra.capability".into());
        extra
            .metadata
            .insert("event.source".into(), Value::String("extra".into()));
        let merged = merge_envelope(base, extra);
        assert_eq!(merged.capability.as_deref(), Some("audit"));
        assert!(merged.audit_id.is_some());
        assert_eq!(
            merged.metadata.get("event.source"),
            Some(&Value::String("extra".into()))
        );
    }

    #[test]
    fn from_change_and_record_change_set_attach_change_set() {
        let envelope = from_change(json!({"kind":"collections.diff.map","items":[]}));
        assert_eq!(
            envelope.metadata.get("event.kind"),
            Some(&Value::String("collections.diff".into()))
        );
        let change_set = ChangeSet::from_value(json!({
            "kind": "collections.diff.map",
            "items": [],
        }))
        .expect("change_set parse");
        let updated = record_change_set(envelope, &change_set);
        assert!(updated.change_set.is_some());
    }

    #[test]
    fn audit_envelope_round_trips_json_value() {
        let mut metadata = Map::new();
        metadata.insert("audit.id".into(), Value::String("diag-audit-1".into()));
        metadata.insert(
            "audit.source".into(),
            Value::String("diagnostic.attach_audit".into()),
        );
        let envelope = AuditEnvelope::from_parts(
            metadata,
            Some("diag-audit-1".into()),
            Some(json!({
                "kind": "config.patch",
                "target": "diagnostics.attach_audit",
                "summary": {
                    "total": 1,
                    "updated": 1
                },
                "items": [
                    {
                        "kind": "collections.diff.updated",
                        "key": "diagnostics.attach_audit",
                        "previous": "runtime_bridge",
                        "current": "runtime_abi"
                    },
                    {
                        "kind": "collections.diff.added",
                        "key": "diagnostics.attach_audit.summary.updated",
                        "previous": "0",
                        "current": "1"
                    },
                    {
                        "kind": "collections.diff.added",
                        "key": "diagnostics.attach_audit.summary.total",
                        "previous": "0",
                        "current": "1"
                    },
                    {
                        "kind": "collections.diff.added",
                        "key": "diagnostics.attach_audit.audit_id",
                        "previous": "none",
                        "current": "diag-audit-1"
                    },
                    {
                        "kind": "collections.diff.added",
                        "key": "diagnostics.attach_audit.audit.source",
                        "previous": "none",
                        "current": "diagnostic.attach_audit"
                    }
                ]
            })),
            Some("audit".into()),
        );

        let value = envelope.to_value().expect("serialize envelope");
        assert_eq!(
            value,
            json!({
                "audit_id": "diag-audit-1",
                "change_set": {
                    "kind": "config.patch",
                    "target": "diagnostics.attach_audit",
                    "summary": {
                        "total": 1,
                        "updated": 1
                    },
                    "items": [
                        {
                            "kind": "collections.diff.updated",
                            "key": "diagnostics.attach_audit",
                            "previous": "runtime_bridge",
                            "current": "runtime_abi"
                        },
                        {
                            "kind": "collections.diff.added",
                            "key": "diagnostics.attach_audit.summary.updated",
                            "previous": "0",
                            "current": "1"
                        },
                        {
                            "kind": "collections.diff.added",
                            "key": "diagnostics.attach_audit.summary.total",
                            "previous": "0",
                            "current": "1"
                        },
                        {
                            "kind": "collections.diff.added",
                            "key": "diagnostics.attach_audit.audit_id",
                            "previous": "none",
                            "current": "diag-audit-1"
                        },
                        {
                            "kind": "collections.diff.added",
                            "key": "diagnostics.attach_audit.audit.source",
                            "previous": "none",
                            "current": "diagnostic.attach_audit"
                        }
                    ]
                },
                "capability": "audit",
                "metadata": {
                    "audit.id": "diag-audit-1",
                    "audit.source": "diagnostic.attach_audit"
                }
            })
        );

        let round_tripped = AuditEnvelope::from_value(value).expect("deserialize envelope");
        assert_eq!(round_tripped.audit_id.as_deref(), Some("diag-audit-1"));
        assert_eq!(round_tripped.capability.as_deref(), Some("audit"));
        assert_eq!(
            round_tripped
                .metadata
                .get("audit.source")
                .and_then(Value::as_str),
            Some("diagnostic.attach_audit")
        );
        assert_eq!(
            round_tripped
                .change_set
                .as_ref()
                .and_then(|change_set| change_set.get("items"))
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(5)
        );
    }

    #[test]
    fn with_context_appends_context_to_extensions() {
        let event = AuditEvent::new("2026-02-27T12:00:00Z", AuditEnvelope::new());
        let context = AuditContext::new()
            .with_metadata("request_id", Value::String("req-1".into()))
            .with_metadata("source", Value::String("audit.test".into()));
        let updated = with_context(event, context);

        let metadata = updated
            .extensions
            .get("audit.context")
            .and_then(Value::as_object)
            .expect("audit.context が設定されるべき");
        assert_eq!(
            metadata.get("request_id").and_then(Value::as_str),
            Some("req-1")
        );
        assert_eq!(
            metadata.get("source").and_then(Value::as_str),
            Some("audit.test")
        );
    }

    #[test]
    fn runtime_abi_audit_emit_records_event() {
        let _ = take_runtime_abi_audit_events();
        reml_runtime_audit_emit(RuntimeAbiString {
            data: "runtime_abi.audit.bridge".as_ptr() as *const i8,
            length: "runtime_abi.audit.bridge".len() as i64,
        });
        let events = take_runtime_abi_audit_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_kind(), Some("runtime_abi.audit.bridge"));
        assert_eq!(events[0].category.as_deref(), Some("std.system.audit"));
        let context = events[0]
            .extensions
            .get("audit.context")
            .and_then(Value::as_object)
            .expect("runtime_abi context should be attached");
        assert_eq!(
            context.get("gate").and_then(Value::as_str),
            Some("runtime_abi")
        );
    }

    #[test]
    fn runtime_abi_audit_emit_matches_practical_emit_bridge_contract() {
        let _ = take_runtime_abi_audit_events();
        reml_runtime_audit_emit(RuntimeAbiString {
            data: "runtime_abi.audit.bridge".as_ptr() as *const i8,
            length: "runtime_abi.audit.bridge".len() as i64,
        });
        let events = take_runtime_abi_audit_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_kind(), Some("runtime_abi.audit.bridge"));
        assert_eq!(events[0].category.as_deref(), Some("std.system.audit"));
        let context = events[0]
            .extensions
            .get("audit.context")
            .and_then(Value::as_object)
            .expect("runtime_abi context should be attached");
        assert_eq!(
            context.get("gate").and_then(Value::as_str),
            Some("runtime_abi")
        );
    }
}
