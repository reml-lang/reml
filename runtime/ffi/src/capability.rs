//! Re-exports the compatibility paths under `crate::capability::*` for the FFI layer.
//! The implementations live in their respective modules, including `registry.rs`
//! and `manifest_contract.rs`.

pub mod contract {
    //! Re-exports capability contract types.
    //!
    //! Exposes the manifest contract types under `crate::capability::contract::*`.

    #[cfg(not(feature = "runtime_support"))]
    #[allow(unused_imports)]
    pub use crate::manifest_contract::{
        CapabilityContractSpan, CapabilityRequirement, CapabilityRequirementSet,
    };
    #[cfg(feature = "runtime_support")]
    #[allow(unused_imports)]
    pub use crate::runtime_capability_support::contract::*;
}

pub mod registry {
    //! Re-exports capability registry types.
    //!
    //! Exposes the runtime validation API under `crate::capability::registry::*`.

    #[cfg(not(feature = "runtime_support"))]
    #[allow(unused_imports)]
    pub use crate::registry::{
        BridgeIntent, BridgeStageTraceStep, CapabilityError, CapabilityRegistry,
        RuntimeBridgeRegistry, RuntimeBridgeStreamSignal,
    };
    #[cfg(feature = "runtime_support")]
    #[allow(unused_imports)]
    pub use crate::runtime_capability_support::registry::*;
}

/// Re-exports the capability validation error type.
#[cfg(not(feature = "runtime_support"))]
#[allow(unused_imports)]
pub use crate::{
    capability_handle::{CapabilityHandle, IoCapability, IoCapabilityMetadata},
    capability_metadata::{CapabilityDescriptor, CapabilityProvider},
    registry::{CapabilityError, CapabilityRegistry},
};

#[cfg(not(feature = "runtime_support"))]
#[allow(unused_imports)]
pub use crate::capability_metadata::PluginCapabilityMetadata;

#[cfg(feature = "runtime_support")]
#[allow(unused_imports)]
pub use crate::runtime_capability_support::{
    CapabilityDescriptor, CapabilityError, CapabilityHandle, CapabilityHandleKind, CapabilityId,
    CapabilityIsolationLevel, CapabilityMetadata, CapabilityPermission, CapabilityProvider,
    CapabilityRegistry, CapabilitySandboxProfile, CapabilitySecurityMetadata,
    CapabilitySecuritySignature, CapabilityTimestamp, EffectTag, IoCapability,
    IoCapabilityMetadata, PluginCapability, PluginCapabilityClass, PluginCapabilityMetadata,
    PluginSandboxProfile,
};
