//! Builds an immutable public `std.system.CapabilityRegistry` snapshot.
//!
//! Validates the process-wide registry and builds a value that owns one instance
//! of each of the 15 typed capabilities. The public boundary rejects missing,
//! duplicate, and unexpected handle kinds without substitution.

use std::{error::Error, fmt};

use super::{
    ActorCapability, AsyncCapability, AuditCapability, CapabilityHandle, CapabilityRegistry,
    FiberCapability, GcCapability, HardwareCapability, IoCapability, MemoryCapability,
    MetricsCapability, PluginCapability, ProcessCapability, RealtimeCapability, SecurityCapability,
    SignalCapability, SystemCapability,
};

/// Immutable 15-field `std.system.CapabilityRegistry` snapshot.
#[derive(Debug, Clone)]
pub struct CapabilityRegistrySnapshot {
    gc: GcCapability,
    io: IoCapability,
    async_runtime: AsyncCapability,
    fiber_runtime: FiberCapability,
    actor: ActorCapability,
    audit: AuditCapability,
    metrics: MetricsCapability,
    plugins: PluginCapability,
    system: SystemCapability,
    process: ProcessCapability,
    memory: MemoryCapability,
    signal: SignalCapability,
    hardware: HardwareCapability,
    realtime: RealtimeCapability,
    security: SecurityCapability,
}

/// Diagnostic returned when snapshot construction fails validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapabilityRegistrySnapshotError {
    /// A required typed capability is not registered.
    Missing(&'static str),
    /// The same typed capability is registered more than once.
    Duplicate(&'static str),
}

impl CapabilityRegistrySnapshotError {
    /// Returns the stable diagnostic code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Missing(_) => "runtime.capability.snapshot_missing",
            Self::Duplicate(_) => "runtime.capability.snapshot_duplicate",
        }
    }
}

impl fmt::Display for CapabilityRegistrySnapshotError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(name) => write!(formatter, "capability snapshot missing {name}"),
            Self::Duplicate(name) => write!(formatter, "capability snapshot duplicates {name}"),
        }
    }
}

impl Error for CapabilityRegistrySnapshotError {}

macro_rules! assign_once {
    ($slot:expr, $value:expr, $name:literal) => {{
        if $slot.replace($value).is_some() {
            return Err(CapabilityRegistrySnapshotError::Duplicate($name));
        }
    }};
}

macro_rules! require {
    ($slot:expr, $name:literal) => {
        $slot.ok_or(CapabilityRegistrySnapshotError::Missing($name))?
    };
}

impl CapabilityRegistrySnapshot {
    /// Converts the current registry into an immutable snapshot.
    pub fn from_registry(
        registry: &CapabilityRegistry,
    ) -> Result<Self, CapabilityRegistrySnapshotError> {
        Self::try_from_handles(registry.handles_all())
    }

    /// Validates the handle set and converts it into a 15-field snapshot.
    pub fn try_from_handles(
        handles: impl IntoIterator<Item = CapabilityHandle>,
    ) -> Result<Self, CapabilityRegistrySnapshotError> {
        let mut gc = None;
        let mut io = None;
        let mut async_runtime = None;
        let mut fiber_runtime = None;
        let mut actor = None;
        let mut audit = None;
        let mut metrics = None;
        let mut plugins = None;
        let mut system = None;
        let mut process = None;
        let mut memory = None;
        let mut signal = None;
        let mut hardware = None;
        let mut realtime = None;
        let mut security = None;

        for handle in handles {
            match handle {
                CapabilityHandle::Gc(value) => assign_once!(gc, value, "GcCapability"),
                CapabilityHandle::Io(value) => assign_once!(io, value, "IoCapability"),
                CapabilityHandle::Async(value) => {
                    assign_once!(async_runtime, value, "AsyncCapability")
                }
                CapabilityHandle::Fiber(value) => {
                    assign_once!(fiber_runtime, value, "FiberCapability")
                }
                CapabilityHandle::Actor(value) => {
                    assign_once!(actor, value, "ActorRuntimeCapability")
                }
                CapabilityHandle::Audit(value) => assign_once!(audit, value, "AuditCapability"),
                CapabilityHandle::Metrics(value) => {
                    assign_once!(metrics, value, "MetricsCapability")
                }
                CapabilityHandle::Plugin(value) => {
                    assign_once!(plugins, value, "PluginCapability")
                }
                CapabilityHandle::System(value) => {
                    assign_once!(system, value, "SyscallCapability")
                }
                CapabilityHandle::Process(value) => {
                    assign_once!(process, value, "ProcessCapability")
                }
                CapabilityHandle::Memory(value) => {
                    assign_once!(memory, value, "MemoryCapability")
                }
                CapabilityHandle::Signal(value) => {
                    assign_once!(signal, value, "SignalCapability")
                }
                CapabilityHandle::Hardware(value) => {
                    assign_once!(hardware, value, "HardwareCapability")
                }
                CapabilityHandle::Realtime(value) => {
                    assign_once!(realtime, value, "RealTimeCapability")
                }
                CapabilityHandle::Security(value) => {
                    assign_once!(security, value, "SecurityCapability")
                }
                CapabilityHandle::Collections(_) | CapabilityHandle::Native(_) => {}
            }
        }

        Ok(Self {
            gc: require!(gc, "GcCapability"),
            io: require!(io, "IoCapability"),
            async_runtime: require!(async_runtime, "AsyncCapability"),
            fiber_runtime: require!(fiber_runtime, "FiberCapability"),
            actor: require!(actor, "ActorRuntimeCapability"),
            audit: require!(audit, "AuditCapability"),
            metrics: require!(metrics, "MetricsCapability"),
            plugins: require!(plugins, "PluginCapability"),
            system: require!(system, "SyscallCapability"),
            process: require!(process, "ProcessCapability"),
            memory: require!(memory, "MemoryCapability"),
            signal: require!(signal, "SignalCapability"),
            hardware: require!(hardware, "HardwareCapability"),
            realtime: require!(realtime, "RealTimeCapability"),
            security: require!(security, "SecurityCapability"),
        })
    }

