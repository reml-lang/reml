//! Public entry point for the runtime capability subsystem.
//!
//! Descriptors, metadata, contract validation, and registry management share one
//! module so callers can refer to their types consistently. For validation and lookup, use
//! [`CapabilityRegistry`](crate::capability::CapabilityRegistry) and [`CapabilityHandle`](crate::capability::CapabilityHandle).
//! This module also re-exports individual capability types.
//! In Wave 3 Phase G-6, modules under `registry.rs` separate core registry operations
//! from verification.

/// Actor capabilities.
pub mod actor;
/// Async runtime capabilities.
pub mod async_runtime;
/// Audit capabilities.
pub mod audit;
/// Collection capabilities.
pub mod collections;
/// Capability contracts.
pub mod contract;
/// Capability descriptors.
pub mod descriptor;
/// Fiber runtime capabilities.
pub mod fiber_runtime;
/// Garbage collector capabilities.
pub mod gc;
/// Capability handles.
pub mod handle;
/// Hardware capabilities.
pub mod hardware;
/// I/O capabilities.
pub mod io;
/// Memory capabilities.
pub mod memory;
/// Metrics capabilities.
pub mod metrics;
/// Native capabilities.
pub mod native;
/// Plugin capabilities.
pub mod plugin;
/// Process capabilities.
pub mod process;
/// Explicit adapter for the public `std.system.runtime` capability types.
pub mod public_api;
/// Public snapshot adapter for `std.system.CapabilityRegistry`.
pub mod public_snapshot;
/// Real-time capabilities.
pub mod realtime;
/// Capability registry.
pub mod registry;
/// Security capabilities.
pub mod security;
/// Signal capabilities.
pub mod signal;
/// System capabilities.
pub mod system;

/// Re-exports of capability types.
pub use actor::{ActorCapability, ActorCapabilityMetadata, ActorSchedulerKind};
pub use async_runtime::{AsyncCapability, AsyncCapabilityMetadata, AsyncSchedulerKind};
pub use audit::{AuditCapability, AuditCapabilityMetadata, AuditTransport};
pub use collections::{CollectionsCapability, CollectionsCapabilityMetadata};
pub use contract::{
    CapabilityContractSpan, CapabilityRequirement, CapabilityRequirementSet,
    SourceSpanConversionError,
};
pub use descriptor::{
    CapabilityDescriptor, CapabilityId, CapabilityIsolationLevel, CapabilityMetadata,
    CapabilityPermission, CapabilityProvider, CapabilitySandboxProfile, CapabilitySecurityMetadata,
    CapabilitySecuritySignature, CapabilityTimestamp, EffectTag,
};
pub use fiber_runtime::{FiberCapability, FiberCapabilityMetadata, FiberSchedulerKind};
pub use gc::{GcCapability, GcCapabilityMetadata, GcStrategy};
pub use handle::{CapabilityHandle, CapabilityHandleKind, CapabilityHandleTypeError};
pub use hardware::{HardwareAcceleratorKind, HardwareCapability, HardwareCapabilityMetadata};
pub use io::{IoAdapterKind, IoCapability, IoCapabilityMetadata, IoOperationKind};
pub use memory::{MemoryCapability, MemoryCapabilityMetadata, MemoryModel};
pub use metrics::{MetricsCapability, MetricsCapabilityMetadata, MetricsExporterKind};
pub use native::{NativeCapability, NativeCapabilityMetadata};
pub use plugin::{PluginCapability, PluginCapabilityClass, PluginCapabilityMetadata};
pub use process::{ProcessCapability, ProcessCapabilityMetadata, ProcessSpawnStrategy};
pub use public_api::{
    PublicCapabilityDescriptor, PublicCapabilityError, PublicCapabilityErrorKind,
    PublicCapabilityHandle, PublicCapabilityHandleError,
};
pub use public_snapshot::{CapabilityRegistrySnapshot, CapabilityRegistrySnapshotError};
pub use realtime::{RealtimeCapability, RealtimeCapabilityMetadata, RealtimeClockSource};
pub use registry::{CapabilityDescriptorList, CapabilityError, CapabilityRegistry};
pub use registry::{PluginDefinition, PluginDefinitionKind};
pub use security::{
    PluginSandboxProfile, SecurityCapability, SecurityCapabilityMetadata, SecurityPolicyKind,
};
pub use signal::{SignalCapability, SignalCapabilityMetadata};
pub use system::{SystemCapability, SystemCapabilityMetadata};
