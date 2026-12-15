use super::{
    is_empty_json_map, is_empty_vec, PluginActionKind, PluginDecision, PluginDryRunCheck,
    PluginStage, PluginVerificationResult,
};
use crate::stage::StageRequirement;
use serde::{Deserialize, Serialize};
use serde_json::{Map as JsonMap, Value};

/// Response contract for a resolved runtime artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginResolvedRuntimeArtifact {
    /// Artifact kind.
    pub kind: String,
    /// The target.
    pub target: String,
    /// Artifact path or URI.
    pub path_or_uri: String,
    /// 成果物が要求する実行ABIの版。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abi_version: Option<String>,
    /// Optional digest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    /// Optional signature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// Optional capability profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_profile: Option<String>,
    /// Optional stage requirement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_requirement: Option<StageRequirement>,
}

/// Plugin summary returned by installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInstalledEntry {
    /// Plugin ID.
    pub plugin_id: String,
    /// Registered capabilities.
    #[serde(default)]
    pub capabilities: Vec<String>,
}

/// Plugin installation response contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PluginInstallResponse {
    /// Final decision.
    pub decision: PluginDecision,
    /// Installation source information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Resolved artifacts.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub resolved_artifacts: Vec<String>,
    /// Resolved runtime artifacts.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub resolved_runtime_artifacts: Vec<PluginResolvedRuntimeArtifact>,
    /// Primary audit event ID.
    pub audit_event_id: String,
    /// Failure classification, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<String>,
    /// Bundle ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    /// Bundle version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_version: Option<String>,
    /// Installed plugins.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub installed_plugins: Vec<PluginInstalledEntry>,
    /// Bundle integrity status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integrity_status: Option<String>,
    /// Cryptographic signature status, set only when the signature envelope was verified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_status: Option<String>,
    /// Audit event names.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub audit_events: Vec<String>,
    /// Additional field for future extensions.
    #[serde(default, skip_serializing_if = "is_empty_json_map")]
    pub extensions: JsonMap<String, Value>,
}

/// Plugin verification response contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PluginVerifyResponse {
    /// Final decision.
    pub decision: PluginDecision,
    /// Verification source information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Resolved runtime artifacts.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub resolved_runtime_artifacts: Vec<PluginResolvedRuntimeArtifact>,
    /// Bundle integrity evaluation.
    pub integrity_result: PluginVerificationResult,
    /// Cryptographic signature evaluation.
    pub signature_result: PluginVerificationResult,
    /// Capability evaluation.
    pub capability_result: PluginVerificationResult,
    /// Sandbox evaluation.
    pub sandbox_result: PluginVerificationResult,
    /// Failure classification, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<String>,
    /// Bundle ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    /// Bundle version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_version: Option<String>,
    /// Bundle integrity status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integrity_status: Option<String>,
    /// Cryptographic signature status, set only when the signature envelope was verified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_status: Option<String>,
    /// Bundle hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_hash: Option<String>,
    /// Referenced manifest paths.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub manifest_paths: Vec<String>,
    /// Audit event names.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub audit_events: Vec<String>,
    /// Additional field for future extensions.
    #[serde(default, skip_serializing_if = "is_empty_json_map")]
    pub extensions: JsonMap<String, Value>,
}

/// Plugin dry-run response contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct PluginDryRunResponse {
    /// Final decision.
    pub decision: PluginDecision,
    /// Installation source information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Resolved runtime artifacts.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub resolved_runtime_artifacts: Vec<PluginResolvedRuntimeArtifact>,
    /// Whether installation would proceed.
    pub would_install: bool,
    /// Reasons that block installation.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub blocking_reasons: Vec<String>,
    /// Warnings.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub warnings: Vec<String>,
    /// Failure classification, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<String>,
    /// Requested action, for compatibility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<PluginActionKind>,
    /// Applied stage, for compatibility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "deployment_stage")]
    pub stage: Option<PluginStage>,
    /// Checks performed, for compatibility.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub checks: Vec<PluginDryRunCheck>,
    /// Expected plugin IDs, for compatibility.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub planned_plugins: Vec<String>,
    /// Audit event names.
    #[serde(default, skip_serializing_if = "is_empty_vec")]
    pub audit_events: Vec<String>,
    /// Additional field for future extensions.
    #[serde(default, skip_serializing_if = "is_empty_json_map")]
    pub extensions: JsonMap<String, Value>,
}