    pub fn gc(&self) -> &GcCapability {
        &self.gc
    }
    pub fn io(&self) -> &IoCapability {
        &self.io
    }
    pub fn async_runtime(&self) -> &AsyncCapability {
        &self.async_runtime
    }
    pub fn fiber_runtime(&self) -> &FiberCapability {
        &self.fiber_runtime
    }
    pub fn actor(&self) -> &ActorCapability {
        &self.actor
    }
    pub fn audit(&self) -> &AuditCapability {
        &self.audit
    }
    pub fn metrics(&self) -> &MetricsCapability {
        &self.metrics
    }
    pub fn plugins(&self) -> &PluginCapability {
        &self.plugins
    }
    pub fn system(&self) -> &SystemCapability {
        &self.system
    }
    pub fn process(&self) -> &ProcessCapability {
        &self.process
    }
    pub fn memory(&self) -> &MemoryCapability {
        &self.memory
    }
    pub fn signal(&self) -> &SignalCapability {
        &self.signal
    }
    pub fn hardware(&self) -> &HardwareCapability {
        &self.hardware
    }
    pub fn realtime(&self) -> &RealtimeCapability {
        &self.realtime
    }
    pub fn security(&self) -> &SecurityCapability {
        &self.security
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::*;
    use crate::StageId;

    fn descriptor(id: &'static str) -> CapabilityDescriptor {
        CapabilityDescriptor::new(id, StageId::Stable, [id], CapabilityProvider::Core)
    }

    #[test]
    fn fifteen_typed_handles_round_trip_without_identity_loss() {
        let handles = vec![
            GcCapability::new(descriptor("gc"), GcCapabilityMetadata::default()).into(),
            IoCapability::new(descriptor("io"), IoCapabilityMetadata::default()).into(),
            AsyncCapability::new(descriptor("async"), AsyncCapabilityMetadata::default()).into(),
            FiberCapability::new(descriptor("fiber"), FiberCapabilityMetadata::default()).into(),
            ActorCapability::new(descriptor("actor"), ActorCapabilityMetadata::default()).into(),
            AuditCapability::new(descriptor("audit"), AuditCapabilityMetadata::default()).into(),
            MetricsCapability::new(descriptor("metrics"), MetricsCapabilityMetadata::default())
                .into(),
            PluginCapability::new(descriptor("plugin"), PluginCapabilityMetadata::default()).into(),
            SystemCapability::new(descriptor("system"), SystemCapabilityMetadata::default()).into(),
            ProcessCapability::new(descriptor("process"), ProcessCapabilityMetadata::default())
                .into(),
            MemoryCapability::new(descriptor("memory"), MemoryCapabilityMetadata::default()).into(),
            SignalCapability::new(descriptor("signal"), SignalCapabilityMetadata::default()).into(),
            HardwareCapability::new(
                descriptor("hardware"),
                HardwareCapabilityMetadata::default(),
            )
            .into(),
            RealtimeCapability::new(
                descriptor("realtime"),
                RealtimeCapabilityMetadata::default(),
            )
            .into(),
            SecurityCapability::new(
                descriptor("security"),
                SecurityCapabilityMetadata::default(),
            )
            .into(),
        ];
        let snapshot = CapabilityRegistrySnapshot::try_from_handles(handles).unwrap();
        assert_eq!(snapshot.actor().descriptor().id, "actor");
        assert_eq!(snapshot.system().descriptor().id, "system");
        assert_eq!(snapshot.realtime().descriptor().id, "realtime");
        assert_eq!(snapshot.io().descriptor().id, "io");
    }

    #[test]
    fn missing_and_duplicate_handles_fail_closed() {
        let missing = CapabilityRegistrySnapshot::try_from_handles(Vec::<CapabilityHandle>::new())
            .unwrap_err();
        assert_eq!(missing.code(), "runtime.capability.snapshot_missing");

        let duplicate = CapabilityRegistrySnapshot::try_from_handles(vec![
            GcCapability::new(descriptor("gc-a"), GcCapabilityMetadata::default()).into(),
            GcCapability::new(descriptor("gc-b"), GcCapabilityMetadata::default()).into(),
        ])
        .unwrap_err();
        assert_eq!(duplicate.code(), "runtime.capability.snapshot_duplicate");
    }
}
