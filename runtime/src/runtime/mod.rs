//! Core Reml runtime execution.
//!
//! Provides async execution, fibers, plugins, I/O, and signals.
//! Implements the internal runtime behind `std.system.runtime`, `std.concurrency.*`, and plugin execution.
//! Use [`api`](crate::runtime::api) as the entry point and consult [`plugin`](crate::runtime::plugin) and [`signal`](crate::runtime::signal) as needed.
//! See [`async_bridge`](crate::runtime::async_bridge), [`async_scheduler`](crate::runtime::async_scheduler), and [`fiber`](crate::runtime::fiber) for execution details.

/// Runtime API entry points.
pub mod api;
/// Async execution bridge.
pub mod async_bridge;
/// Async scheduler implementation.
pub mod async_scheduler;
/// Runtime bridge registry.
pub mod bridge;
/// Fiber execution.
pub mod fiber;
pub mod hardware_counter;
/// I/O handlers.
pub mod io_handler;
/// Plugin types.
pub mod plugin;
/// Types for audit fields in permissive mode.
pub mod plugin_audit_fields;
/// Plugin execution bridge.
#[path = "plugin_execution_bridge.rs"]
pub mod plugin_bridge;
/// Plugin operation contract types.
#[path = "plugin_action_contract.rs"]
pub mod plugin_contract;
/// Plugin management.
#[path = "plugin_runtime_manager.rs"]
pub mod plugin_manager;
/// Owner of the public invocation path for installed Wasm plugins.
#[cfg(feature = "wasm_plugin_host")]
pub mod plugin_public_invoke;
pub(crate) mod plugin_public_native;
#[cfg(feature = "wasm_plugin_host")]
pub(crate) mod plugin_registration;
#[cfg(all(
    feature = "official_native_plugin_export",
    reml_native_plugin_host,
    any(unix, feature = "realtime_plugin_export")
))]
mod realtime_plugin_export;
pub mod realtime_plugin_host;
pub mod realtime_provider;
/// Signal types.
pub mod signal;
/// Minimal public APIs for the `std.concurrency.*` facades.
pub mod std_concurrency_runtime;
/// Task scope management.
pub mod task_scope;
/// Minimal public API for `std.interop.c.raw`.
pub mod unsafe_ops;
#[cfg(all(
    feature = "official_native_plugin_export",
    reml_native_plugin_host,
    windows,
    not(feature = "realtime_plugin_export")
))]
mod windows_resource_plugin_export;

/// Re-exports the main plugin operation contract types.
pub use plugin_contract::{
    PluginActionKind, PluginActionRequest, PluginDecision, PluginDryRunCheck, PluginDryRunResponse,
    PluginInstallResponse, PluginInstalledEntry, PluginStage, PluginVerificationPolicyContract,
    PluginVerificationResult, PluginVerifyResponse,
};
/// Re-exports signal types.
pub use signal::{Signal, SignalError, SignalErrorKind, SignalInfo};
