//! Request and response contracts for plugin installation, verification, and dry runs.
//!
//! Defines the canonical contract between the frontend and runtime.
//! During the `plugin_contract` source rename, this file defines
//! the plugin action contracts.
//!
//! Plugin management, manifest and metadata bridging, and execution bridging
//! keep their implementations in separate modules.
//! The Wave 1 follow-up renamed the file from `plugin_contract.rs`
//! and retained `runtime::plugin_contract` as its public module path.
//!
//! Wave A Patch K-2 keeps the public contract in this module and groups
//! its internals into request and response modules.

mod plugin_contract_request_lane;
mod plugin_contract_response_lane;

pub use plugin_contract_request_lane::{PluginActionRequest, PluginDryRunCheck};
pub use plugin_contract_response_lane::{
    PluginDryRunResponse, PluginInstallResponse, PluginInstalledEntry,
    PluginResolvedRuntimeArtifact, PluginVerifyResponse,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map as JsonMap, Value};

pub(super) fn is_false(value: &bool) -> bool {
    !*value
}

pub(super) fn is_empty_json_map(value: &JsonMap<String, Value>) -> bool {
    value.is_empty()
}

pub(super) fn is_empty_vec<T>(value: &[T]) -> bool {
    value.is_empty()
}

/// Plugin action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginActionKind {
    /// Installs a plugin.
    Install,
    /// Verifies a plugin.
    Verify,
    /// Performs a dry run before installation.
    DryRun,
}

/// 導入時に指定できる実行成果物の形式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginArtifactKind {
    Wasm,
    Native,
}

/// Plugin execution stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginStage {
    /// Development environment.
    Dev,
    /// Staging environment.
    Staging,
    /// Production environment.
    Prod,
}

/// Signature verification policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginVerificationPolicyContract {
    /// Strict verification.
    Strict,
    /// Strict signature verification with intermediate execution constraints.
    Balanced,
    /// Permissive policy.
    Permissive,
}

/// Plugin decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginDecision {
    /// The operation was allowed.
    Allow,
    /// The operation was denied.
    Deny,
}

/// Verification evaluation result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginVerificationResult {
    /// The operation succeeded.
    Pass,
    /// Succeeded with warnings.
    Warn,
    /// Failed.
    Fail,
    /// Not applicable.
    NotApplicable,
}
