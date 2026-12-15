//! Public facade for runtime plugin management.
//!
//! Exposes installation, verification, dry run, rollback, and state operations.
//! Internal modules implement the actions, bundle handling, and policies.

#[path = "plugin_manager_action_lane.rs"]
mod plugin_manager_action_lane;
#[path = "plugin_manager_bundle_lane.rs"]
mod plugin_manager_bundle_lane;
#[path = "plugin_manager_policy_lane.rs"]
mod plugin_manager_policy_lane;

use std::{collections::HashMap, path::Path, sync::Mutex};

use crate::{
    capability::CapabilityRegistry,
    config::{is_prod_permissive_combination, ResolvedPluginPolicy},
    runtime::{
        plugin::{
            record_revoke_audit, IntegrityStatus, PluginBundleRegistration, PluginError,
            PluginInstallRouteContext, PluginInvokeErrorCode, PluginLoader, SignatureRequirement,
            VerificationPolicy, PLUGIN_AUDIT_EVENT_ACTIVATE,
            PLUGIN_AUDIT_EVENT_EVALUATE_CAPABILITY, PLUGIN_AUDIT_EVENT_EVALUATE_SANDBOX,
            PLUGIN_AUDIT_EVENT_REGISTER_API, PLUGIN_AUDIT_EVENT_RESOLVE,
            PLUGIN_AUDIT_EVENT_VERIFY_INTEGRITY,
        },
        plugin_bridge::{PluginExecutionBridge, PluginInstance},
    },
};

/// Load state of a runtime plugin.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin_manager::PluginRuntimeState;
///
/// let state = PluginRuntimeState::Loaded;
/// let _ = state;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginRuntimeState {
    /// Loaded and ready to execute.
    Loaded,
    /// Loading failed and the plugin cannot execute.
    Failed,
    /// Unloaded with no live instance.
    Unloaded,
}

/// Handle identifying a runtime plugin.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin_manager::PluginRuntimeHandle;
///
/// let handle = PluginRuntimeHandle {
///     bundle_id: "example.bundle".to_string(),
///     plugin_id: "example.plugin".to_string(),
/// };
/// let _ = handle;
/// ```
#[derive(Debug, Clone)]
pub struct PluginRuntimeHandle {
    /// Bundle ID.
    pub bundle_id: String,
    /// Plugin ID.
    pub plugin_id: String,
}

/// Internal state of a runtime plugin.
#[derive(Debug)]
struct PluginRuntimeRecord {
    state: PluginRuntimeState,
    handle: PluginRuntimeHandle,
    bundle_version: String,
    integrity_status: IntegrityStatus,
    capabilities: Vec<String>,
    instance: Option<PluginInstance>,
    install_route: PluginInstallRouteContext,
}

/// Manages loading, unloading, and state tracking for runtime plugins.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::PluginLoader;
/// use reml_runtime::runtime::plugin_bridge::PluginMetadataBridge;
/// use reml_runtime::runtime::plugin_manager::PluginRuntimeManager;
///
/// let loader = PluginLoader::new();
/// let bridge = Box::new(PluginMetadataBridge::new());
/// let manager = PluginRuntimeManager::new(loader, bridge);
/// let _ = manager;
/// ```
pub struct PluginRuntimeManager {
    loader: PluginLoader,
    bridge: Box<dyn PluginExecutionBridge>,
    registry: &'static CapabilityRegistry,
    state: Mutex<HashMap<String, PluginRuntimeRecord>>,
}

impl PluginRuntimeManager {
    const ACTION_AUDIT_EVENTS: [&'static str; 6] = [
        PLUGIN_AUDIT_EVENT_RESOLVE,
        PLUGIN_AUDIT_EVENT_VERIFY_INTEGRITY,
        PLUGIN_AUDIT_EVENT_EVALUATE_CAPABILITY,
        PLUGIN_AUDIT_EVENT_EVALUATE_SANDBOX,
        PLUGIN_AUDIT_EVENT_REGISTER_API,
        PLUGIN_AUDIT_EVENT_ACTIVATE,
    ];
    const LEGACY_MODULE_PATH_WARNING_CODE: &str = "legacy_module_path_normalized";
    const LEGACY_MODULE_PATH_WARNING_MESSAGE: &str =
        "module_path は compat 入力として受理され、runtime_artifacts[] に正規化されました";

