//! Audit envelope types independent of the native runtime.

use crate::anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{borrow::Cow, result::Result as StdResult};

pub mod standard_io;

const EVENT_KIND_KEY: &str = "event.kind";
const EFFECT_STAGE_KEYS: &[&str] = &[
    "effect.stage.required",
    "effect.stage.actual",
    "effect.capability",
];
const BRIDGE_STAGE_KEYS: &[&str] = &["bridge.id", "bridge.stage.required", "bridge.stage.actual"];
const BRIDGE_RELOAD_KEYS: &[&str] = &[
    "bridge.reload",
    "bridge.id",
    "bridge.stage.required",
    "bridge.stage.actual",
];
const PIPELINE_STARTED_KEYS: &[&str] = &[
    "pipeline.id",
    "pipeline.dsl_id",
    "pipeline.node",
    "timestamp",
];
const PIPELINE_COMPLETED_KEYS: &[&str] = &[
    "pipeline.id",
    "pipeline.dsl_id",
    "pipeline.node",
    "timestamp",
    "pipeline.outcome",
    "pipeline.count",
];
const PIPELINE_FAILED_KEYS: &[&str] = &[
    "pipeline.id",
    "pipeline.dsl_id",
    "pipeline.node",
    "timestamp",
    "error.code",
    "error.message",
    "error.severity",
];
const CAPABILITY_MISMATCH_KEYS: &[&str] = &[
    "capability.id",
    "capability.expected_stage",
    "capability.actual_stage",
    "dsl.node",
];
const CAPABILITY_CHECK_KEYS: &[&str] = &[
    "capability.id",
    "capability.result",
    "effect.capability",
    "effect.stage.required",
    "effect.stage.actual",
    "capability.ids",
    "effect.required_capabilities",
    "effect.actual_capabilities",
];
const ASYNC_SUPERVISOR_RESTARTED_KEYS: &[&str] = &[
    "async.supervisor.id",
    "async.supervisor.actor",
    "async.supervisor.restart_count",
];
const ASYNC_SUPERVISOR_EXHAUSTED_KEYS: &[&str] = &[
    "async.supervisor.id",
    "async.supervisor.actor",
    "async.supervisor.restart_count",
    "async.supervisor.budget",
    "async.supervisor.outcome",
];
const CONFIG_COMPAT_CHANGED_KEYS: &[&str] = &[
    "config.source",
    "config.format",
    "config.profile",
    "config.compatibility",
];
const ENV_MUTATION_KEYS: &[&str] = &["env.operation", "env.key", "env.scope", "requested_by"];
const PROCESS_EVENT_KEYS: &[&str] = &["process.pid", "process.command", "process.exit_status"];
const SNAPSHOT_UPDATED_KEYS: &[&str] = &["snapshot.name", "snapshot.hash", "snapshot.hash.version"];
const PLUGIN_RESOLVE_KEYS: &[&str] = &[
    "plugin.action",
    "plugin.request_id",
    "plugin.ref",
    "plugin.action.outcome",
    "plugin.install.route",
    "plugin.resolve.source",
    "plugin.resolve.legacy_format",
];
const PLUGIN_INSTALL_BUNDLE_REJECTED_KEYS: &[&str] = &[
    "plugin.action",
    "plugin.request_id",
    "plugin.ref",
    "plugin.action.outcome",
    "plugin.failure_class",
    "plugin.install.route",
];
const PLUGIN_SIGNATURE_POLICY_VIOLATION_KEYS: &[&str] = &[
    "plugin.action",
    "plugin.request_id",
    "plugin.ref",
    "plugin.action.outcome",
    "plugin.failure_class",
    "plugin.policy.stage",
    "plugin.policy.stage_source",
    "plugin.policy.mode",
    "plugin.policy.mode_source",
];

/// Audit event kind used by `std.system.audit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditEventKind {
    PipelineStarted,
    PipelineCompleted,
    PipelineFailed,
    CapabilityMismatch,
    AsyncSupervisorRestarted,
    AsyncSupervisorExhausted,
    ConfigCompatChanged,
    EnvMutation,
    CapabilityCheck,
    BridgeReload,
    BridgeRollback,
    SnapshotUpdated,
    PluginResolve,
    PluginInstallBundleRejected,
    PluginSignaturePolicyViolation,
    DocTest,
    Custom(String),
}

/// Audit event classifications that take precedence over source-level policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditEventClassification {
    Mandatory,
    Suppressible,
    Internal,
}

