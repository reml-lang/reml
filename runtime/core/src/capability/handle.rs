//! Type-erased capability handles and conversion utilities.
//!
//! The [`CapabilityHandle`] enum unifies capability kinds for registry and contract
//! validation. Use an `as_*` method to borrow a concrete type or a
//! `TryFrom` implementation to convert to it.

use std::{error::Error, fmt};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{
    actor::ActorCapability, async_runtime::AsyncCapability, audit::AuditCapability,
    collections::CollectionsCapability, fiber_runtime::FiberCapability, gc::GcCapability,
    hardware::HardwareCapability, io::IoCapability, memory::MemoryCapability,
    metrics::MetricsCapability, native::NativeCapability, plugin::PluginCapability,
    process::ProcessCapability, realtime::RealtimeCapability, security::SecurityCapability,
    signal::SignalCapability, system::SystemCapability, CapabilityDescriptor,
};

/// Handle for one of the concrete capability types.
///
/// Each variant stores a concrete capability so callers can use a common API.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityHandle, CapabilityProvider, IoCapability,
///     IoCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "io",
///     StageId::Stable,
///     ["io.read"],
///     CapabilityProvider::Core,
/// );
/// let handle =
///     CapabilityHandle::from(IoCapability::new(descriptor, IoCapabilityMetadata::default()));
/// assert!(handle.as_io().is_some());
/// ```
///
/// # Notes
///
/// - The [`CapabilityHandle`] takes ownership of the capability value inside each variant.
/// - References returned by `descriptor` and `as_*` borrow from `self`.
/// - Shared references allow thread-safe reads of the enum.
#[derive(Debug, Clone)]
pub enum CapabilityHandle {
    /// Stores the garbage collector capability.
    Gc(GcCapability),
    /// Stores the I/O capability.
    Io(IoCapability),
    /// Stores the async runtime capability.
    Async(AsyncCapability),
    /// Stores the fiber runtime capability.
    Fiber(FiberCapability),
    /// Stores the collection capability.
    Collections(CollectionsCapability),
    /// Stores the audit capability.
    Audit(AuditCapability),
    /// Stores the metrics capability.
    Metrics(MetricsCapability),
    /// Stores the memory capability.
    Memory(MemoryCapability),
    /// Stores the security capability.
    Security(SecurityCapability),
    /// Stores the native capability.
    Native(NativeCapability),
    /// Stores the plugin capability.
    Plugin(PluginCapability),
    /// Stores the actor capability.
    Actor(ActorCapability),
    /// Stores the process capability.
    Process(ProcessCapability),
    /// Stores the system capability.
    System(SystemCapability),
    /// Stores the signal capability.
    Signal(SignalCapability),
    /// Stores the hardware capability.
    Hardware(HardwareCapability),
    /// Stores the real-time capability.
    Realtime(RealtimeCapability),
}

