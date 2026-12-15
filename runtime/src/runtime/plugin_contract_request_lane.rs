use super::{
    is_empty_json_map, is_false, PluginActionKind, PluginStage, PluginVerificationPolicyContract,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map as JsonMap, Value};

/// Canonical plugin operation request contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct PluginActionRequest {
    /// Requested action.
    pub action: PluginActionKind,
    /// The request ID.
    pub request_id: String,
    /// Requested stage.
    #[serde(rename = "deployment_stage")]
    pub stage: PluginStage,
    /// Target plugin reference, such as a plugin ID, registry reference, or bundle reference.
    pub plugin_ref: String,
    /// Policy profile.
    pub policy_profile: PluginVerificationPolicyContract,
    /// Digest of the referenced artifact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_digest: Option<String>,
    /// Caller context.
    #[serde(default, skip_serializing_if = "is_empty_json_map")]
    pub caller_context: JsonMap<String, Value>,
    /// Bundle reference from legacy input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_ref: Option<String>,
    /// Requested stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "requested_deployment_stage")]
    pub requested_stage: Option<PluginStage>,
    /// Verification policy for compatibility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<PluginVerificationPolicyContract>,
    /// Development workflow mode.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dev_mode: bool,
    /// Offline mode.
    #[serde(default, skip_serializing_if = "is_false")]
    pub offline_mode: bool,
    /// Whether to accept the legacy `module_path` input.
    #[serde(default, skip_serializing_if = "is_false")]
    pub legacy_module_path: bool,
    /// Additional field for future extensions.
    #[serde(default, skip_serializing_if = "is_empty_json_map")]
    pub extensions: JsonMap<String, Value>,
}

/// Validation check returned by a dry run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDryRunCheck {
    /// Check name.
    pub name: String,
    /// Whether the check passed.
    pub passed: bool,
    /// Additional message.
    #[serde(default)]
    pub message: Option<String>,
}
