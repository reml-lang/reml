//! Private models for plugin inputs and registry responses. Callers handle host operations, resolution, and signing.
use reml_frontend::output::cli::OutputFormat;
use reml_runtime::runtime::plugin_contract::{
    PluginArtifactKind, PluginVerificationPolicyContract,
};
pub(super) use reml_runtime_core::config::plugin_registry::RegistryResolveDocument as RemotePluginRegistryResponse;
use serde_json::Value;

#[derive(Debug, Clone)]
pub(super) enum PluginCliStage {
    Dev,
    Staging,
    Prod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PluginInputRoute {
    Bundle,
    Registry,
}

impl PluginInputRoute {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            PluginInputRoute::Bundle => "bundle",
            PluginInputRoute::Registry => "registry",
        }
    }
}

#[derive(Debug)]
pub(super) struct PluginCommandInput {
    pub(super) plugin_ref: String,
    pub(super) bundle_path: Option<String>,
    pub(super) registry_metadata: Option<Value>,
    pub(super) registry_remote_metadata: Option<Value>,
    pub(super) registry_fetch_evidence: Option<Value>,
    pub(super) route: PluginInputRoute,
    pub(super) policy: Option<PluginVerificationPolicyContract>,
    pub(super) stage: Option<PluginCliStage>,
    pub(super) approval_token: Option<String>,
    pub(super) trust_store_path: Option<String>,
    pub(super) artifact_kind: Option<PluginArtifactKind>,
    pub(super) dev_mode: bool,
    pub(super) offline_mode: bool,
    pub(super) locked_sha256: Option<String>,
    pub(super) legacy_module_path: bool,
    pub(super) output: OutputFormat,
}

#[derive(Debug)]
pub(super) struct RemotePluginRegistryResolution {
    pub(super) bundle_path: String,
    pub(super) metadata: Value,
    pub(super) remote_metadata: Value,
    pub(super) fetch_evidence: Value,
}