impl CapabilityHandle {
    /// Borrows the stored capability's [`CapabilityDescriptor`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The internal state is read-only and can be used concurrently without extra synchronization.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        match self {
            CapabilityHandle::Gc(handle) => handle.descriptor(),
            CapabilityHandle::Io(handle) => handle.descriptor(),
            CapabilityHandle::Async(handle) => handle.descriptor(),
            CapabilityHandle::Fiber(handle) => handle.descriptor(),
            CapabilityHandle::Collections(handle) => handle.descriptor(),
            CapabilityHandle::Audit(handle) => handle.descriptor(),
            CapabilityHandle::Metrics(handle) => handle.descriptor(),
            CapabilityHandle::Memory(handle) => handle.descriptor(),
            CapabilityHandle::Security(handle) => handle.descriptor(),
            CapabilityHandle::Native(handle) => handle.descriptor(),
            CapabilityHandle::Plugin(handle) => handle.descriptor(),
            CapabilityHandle::Actor(handle) => handle.descriptor(),
            CapabilityHandle::Process(handle) => handle.descriptor(),
            CapabilityHandle::System(handle) => handle.descriptor(),
            CapabilityHandle::Signal(handle) => handle.descriptor(),
            CapabilityHandle::Hardware(handle) => handle.descriptor(),
            CapabilityHandle::Realtime(handle) => handle.descriptor(),
        }
    }

    /// Returns the handle kind as a [`CapabilityHandleKind`].
    ///
    /// # Notes
    ///
    /// - The returned value is `Copy`, so this requires no ownership transfer.
    /// - The result describes the current variant of `self`.
    /// - The read-only operation requires no additional synchronization when called concurrently.
    pub fn kind(&self) -> CapabilityHandleKind {
        match self {
            CapabilityHandle::Gc(_) => CapabilityHandleKind::Gc,
            CapabilityHandle::Io(_) => CapabilityHandleKind::Io,
            CapabilityHandle::Async(_) => CapabilityHandleKind::Async,
            CapabilityHandle::Fiber(_) => CapabilityHandleKind::Fiber,
            CapabilityHandle::Collections(_) => CapabilityHandleKind::Collections,
            CapabilityHandle::Audit(_) => CapabilityHandleKind::Audit,
            CapabilityHandle::Metrics(_) => CapabilityHandleKind::Metrics,
            CapabilityHandle::Memory(_) => CapabilityHandleKind::Memory,
            CapabilityHandle::Security(_) => CapabilityHandleKind::Security,
            CapabilityHandle::Native(_) => CapabilityHandleKind::Native,
            CapabilityHandle::Plugin(_) => CapabilityHandleKind::Plugin,
            CapabilityHandle::Actor(_) => CapabilityHandleKind::Actor,
            CapabilityHandle::Process(_) => CapabilityHandleKind::Process,
            CapabilityHandle::System(_) => CapabilityHandleKind::System,
            CapabilityHandle::Signal(_) => CapabilityHandleKind::Signal,
            CapabilityHandle::Hardware(_) => CapabilityHandleKind::Hardware,
            CapabilityHandle::Realtime(_) => CapabilityHandleKind::Realtime,
        }
    }

    /// Borrows the garbage collector capability if this handle contains it.
    pub fn as_gc(&self) -> Option<&GcCapability> {
        match self {
            CapabilityHandle::Gc(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the I/O capability if this handle contains it.
    pub fn as_io(&self) -> Option<&IoCapability> {
        match self {
            CapabilityHandle::Io(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the async runtime capability if this handle contains it.
    pub fn as_async(&self) -> Option<&AsyncCapability> {
        match self {
            CapabilityHandle::Async(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the fiber runtime capability if this handle contains it.
    pub fn as_fiber(&self) -> Option<&FiberCapability> {
        match self {
            CapabilityHandle::Fiber(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the collection capability if this handle contains it.
    pub fn as_collections(&self) -> Option<&CollectionsCapability> {
        match self {
            CapabilityHandle::Collections(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the audit capability if this handle contains it.
    pub fn as_audit(&self) -> Option<&AuditCapability> {
        match self {
            CapabilityHandle::Audit(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the metrics capability if this handle contains it.
    pub fn as_metrics(&self) -> Option<&MetricsCapability> {
        match self {
            CapabilityHandle::Metrics(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the memory capability if this handle contains it.
    pub fn as_memory(&self) -> Option<&MemoryCapability> {
        match self {
            CapabilityHandle::Memory(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the security capability if this handle contains it.
    pub fn as_security(&self) -> Option<&SecurityCapability> {
        match self {
            CapabilityHandle::Security(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the native capability if this handle contains it.
    pub fn as_native(&self) -> Option<&NativeCapability> {
        match self {
            CapabilityHandle::Native(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the plugin capability if this handle contains it.
    pub fn as_plugin(&self) -> Option<&PluginCapability> {
        match self {
            CapabilityHandle::Plugin(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the actor capability if this handle contains it.
    pub fn as_actor(&self) -> Option<&ActorCapability> {
        match self {
            CapabilityHandle::Actor(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the process capability if this handle contains it.
    pub fn as_process(&self) -> Option<&ProcessCapability> {
        match self {
            CapabilityHandle::Process(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the system capability if this handle contains it.
    pub fn as_system(&self) -> Option<&SystemCapability> {
        match self {
            CapabilityHandle::System(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the signal capability if this handle contains it.
    pub fn as_signal(&self) -> Option<&SignalCapability> {
        match self {
            CapabilityHandle::Signal(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the hardware capability if this handle contains it.
    pub fn as_hardware(&self) -> Option<&HardwareCapability> {
        match self {
            CapabilityHandle::Hardware(handle) => Some(handle),
            _ => None,
        }
    }

    /// Borrows the real-time capability if this handle contains it.
    pub fn as_realtime(&self) -> Option<&RealtimeCapability> {
        match self {
            CapabilityHandle::Realtime(handle) => Some(handle),
            _ => None,
        }
    }
}

impl From<GcCapability> for CapabilityHandle {
    fn from(value: GcCapability) -> Self {
        CapabilityHandle::Gc(value)
    }
}

impl From<IoCapability> for CapabilityHandle {
    fn from(value: IoCapability) -> Self {
        CapabilityHandle::Io(value)
    }
}

impl From<AsyncCapability> for CapabilityHandle {
    fn from(value: AsyncCapability) -> Self {
        CapabilityHandle::Async(value)
    }
}

impl From<FiberCapability> for CapabilityHandle {
    fn from(value: FiberCapability) -> Self {
        CapabilityHandle::Fiber(value)
    }
}

impl From<CollectionsCapability> for CapabilityHandle {
    fn from(value: CollectionsCapability) -> Self {
        CapabilityHandle::Collections(value)
    }
}

impl From<AuditCapability> for CapabilityHandle {
    fn from(value: AuditCapability) -> Self {
        CapabilityHandle::Audit(value)
    }
}

impl From<MetricsCapability> for CapabilityHandle {
    fn from(value: MetricsCapability) -> Self {
        CapabilityHandle::Metrics(value)
    }
}

impl From<MemoryCapability> for CapabilityHandle {
    fn from(value: MemoryCapability) -> Self {
        CapabilityHandle::Memory(value)
    }
}

impl From<SecurityCapability> for CapabilityHandle {
    fn from(value: SecurityCapability) -> Self {
        CapabilityHandle::Security(value)
    }
}

impl From<NativeCapability> for CapabilityHandle {
    fn from(value: NativeCapability) -> Self {
        CapabilityHandle::Native(value)
    }
}

impl From<PluginCapability> for CapabilityHandle {
    fn from(value: PluginCapability) -> Self {
        CapabilityHandle::Plugin(value)
    }
}

impl From<ActorCapability> for CapabilityHandle {
    fn from(value: ActorCapability) -> Self {
        CapabilityHandle::Actor(value)
    }
}

impl From<ProcessCapability> for CapabilityHandle {
    fn from(value: ProcessCapability) -> Self {
        CapabilityHandle::Process(value)
    }
}

impl From<SystemCapability> for CapabilityHandle {
    fn from(value: SystemCapability) -> Self {
        CapabilityHandle::System(value)
    }
}

impl From<SignalCapability> for CapabilityHandle {
    fn from(value: SignalCapability) -> Self {
        CapabilityHandle::Signal(value)
    }
}

impl From<HardwareCapability> for CapabilityHandle {
    fn from(value: HardwareCapability) -> Self {
        CapabilityHandle::Hardware(value)
    }
}

impl From<RealtimeCapability> for CapabilityHandle {
    fn from(value: RealtimeCapability) -> Self {
        CapabilityHandle::Realtime(value)
    }
}

/// Kind of a `CapabilityHandle`.
///
/// Lightweight enum identifying the active variant of a [`CapabilityHandle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityHandleKind {
    /// Identifies the garbage collector capability.
    Gc,
    /// Identifies the I/O capability.
    Io,
    /// Identifies the async runtime capability.
    Async,
    /// Identifies the fiber runtime capability.
    Fiber,
    /// Identifies the collection capability.
    Collections,
    /// Identifies the audit capability.
    Audit,
    /// Identifies the metrics capability.
    Metrics,
    /// Identifies the memory capability.
    Memory,
    /// Identifies the security capability.
    Security,
    /// Identifies the native capability.
    Native,
    /// Identifies the plugin capability.
    Plugin,
    /// Identifies the actor capability.
    Actor,
    /// Identifies the process capability.
    Process,
    /// Identifies the system capability.
    System,
    /// Identifies the signal capability.
    Signal,
    /// Identifies the hardware capability.
    Hardware,
    /// Identifies the real-time capability.
    Realtime,
}

/// Error indicating that a capability handle has the wrong kind.
///
/// Returned by a failed `TryFrom<CapabilityHandle>` conversion, with the expected and actual kinds.
#[derive(Debug, Clone)]
pub struct CapabilityHandleTypeError {
    /// Kind expected by the caller.
    expected: CapabilityHandleKind,
    /// Kind actually stored in the handle.
    actual: CapabilityHandleKind,
}

impl CapabilityHandleTypeError {
    /// Creates a [`CapabilityHandleTypeError`] from the expected and actual kinds.
    pub fn new(expected: CapabilityHandleKind, actual: CapabilityHandleKind) -> Self {
        Self { expected, actual }
    }

    /// Returns the expected [`CapabilityHandleKind`].
    pub fn expected(&self) -> CapabilityHandleKind {
        self.expected
    }

    /// Returns the actual [`CapabilityHandleKind`].
    pub fn actual(&self) -> CapabilityHandleKind {
        self.actual
    }
}

impl fmt::Display for CapabilityHandleTypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "capability handle mismatch: expected {:?}, got {:?}",
            self.expected, self.actual
        )
    }
}

impl Error for CapabilityHandleTypeError {}

/// Generates `TryFrom` implementations from [`CapabilityHandle`] to concrete types.
macro_rules! impl_try_from_handle {
    ($ty:ty, $variant:ident, $kind:ident) => {
        impl TryFrom<CapabilityHandle> for $ty {
            type Error = CapabilityHandleTypeError;

            fn try_from(value: CapabilityHandle) -> Result<Self, Self::Error> {
                if let CapabilityHandle::$variant(inner) = value {
                    Ok(inner)
                } else {
                    Err(CapabilityHandleTypeError::new(
                        CapabilityHandleKind::$kind,
                        value.kind(),
                    ))
                }
            }
        }

        impl<'a> TryFrom<&'a CapabilityHandle> for &'a $ty {
            type Error = CapabilityHandleTypeError;

            fn try_from(value: &'a CapabilityHandle) -> Result<Self, Self::Error> {
                if let CapabilityHandle::$variant(inner) = value {
                    Ok(inner)
                } else {
                    Err(CapabilityHandleTypeError::new(
                        CapabilityHandleKind::$kind,
                        value.kind(),
                    ))
                }
            }
        }
    };
}

impl_try_from_handle!(GcCapability, Gc, Gc);
impl_try_from_handle!(IoCapability, Io, Io);
impl_try_from_handle!(AsyncCapability, Async, Async);
impl_try_from_handle!(FiberCapability, Fiber, Fiber);
impl_try_from_handle!(CollectionsCapability, Collections, Collections);
impl_try_from_handle!(AuditCapability, Audit, Audit);
impl_try_from_handle!(MetricsCapability, Metrics, Metrics);
impl_try_from_handle!(MemoryCapability, Memory, Memory);
impl_try_from_handle!(SecurityCapability, Security, Security);
impl_try_from_handle!(NativeCapability, Native, Native);
impl_try_from_handle!(PluginCapability, Plugin, Plugin);
impl_try_from_handle!(ActorCapability, Actor, Actor);
impl_try_from_handle!(ProcessCapability, Process, Process);
impl_try_from_handle!(SystemCapability, System, System);
impl_try_from_handle!(SignalCapability, Signal, Signal);
impl_try_from_handle!(HardwareCapability, Hardware, Hardware);
impl_try_from_handle!(RealtimeCapability, Realtime, Realtime);
