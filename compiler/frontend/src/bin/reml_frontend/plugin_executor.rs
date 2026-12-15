//! Builds the plugin runtime manager, applies the trust store, and executes the action.
use reml_runtime::runtime::{
    plugin::{PluginError, PluginLoader, PluginTrustStore},
    plugin_bridge::PluginMetadataBridge,
    plugin_contract::{
        PluginActionRequest, PluginDryRunResponse, PluginInstallResponse, PluginVerifyResponse,
    },
    plugin_manager::PluginRuntimeManager,
};

pub(super) fn run_plugin_install_action(
    request: &PluginActionRequest,
    trust_store_path: Option<&str>,
) -> Result<PluginInstallResponse, PluginError> {
    let manager = plugin_manager_with_trust_store(trust_store_path)?;
    manager.execute_install_action(request)
}

pub(super) fn run_plugin_verify_action(
    request: &PluginActionRequest,
    trust_store_path: Option<&str>,
) -> Result<PluginVerifyResponse, PluginError> {
    let manager = plugin_manager_with_trust_store(trust_store_path)?;
    manager.execute_verify_action(request)
}

pub(super) fn run_plugin_dry_run_action(
    request: &PluginActionRequest,
    trust_store_path: Option<&str>,
) -> Result<PluginDryRunResponse, PluginError> {
    let manager = plugin_manager_with_trust_store(trust_store_path)?;
    manager.execute_dry_run_action(request)
}

pub(super) fn plugin_loader_with_trust_store(
    path: Option<&str>,
) -> Result<PluginLoader, PluginError> {
    let loader = PluginLoader::new();
    let Some(path) = path else {
        return Ok(loader);
    };
    let trust_store = PluginTrustStore::load_path(path)?;
    Ok(loader.with_trust_store(trust_store)?)
}

fn plugin_manager_with_trust_store(
    trust_store_path: Option<&str>,
) -> Result<PluginRuntimeManager, PluginError> {
    let loader = plugin_loader_with_trust_store(trust_store_path)?;
    let bridge = PluginMetadataBridge::new();
    let manager = PluginRuntimeManager::new(loader, Box::new(bridge));
    Ok(manager)
}