/// Entries whose names are supplied by producers as strings.
const REGISTERED_CUSTOM_EVENTS: &[(&str, AuditEventClassification)] = &[
    ("data.schema.infer", AuditEventClassification::Mandatory),
    ("debug.trace", AuditEventClassification::Suppressible),
    (
        "effects.contract.stage_mismatch",
        AuditEventClassification::Mandatory,
    ),
    (
        "effects.resume.parallel",
        AuditEventClassification::Mandatory,
    ),
    ("fiber.completed", AuditEventClassification::Mandatory),
    ("fiber.dropped", AuditEventClassification::Mandatory),
    ("fiber.parked", AuditEventClassification::Mandatory),
    ("fiber.queue_depth", AuditEventClassification::Mandatory),
    ("fiber.spawned", AuditEventClassification::Mandatory),
    ("fiber.woken", AuditEventClassification::Mandatory),
    ("fiber.yielded", AuditEventClassification::Mandatory),
    ("internal.counter", AuditEventClassification::Internal),
    (
        "net.audit.missing_metadata",
        AuditEventClassification::Mandatory,
    ),
    ("net.http.request", AuditEventClassification::Mandatory),
    ("net.http.response", AuditEventClassification::Mandatory),
    ("plugin.registry.fetch", AuditEventClassification::Mandatory),
    (
        reml_contracts::net_http_audit::START,
        AuditEventClassification::Mandatory,
    ),
    (
        reml_contracts::net_http_audit::FINISH,
        AuditEventClassification::Mandatory,
    ),
    ("net.tcp.connect", AuditEventClassification::Mandatory),
    ("net.tcp.listen", AuditEventClassification::Mandatory),
    ("net.udp.receive", AuditEventClassification::Mandatory),
    ("net.udp.send", AuditEventClassification::Mandatory),
    ("plugin_cache_hit", AuditEventClassification::Suppressible),
    ("plugin_policy_updated", AuditEventClassification::Mandatory),
    ("memory.cleanup", AuditEventClassification::Mandatory),
    ("memory.release", AuditEventClassification::Mandatory),
    ("memory.remap", AuditEventClassification::Mandatory),
    ("memory.transfer", AuditEventClassification::Mandatory),
    ("process.spawn", AuditEventClassification::Mandatory),
    ("process.wait", AuditEventClassification::Mandatory),
    ("process.kill", AuditEventClassification::Mandatory),
    ("process.transfer", AuditEventClassification::Mandatory),
    ("profile.trace", AuditEventClassification::Suppressible),
    ("fiber_spawned", AuditEventClassification::Mandatory),
    ("fiber_yielded", AuditEventClassification::Mandatory),
    ("fiber_parked", AuditEventClassification::Mandatory),
    ("fiber_woken", AuditEventClassification::Mandatory),
    ("fiber_completed", AuditEventClassification::Mandatory),
    ("fiber_dropped", AuditEventClassification::Mandatory),
];

impl AuditEventKind {
    pub fn registered_classification(&self) -> Option<AuditEventClassification> {
        match self {
            Self::DocTest | Self::PipelineStarted | Self::PipelineCompleted => {
                Some(AuditEventClassification::Suppressible)
            }
            Self::Custom(label) => REGISTERED_CUSTOM_EVENTS
                .iter()
                .find_map(|(known, classification)| (*known == label).then_some(*classification)),
            _ => Some(AuditEventClassification::Mandatory),
        }
    }

    pub fn classification(&self) -> AuditEventClassification {
        self.registered_classification()
            .unwrap_or(AuditEventClassification::Mandatory)
    }

