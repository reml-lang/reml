//! Collects, formats, and records runtime FFI audit logs.
//!
//! `AuditContext` attaches shared metadata and `AuditSink` stores events.

use crate::{BridgeAuditMetadata, BridgeReturnAuditMetadata, Span};
use serde_json::{json, Map, Value};
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(feature = "runtime_support")]
pub use crate::runtime_audit_support::{
    missing_plugin_permissive_audit_fields, AuditEvent, AuditEventKind,
    PLUGIN_PERMISSIVE_AUDIT_REQUIRED_KEYS,
};
pub use reml_runtime_core::audit::AuditEnvelope;

/// Single audit log entry.
#[derive(Debug, Clone)]
pub struct AuditEntry {
    /// Event name.
    pub event: String,
    /// Event payload.
    pub payload: Value,
    /// Associated metadata.
    pub metadata: Map<String, Value>,
    /// Time the entry was recorded.
    pub timestamp: SystemTime,
}

impl AuditEntry {
    /// Builds an audit entry from an event name, payload, and metadata.
    fn with_metadata(
        event: impl Into<String>,
        payload: Value,
        metadata: Map<String, Value>,
    ) -> Self {
        Self {
            event: event.into(),
            payload,
            metadata,
            timestamp: SystemTime::now(),
        }
    }

    /// Converts the audit entry to JSON.
    #[allow(dead_code)]
    fn as_json(&self) -> Value {
        json!({
            "event": self.event,
            "timestamp": self
                .timestamp
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or_default(),
            "payload": self.payload,
            "metadata": self.metadata,
        })
    }
}

/// Sink for collecting audit log entries.
#[derive(Clone, Debug)]
pub struct AuditSink {
    /// Shared buffer for audit entries.
    inner: Arc<Mutex<Vec<AuditEntry>>>,
}

impl AuditSink {
    /// Creates an empty audit sink.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - An `Arc<Mutex<_>>` shares the internal buffer.
    /// - The `Mutex` serializes concurrent access.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Appends an entry to the audit log.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError::Transport`] if locking the internal buffer fails.
    pub fn log(
        &self,
        event: impl Into<String>,
        payload: Value,
        metadata: Map<String, Value>,
    ) -> Result<(), AuditError> {
        let entry = AuditEntry::with_metadata(event, payload, metadata);
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| AuditError::Transport("audit sink がロックできません".into()))?;
        guard.push(entry);
        Ok(())
    }

    /// Returns a snapshot of the recorded entries.
    ///
    /// # Panics
    ///
    /// Panics if locking the internal buffer fails.
    pub fn entries(&self) -> Vec<AuditEntry> {
        let guard = self
            .inner
            .lock()
            .expect("audit sink mutex を取得できません");
        guard.clone()
    }
}

impl Default for AuditSink {
    fn default() -> Self {
        Self::new()
    }
}

/// Context for recording audit events.
#[derive(Clone, Debug)]
pub struct AuditContext {
    /// Audit domain.
    domain: String,
    /// Identifier of the audit subject.
    subject: String,
    /// Additional metadata.
    metadata: Map<String, Value>,
    /// Sink for recorded events.
    sink: AuditSink,
}

impl AuditContext {
    /// Creates an audit context.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError::PolicyViolation`] if `domain` or `subject` is empty.
    pub fn new(
        domain: impl Into<String>,
        subject: impl Into<String>,
        sink: AuditSink,
    ) -> Result<Self, AuditError> {
        let domain = domain.into();
        let subject = subject.into();
        if domain.is_empty() || subject.is_empty() {
            return Err(AuditError::PolicyViolation(
                "domain/subject は空にできません".into(),
            ));
        }
        Ok(Self {
            domain,
            subject,
            metadata: Map::new(),
            sink,
        })
    }

    /// Returns the context with additional metadata.
    ///
    /// # Notes
    ///
    /// - Consumes `self` and returns the updated context.
    /// - The result takes ownership of `metadata`.
    /// - The context contains only value types, so reads through shared references are thread-safe.
    pub fn with_metadata(mut self, metadata: Map<String, Value>) -> Self {
        self.metadata.extend(metadata);
        self
    }

    /// Records an event name and payload in the audit log.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] if writing to the sink fails.
    pub fn log(&self, event: impl Into<String>, payload: Value) -> Result<(), AuditError> {
        let event = event.into();
        let mut metadata = self.build_metadata();
        metadata.insert("event".into(), Value::String(event.clone()));
        self.sink.log(event, payload, metadata)
    }

    /// Records an audit event with its source span.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] if writing to the sink fails.
    pub fn log_with_span(
        &self,
        event: impl Into<String>,
        span: Span,
        payload: Value,
    ) -> Result<(), AuditError> {
        let event = event.into();
        let mut metadata = self.build_metadata();
        metadata.insert("span".into(), span_to_value(span));
        self.sink.log(event, payload, metadata)
    }

