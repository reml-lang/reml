//! Minimal public entry points for `std.parse.plugin`.
//!
//! This opt-in API handles plugin registration and capability checks
//! separately from the main `std.parse` APIs.

use crate::{
    capability::CapabilityRegistry,
    config::manifest::Manifest,
    runtime::plugin::{
        PluginBundleManifest, PluginBundleRegistration, PluginError, PluginFailureClass,
        PluginLoader, PluginRegistration, VerificationPolicy,
    },
    stage::StageRequirement,
};

pub use crate::capability::{PluginDefinition, PluginDefinitionKind};
#[cfg(feature = "wasm_plugin_host")]
pub use crate::runtime::plugin_registration::{
    lookup_plugin_definition, register_bundle_with_approval, PluginRegistrationApproval,
    PluginRegistrationGrant, PluginRegistrationScope,
};

/// 審査済みプラグインが公開したリテラル用パーサーを取得する。
#[cfg(feature = "wasm_plugin_host")]
pub fn registered_literal_parser(
    project_root: impl AsRef<std::path::Path>,
    name: &str,
) -> Option<crate::parse::Parser<()>> {
    let registered = lookup_plugin_definition(project_root, PluginDefinitionKind::Parser, name)?;
    let literal = registered.definition["literal"].as_str()?;
    Some(crate::parse::symbol(None, literal))
}

/// Capability requirement validated by `with_capabilities`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCapabilityRequirement {
    /// Required capability ID.
    pub id: String,
    /// Stage requirement.
    pub stage: StageRequirement,
    /// Required effect tags.
    pub required_effects: Vec<String>,
}

impl PluginCapabilityRequirement {
    /// Creates a capability requirement.
    pub fn new(
        id: impl Into<String>,
        stage: StageRequirement,
        required_effects: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            stage,
            required_effects,
        }
    }
}

/// Maps plugin failure kinds to diagnostic codes.
pub fn plugin_failure_diagnostic_code(class: PluginFailureClass) -> &'static str {
    match class {
        PluginFailureClass::PolicyViolation => "runtime.plugin.failure.policy_violation",
        PluginFailureClass::IntegrityFailure => "runtime.plugin.failure.integrity_failure",
        PluginFailureClass::CompatibilityFailure => "runtime.plugin.failure.compatibility_failure",
        PluginFailureClass::RuntimeFailure => "runtime.plugin.failure.runtime_failure",
    }
}

/// Returns the diagnostic code for the failure represented by a `PluginError`.
pub fn plugin_error_diagnostic_code(error: &PluginError) -> &'static str {
    plugin_failure_diagnostic_code(PluginFailureClass::from(error))
}

/// Registers one plugin manifest.
pub fn register_plugin(manifest: &Manifest) -> Result<PluginRegistration, PluginError> {
    PluginLoader::new()
        .register_manifest(manifest)
        .map_err(Into::into)
}

/// Registers a plugin bundle.
pub fn register_bundle(
    bundle: PluginBundleManifest,
    policy: VerificationPolicy,
) -> Result<PluginBundleRegistration, PluginError> {
    PluginLoader::new()
        .register_bundle(bundle, policy)
        .map_err(Into::into)
}

/// Validates the required capabilities and returns the parser only if they are satisfied.
pub fn with_capabilities<T>(
    required: &[PluginCapabilityRequirement],
    parser: T,
) -> Result<T, PluginError> {
    let registry = CapabilityRegistry::registry();
    for entry in required {
        registry.verify_capability_stage(
            &entry.id,
            entry.stage,
            entry.required_effects.as_slice(),
        )?;
    }
    Ok(parser)
}