    pub fn as_str(&self) -> Cow<'_, str> {
        match self {
            Self::PipelineStarted => Cow::Borrowed("pipeline_started"),
            Self::PipelineCompleted => Cow::Borrowed("pipeline_completed"),
            Self::PipelineFailed => Cow::Borrowed("pipeline_failed"),
            Self::CapabilityMismatch => Cow::Borrowed("capability_mismatch"),
            Self::AsyncSupervisorRestarted => Cow::Borrowed("async_supervisor_restarted"),
            Self::AsyncSupervisorExhausted => Cow::Borrowed("async_supervisor_exhausted"),
            Self::ConfigCompatChanged => Cow::Borrowed("config_compat_changed"),
            Self::EnvMutation => Cow::Borrowed("env_mutation"),
            Self::CapabilityCheck => Cow::Borrowed("capability_check"),
            Self::BridgeReload => Cow::Borrowed("bridge.reload"),
            Self::BridgeRollback => Cow::Borrowed("bridge.rollback"),
            Self::SnapshotUpdated => Cow::Borrowed("snapshot.updated"),
            Self::PluginResolve => Cow::Borrowed("plugin.resolve"),
            Self::PluginInstallBundleRejected => Cow::Borrowed("plugin.install.bundle_rejected"),
            Self::PluginSignaturePolicyViolation => {
                Cow::Borrowed("plugin.signature.policy_violation")
            }
            Self::DocTest => Cow::Borrowed("doc.doctest"),
            Self::Custom(value) => Cow::Owned(value.clone()),
        }
    }

    pub fn parse_label(value: &str) -> Self {
        match value {
            "pipeline_started" => Self::PipelineStarted,
            "pipeline_completed" => Self::PipelineCompleted,
            "pipeline_failed" => Self::PipelineFailed,
            "capability_mismatch" => Self::CapabilityMismatch,
            "capability_check" => Self::CapabilityCheck,
            "async_supervisor_restarted" => Self::AsyncSupervisorRestarted,
            "async_supervisor_exhausted" => Self::AsyncSupervisorExhausted,
            "config_compat_changed" => Self::ConfigCompatChanged,
            "env_mutation" => Self::EnvMutation,
            "bridge.reload" => Self::BridgeReload,
            "bridge.rollback" => Self::BridgeRollback,
            "snapshot.updated" => Self::SnapshotUpdated,
            "plugin.resolve" => Self::PluginResolve,
            "plugin.install.bundle_rejected" => Self::PluginInstallBundleRejected,
            "plugin.signature.policy_violation" => Self::PluginSignaturePolicyViolation,
            "doc.doctest" => Self::DocTest,
            other => Self::Custom(other.to_string()),
        }
    }

    pub fn required_metadata_keys(&self) -> Option<&'static [&'static str]> {
        match self {
            Self::PipelineStarted => Some(PIPELINE_STARTED_KEYS),
            Self::PipelineCompleted => Some(PIPELINE_COMPLETED_KEYS),
            Self::PipelineFailed => Some(PIPELINE_FAILED_KEYS),
            Self::CapabilityMismatch => Some(CAPABILITY_MISMATCH_KEYS),
            Self::AsyncSupervisorRestarted => Some(ASYNC_SUPERVISOR_RESTARTED_KEYS),
            Self::AsyncSupervisorExhausted => Some(ASYNC_SUPERVISOR_EXHAUSTED_KEYS),
            Self::ConfigCompatChanged => Some(CONFIG_COMPAT_CHANGED_KEYS),
            Self::EnvMutation => Some(ENV_MUTATION_KEYS),
            Self::CapabilityCheck => Some(CAPABILITY_CHECK_KEYS),
            Self::BridgeReload | Self::BridgeRollback => Some(BRIDGE_RELOAD_KEYS),
            Self::SnapshotUpdated => Some(SNAPSHOT_UPDATED_KEYS),
            Self::PluginResolve => Some(PLUGIN_RESOLVE_KEYS),
            Self::PluginInstallBundleRejected => Some(PLUGIN_INSTALL_BUNDLE_REJECTED_KEYS),
            Self::PluginSignaturePolicyViolation => Some(PLUGIN_SIGNATURE_POLICY_VIOLATION_KEYS),
            Self::Custom(label)
                if matches!(
                    label.as_str(),
                    "process.spawn" | "process.wait" | "process.kill" | "process.transfer"
                ) =>
            {
                Some(PROCESS_EVENT_KEYS)
            }
            Self::DocTest | Self::Custom(_) => None,
        }
    }
}

/// Pure value containing audit metadata, diffs, and capability correlation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEnvelope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_change_set"
    )]
    pub change_set: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    #[serde(default)]
    pub metadata: Map<String, Value>,
}

fn deserialize_change_set<'de, D>(deserializer: D) -> StdResult<Option<Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    // JSON の null も、指定済みの変更情報として保持する。
    Value::deserialize(deserializer).map(Some)
}

impl AuditEnvelope {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_parts(
        metadata: Map<String, Value>,
        audit_id: Option<String>,
        change_set: Option<Value>,
        capability: Option<String>,
    ) -> Self {
        Self {
            metadata,
            audit_id,
            change_set,
            capability,
        }
    }

    pub fn event_kind(&self) -> Option<&str> {
        self.metadata
            .get(EVENT_KIND_KEY)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }

    pub fn insert_metadata(&mut self, key: impl Into<String>, value: Value) {
        self.metadata.insert(key.into(), value);
    }

    pub fn to_value(&self) -> StdResult<Value, serde_json::Error> {
        serde_json::to_value(self)
    }