    /// Records an audit event with bridge metadata.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] if writing to the sink fails.
    pub fn log_bridge_metadata(
        &self,
        event: impl Into<String>,
        bridge: &BridgeAuditMetadata<'_>,
        payload: Value,
    ) -> Result<(), AuditError> {
        let event = event.into();
        let mut metadata = self.build_metadata();
        add_bridge_metadata(&mut metadata, bridge);
        self.sink.log(event, payload, metadata)
    }

    /// Builds the metadata for an entry, including the common domain and subject fields.
    fn build_metadata(&self) -> Map<String, Value> {
        let mut metadata = self.metadata.clone();
        metadata.insert("domain".into(), Value::String(self.domain.clone()));
        metadata.insert("subject".into(), Value::String(self.subject.clone()));
        metadata
    }
}

/// Converts a `Span` to JSON for audit metadata.
fn span_to_value(span: Span) -> Value {
    json!({ "start": span.start, "end": span.end, "length": span.len() })
}

/// Adds `BridgeAuditMetadata` to the metadata under the `bridge.*` keys.
fn add_bridge_metadata(metadata: &mut Map<String, Value>, bridge: &BridgeAuditMetadata<'_>) {
    metadata.insert(
        "bridge.status".into(),
        Value::String(bridge.status.as_str().to_string()),
    );
    metadata.insert(
        "bridge.ownership".into(),
        Value::String(bridge.ownership.as_str().to_string()),
    );
    metadata.insert("bridge.span".into(), span_to_value(bridge.span));
    metadata.insert(
        "bridge.target".into(),
        Value::String(bridge.target.to_string()),
    );
    metadata.insert("bridge.arch".into(), Value::String(bridge.arch.to_string()));
    metadata.insert(
        "bridge.platform".into(),
        Value::String(bridge.platform.to_string()),
    );
    metadata.insert("bridge.abi".into(), Value::String(bridge.abi.to_string()));
    metadata.insert(
        "bridge.expected_abi".into(),
        Value::String(bridge.expected_abi.to_string()),
    );
    metadata.insert(
        "bridge.symbol".into(),
        Value::String(bridge.symbol.to_string()),
    );
    metadata.insert(
        "bridge.extern_symbol".into(),
        Value::String(bridge.extern_symbol.to_string()),
    );
    metadata.insert(
        "bridge.extern_name".into(),
        Value::String(bridge.extern_name.to_string()),
    );
    metadata.insert(
        "bridge.link_name".into(),
        Value::String(bridge.link_name.to_string()),
    );
    metadata.insert(
        "bridge.return".into(),
        bridge_return_to_value(&bridge.return_info),
    );
}

/// Converts return path metadata to JSON.
fn bridge_return_to_value(return_info: &BridgeReturnAuditMetadata<'_>) -> Value {
    json!({
        "ownership": return_info.ownership.as_str(),
        "status": return_info.status,
        "wrap": return_info.wrap,
        "release_handler": return_info.release_handler,
        "rc_adjustment": return_info.rc_adjustment,
    })
}

/// Error recording an audit event.
#[derive(Debug, Clone)]
pub enum AuditError {
    /// I/O error writing to the sink.
    Transport(String),
    /// Error encoding the payload or metadata.
    Encoding(String),
    /// Audit policy violation.
    PolicyViolation(String),
}

impl fmt::Display for AuditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AuditError::Transport(msg) => write!(f, "Audit transport error: {}", msg),
            AuditError::Encoding(msg) => write!(f, "Audit encoding error: {}", msg),
            AuditError::PolicyViolation(msg) => write!(f, "Audit policy violation: {}", msg),
        }
    }
}

impl std::error::Error for AuditError {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn audit_context_logs_entries() {
        let sink = AuditSink::new();
        let ctx = AuditContext::new("ffi", "call_fn", sink.clone()).unwrap();
        ctx.log("ffi.start", json!({ "status": "ok" })).unwrap();

        let entries = sink.entries();
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(entry.event, "ffi.start");
        assert_eq!(entry.payload["status"], "ok");
        assert_eq!(entry.metadata["domain"], "ffi");
        assert_eq!(entry.metadata["subject"], "call_fn");
    }

    #[test]
    fn log_with_span_includes_span() {
        let sink = AuditSink::new();
        let ctx = AuditContext::new("ffi", "span", sink.clone()).unwrap();
        let span = Span::new(2, 5);
        ctx.log_with_span("ffi.span", span, json!({"ok": true}))
            .unwrap();

        let entry = sink.entries().into_iter().next().unwrap();
        assert_eq!(entry.metadata["span"]["start"], 2);
        assert_eq!(entry.metadata["span"]["length"], 3);
    }

    #[cfg(feature = "runtime_support")]
    #[test]
    fn runtime_support_reexports_plugin_audit_helpers() {
        let metadata = serde_json::Map::new();
        let missing = missing_plugin_permissive_audit_fields(&metadata);

        assert_eq!(missing.len(), PLUGIN_PERMISSIVE_AUDIT_REQUIRED_KEYS.len());
        assert_eq!(
            AuditEventKind::parse_label("plugin.resolve"),
            AuditEventKind::PluginResolve
        );
    }
}
