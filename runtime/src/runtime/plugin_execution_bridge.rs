//! Public facade for plugin execution bridges.
//!
//! Exposes native and Wasm execution through the same module path.
//! Separate internal modules implement those routes.
//! This module provides the execution bridge.
//! Plugin management, manifests, and registry operations have their own providers.

#[path = "plugin_bridge_base_lane.rs"]
mod plugin_bridge_base_lane;
#[path = "plugin_bridge_native_lane.rs"]
mod plugin_bridge_native_lane;
#[cfg(feature = "wasm_plugin_host")]
#[path = "plugin_bridge_wasm_lane.rs"]
mod plugin_bridge_wasm_lane;

pub use plugin_bridge_base_lane::{
    PluginExecutionBridge, PluginInstance, PluginInvokeRequest, PluginInvokeResponse,
    PluginLoadRequest, PluginSandboxConstraint, PluginSandboxFileAccess,
    PluginSandboxNetworkAccess,
};
pub use plugin_bridge_native_lane::{
    NativePluginExecutionBridge, NativePluginTestBridge, PluginMetadataBridge,
};
#[cfg(feature = "wasm_plugin_host")]
pub use plugin_bridge_wasm_lane::PluginWasmBridge;