    pub fn from_value(value: Value) -> StdResult<Self, serde_json::Error> {
        serde_json::from_value(value)
    }

    pub fn round_trip_json(&self) -> StdResult<Self, serde_json::Error> {
        Self::from_value(self.to_value()?)
    }

    pub fn validate(&self) -> Result<()> {
        let mut missing = Vec::new();
        if self.metadata.is_empty() {
            missing.push("metadata".to_string());
        }
        if let Some(kind) = self.event_kind() {
            if let Some(required) = required_fields_for_event(kind) {
                missing.extend(missing_keys(&self.metadata, required));
            }
            if matches!(
                AuditEventKind::parse_label(kind),
                AuditEventKind::BridgeReload | AuditEventKind::BridgeRollback
            ) {
                missing.extend(missing_keys(&self.metadata, BRIDGE_STAGE_KEYS));
            }
        }
        if contains_any(&self.metadata, EFFECT_STAGE_KEYS) {
            missing.extend(missing_keys(&self.metadata, EFFECT_STAGE_KEYS));
        }
        if contains_any(&self.metadata, BRIDGE_STAGE_KEYS) {
            missing.extend(missing_keys(&self.metadata, BRIDGE_STAGE_KEYS));
        }
        if expects_bridge_reload(&self.metadata) {
            missing.extend(missing_keys(&self.metadata, BRIDGE_RELOAD_KEYS));
        }
        if missing.is_empty() {
            Ok(())
        } else {
            missing.sort();
            missing.dedup();
            Err(anyhow(format!(
                "audit metadata validation failed: missing keys [{}]",
                missing.join(", ")
            )))
        }
    }
}

impl Default for AuditEnvelope {
    fn default() -> Self {
        Self {
            audit_id: None,
            change_set: None,
            capability: None,
            metadata: Map::new(),
        }
    }
}

/// Audit log record containing a timestamp and an envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    pub timestamp: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub envelope: AuditEnvelope,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extensions: Map<String, Value>,
}

impl AuditEvent {
    pub fn new(timestamp: impl Into<String>, envelope: AuditEnvelope) -> Self {
        Self {
            timestamp: timestamp.into(),
            category: None,
            envelope,
            extensions: Map::new(),
        }
    }

    pub fn event_kind(&self) -> Option<&str> {
        self.envelope.event_kind()
    }

    /// Keeps only the trusted transport fields for an unregistered name.
    pub fn retain_unregistered_header(self, source: &'static str) -> Self {
        let Some(label) = self.event_kind().or(self.category.as_deref()) else {
            return self;
        };
        if AuditEventKind::parse_label(label)
            .registered_classification()
            .is_some()
        {
            return self;
        }
        let mut envelope = AuditEnvelope::new();
        envelope.insert_metadata(EVENT_KIND_KEY, Value::String(label.to_owned()));
        envelope.insert_metadata("event.source", Value::String(source.into()));
        AuditEvent::new(self.timestamp, envelope)
    }

    pub fn validate(&self) -> Result<()> {
        if self.timestamp.trim().is_empty() {
            return Err(anyhow("audit event missing timestamp"));
        }
        self.envelope.validate()
    }
}

fn required_fields_for_event(kind: &str) -> Option<&'static [&'static str]> {
    AuditEventKind::parse_label(kind).required_metadata_keys()
}

fn missing_keys(metadata: &Map<String, Value>, required: &[&str]) -> Vec<String> {
    required
        .iter()
        .filter(|key| !metadata.contains_key(**key))
        .map(|key| (*key).to_string())
        .collect()
}

fn contains_any(metadata: &Map<String, Value>, keys: &[&str]) -> bool {
    keys.iter().any(|key| metadata.contains_key(*key))
}

fn expects_bridge_reload(metadata: &Map<String, Value>) -> bool {
    metadata.contains_key("bridge.reload")
        || metadata
            .get(EVENT_KIND_KEY)
            .and_then(Value::as_str)
            .map(|kind| kind == "bridge.reload" || kind == "bridge.rollback")
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_metadata_is_rejected() {
        assert!(AuditEnvelope::new().validate().is_err());
    }

    #[test]
    fn custom_event_round_trips() {
        let mut envelope = AuditEnvelope::new();
        envelope.insert_metadata("event.kind", Value::String("custom.event".into()));
        assert!(envelope.validate().is_ok());
        assert_eq!(
            envelope.round_trip_json().unwrap().event_kind(),
            Some("custom.event")
        );
    }
}
