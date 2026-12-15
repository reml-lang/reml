//! Explicit boundary between public `std.system.runtime` capability types and internal registry classifications.

use std::{collections::BTreeSet, error::Error, fmt, path::PathBuf};

use crate::stage::{StageId, StageRequirement};

use super::registry::CapabilityError;
use super::{
    ActorCapability, AsyncCapability, AuditCapability, CapabilityDescriptor, CapabilityHandle,
    CapabilityProvider, CapabilityTimestamp, FiberCapability, GcCapability, HardwareCapability,
    IoCapability, MemoryCapability, MetricsCapability, PluginCapability, ProcessCapability,
    RealtimeCapability, SecurityCapability, SignalCapability, SystemCapability,
};

/// Six-field read-only snapshot of the public `CapabilityDescriptor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicCapabilityDescriptor {
    pub id: String,
    pub stage: StageId,
    pub effect_scope: BTreeSet<String>,
    pub provider: CapabilityProvider,
    pub manifest_path: Option<PathBuf>,
    pub last_verified_at: Option<CapabilityTimestamp>,
}

impl From<&CapabilityDescriptor> for PublicCapabilityDescriptor {
    fn from(value: &CapabilityDescriptor) -> Self {
        Self {
            id: value.id.clone(),
            stage: value.stage,
            effect_scope: value.effect_scope.clone(),
            provider: value.metadata().provider.clone(),
            manifest_path: value.metadata().manifest_path.clone(),
            last_verified_at: value.metadata().last_verified_at,
        }
    }
}

/// Stable six-case classification of public capability errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum PublicCapabilityErrorKind {
    NotFound = 0,
    AlreadyRegistered = 1,
    InvalidHandle = 2,
    SecurityViolation = 3,
    UnsafeViolation = 4,
    StageViolation = 5,
}

/// Six-field read-only diagnostic that keeps the internal error enum out of the ABI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicCapabilityError {
    pub kind: PublicCapabilityErrorKind,
    pub capability_id: Option<String>,
    pub required_stage: Option<StageRequirement>,
    pub actual_stage: Option<StageId>,
    pub capability_metadata: Option<PublicCapabilityDescriptor>,
    pub message: Option<String>,
}

impl From<&CapabilityError> for PublicCapabilityError {
    fn from(value: &CapabilityError) -> Self {
        let (kind, capability_id, required_stage) = match value {
            CapabilityError::AlreadyRegistered { capability_id, .. } => (
                PublicCapabilityErrorKind::AlreadyRegistered,
                Some(capability_id.clone()),
                None,
            ),
            CapabilityError::NotRegistered { capability_id, .. } => (
                PublicCapabilityErrorKind::NotFound,
                Some(capability_id.clone()),
                None,
            ),
            CapabilityError::StageViolation {
                capability_id,
                required,
                ..
            } => (
                PublicCapabilityErrorKind::StageViolation,
                Some(capability_id.clone()),
                Some(*required),
            ),
            CapabilityError::EffectScopeMismatch {
                capability_id,
                required_stage,
                ..
            } => (
                PublicCapabilityErrorKind::SecurityViolation,
                Some(capability_id.clone()),
                Some(*required_stage),
            ),
            CapabilityError::ContractViolation { capability_id, .. } => (
                PublicCapabilityErrorKind::InvalidHandle,
                Some(capability_id.clone()),
                None,
            ),
            CapabilityError::ManifestLoadFailure { .. } => {
                (PublicCapabilityErrorKind::InvalidHandle, None, None)
            }
        };
        Self {
            kind,
            capability_id,
            required_stage,
            actual_stage: value.actual_stage(),
            capability_metadata: value.descriptor().map(PublicCapabilityDescriptor::from),
            message: Some(value.detail().to_owned()),
        }
    }
}

/// Stable failure for internal capability cases that cannot be exposed publicly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicCapabilityHandleError {
    InternalCase(&'static str),
}

impl fmt::Display for PublicCapabilityHandleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InternalCase(name) => write!(formatter, "capability case '{name}' is internal"),
        }
    }
}

impl Error for PublicCapabilityHandleError {}

/// Public 15-case sum derived from the internal 17-case carrier by omitting `Collections` and `Native`.
#[derive(Debug, Clone)]
pub enum PublicCapabilityHandle {
    Gc(GcCapability),
    Io(IoCapability),
    Async(AsyncCapability),
    Fiber(FiberCapability),
    Actor(ActorCapability),
    Audit(AuditCapability),
    Metrics(MetricsCapability),
    Plugin(PluginCapability),
    System(SystemCapability),
    Process(ProcessCapability),
    Memory(MemoryCapability),
    Signal(SignalCapability),
    Hardware(HardwareCapability),
    RealTime(RealtimeCapability),
    Security(SecurityCapability),
}

impl TryFrom<CapabilityHandle> for PublicCapabilityHandle {
    type Error = PublicCapabilityHandleError;

    fn try_from(value: CapabilityHandle) -> Result<Self, Self::Error> {
        Ok(match value {
            CapabilityHandle::Gc(value) => Self::Gc(value),
            CapabilityHandle::Io(value) => Self::Io(value),
            CapabilityHandle::Async(value) => Self::Async(value),
            CapabilityHandle::Fiber(value) => Self::Fiber(value),
            CapabilityHandle::Actor(value) => Self::Actor(value),
            CapabilityHandle::Audit(value) => Self::Audit(value),
            CapabilityHandle::Metrics(value) => Self::Metrics(value),
            CapabilityHandle::Plugin(value) => Self::Plugin(value),
            CapabilityHandle::System(value) => Self::System(value),
            CapabilityHandle::Process(value) => Self::Process(value),
            CapabilityHandle::Memory(value) => Self::Memory(value),
            CapabilityHandle::Signal(value) => Self::Signal(value),
            CapabilityHandle::Hardware(value) => Self::Hardware(value),
            CapabilityHandle::Realtime(value) => Self::RealTime(value),
            CapabilityHandle::Security(value) => Self::Security(value),
            CapabilityHandle::Collections(_) => {
                return Err(PublicCapabilityHandleError::InternalCase("Collections"));
            }
            CapabilityHandle::Native(_) => {
                return Err(PublicCapabilityHandleError::InternalCase("Native"));
            }
        })
    }
}

impl PublicCapabilityHandle {
    /// Looks up the stable tag for a public constructor name.
    pub fn tag_for_case(name: &str) -> Option<u32> {
        match name {
            "Gc" => Some(0),
            "Io" => Some(1),
            "Async" => Some(2),
            "Fiber" => Some(3),
            "Actor" => Some(4),
            "Audit" => Some(5),
            "Metrics" => Some(6),
            "Plugin" => Some(7),
            "System" => Some(8),
            "Process" => Some(9),
            "Memory" => Some(10),
            "Signal" => Some(11),
            "Hardware" => Some(12),
            "RealTime" => Some(13),
            "Security" => Some(14),
            _ => None,
        }
    }

    /// Stable tag in public constructor order.
    pub const fn tag(&self) -> u32 {
        match self {
            Self::Gc(_) => 0,
            Self::Io(_) => 1,
            Self::Async(_) => 2,
            Self::Fiber(_) => 3,
            Self::Actor(_) => 4,
            Self::Audit(_) => 5,
            Self::Metrics(_) => 6,
            Self::Plugin(_) => 7,
            Self::System(_) => 8,
            Self::Process(_) => 9,
            Self::Memory(_) => 10,
            Self::Signal(_) => 11,
            Self::Hardware(_) => 12,
            Self::RealTime(_) => 13,
            Self::Security(_) => 14,
        }
    }
}