    /// Detects the `prod + permissive` combination.
    pub fn is_prod_permissive_combination(policy: &ResolvedPluginPolicy) -> bool {
        is_prod_permissive_combination(policy)
    }

    /// Creates the manager from a loader and execution bridge.
    pub fn new(loader: PluginLoader, bridge: Box<dyn PluginExecutionBridge>) -> Self {
        Self {
            loader,
            bridge,
            registry: CapabilityRegistry::registry(),
            state: Mutex::new(HashMap::new()),
        }
    }

    /// Loads a bundle, attaches it to the execution bridge, and registers it.
    pub fn load_bundle_and_attach(
        &self,
        path: impl AsRef<Path>,
        policy: VerificationPolicy,
    ) -> Result<PluginBundleRegistration, PluginError> {
        let sandbox_profile = match policy {
            VerificationPolicy::Strict => crate::capability::PluginSandboxProfile::Strict,
            VerificationPolicy::Permissive => crate::capability::PluginSandboxProfile::Permissive,
        };
        self.load_bundle_and_attach_with_profile(
            path,
            policy,
            sandbox_profile,
            None,
            None,
            SignatureRequirement::Unspecified,
        )
    }

    /// Unloads the specified plugin and revokes its capabilities.
    pub fn unload(&self, plugin_id: &str) -> Result<(), PluginError> {
        let mut state_guard = self
            .state
            .lock()
            .map_err(|_| PluginError::InvocationFailed {
                code: PluginInvokeErrorCode::InternalState,
                message: "plugin runtime state lock is poisoned".to_string(),
            })?;
        let record = match state_guard.get_mut(plugin_id) {
            Some(record) => record,
            None => {
                return Err(PluginError::NotLoaded {
                    plugin_id: plugin_id.to_string(),
                });
            }
        };

        if let Some(instance) = record.instance.take() {
            self.bridge.unload(instance)?;
        }

        for capability in &record.capabilities {
            self.registry.unregister(capability)?;
        }

        record.state = PluginRuntimeState::Unloaded;
        record_revoke_audit(
            plugin_id,
            &record.capabilities,
            Some(&record.handle.bundle_id),
            Some(&record.bundle_version),
            Some(&record.integrity_status),
            Some(&record.install_route),
        );
        Ok(())
    }

    /// Gets the execution state of the specified plugin.
    pub fn state_of(&self, plugin_id: &str) -> Option<PluginRuntimeState> {
        self.try_state_of(plugin_id).ok().flatten()
    }

    /// Gets the execution state and reports registry failures explicitly.
    pub fn try_state_of(&self, plugin_id: &str) -> Result<Option<PluginRuntimeState>, PluginError> {
        let state_guard = self
            .state
            .lock()
            .map_err(|_| PluginError::InvocationFailed {
                code: PluginInvokeErrorCode::InternalState,
                message: "plugin runtime state lock is poisoned".to_string(),
            })?;
        Ok(state_guard.get(plugin_id).map(|record| record.state))
    }
}

#[cfg(test)]
mod tests {
    use super::PluginRuntimeManager;
    use crate::config::{
        PluginPolicyMode, PluginPolicySource, PluginPolicyStage, ResolvedPluginPolicy,
    };

    #[test]
    fn prod_permissive_combination_is_detected() {
        let resolved = ResolvedPluginPolicy {
            stage: PluginPolicyStage::Prod,
            stage_source: PluginPolicySource::Cli,
            policy: PluginPolicyMode::Permissive,
            policy_source: PluginPolicySource::Config,
        };
        assert!(PluginRuntimeManager::is_prod_permissive_combination(
            &resolved
        ));
    }
}
