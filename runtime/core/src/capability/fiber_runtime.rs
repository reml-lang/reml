//! Handle and metadata for the fiber runtime capability.
//!
//! Models fiber execution requirements, including scheduler kind and thread-local storage support,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the fiber runtime capability.
///
/// Holds a [`CapabilityDescriptor`] and [`FiberCapabilityMetadata`]
/// to expose fiber runtime settings.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, FiberCapability, FiberCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "fiber",
///     StageId::Stable,
///     ["runtime.fiber"],
///     CapabilityProvider::Core,
/// );
/// let capability = FiberCapability::new(descriptor, FiberCapabilityMetadata::default());
/// assert!(capability.metadata().tls_enabled);
/// ```
///
/// # Notes
///
/// - The [`FiberCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct FiberCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for fiber runtime settings.
    metadata: FiberCapabilityMetadata,
}

impl FiberCapability {
    /// Builds a [`FiberCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, FiberCapability, FiberCapabilityMetadata,
    ///     FiberSchedulerKind,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "fiber",
    ///     StageId::Stable,
    ///     ["runtime.fiber"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = FiberCapability::new(
    ///     descriptor,
    ///     FiberCapabilityMetadata {
    ///         scheduler: FiberSchedulerKind::RoundRobin,
    ///         tls_enabled: false,
    ///     },
    /// );
    /// assert!(matches!(
    ///     capability.metadata().scheduler,
    ///     FiberSchedulerKind::RoundRobin
    /// ));
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: FiberCapabilityMetadata) -> Self {
        Self {
            descriptor,
            metadata,
        }
    }

    /// Returns the capability's [`CapabilityDescriptor`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    /// Returns a reference to the [`FiberCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &FiberCapabilityMetadata {
        &self.metadata
    }
}

/// Fiber runtime configuration metadata.
///
/// Records the scheduler kind and whether thread-local storage (TLS) is enabled.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{FiberCapabilityMetadata, FiberSchedulerKind};
///
/// let metadata = FiberCapabilityMetadata {
///     scheduler: FiberSchedulerKind::Fifo,
///     tls_enabled: true,
/// };
/// assert!(metadata.tls_enabled);
/// ```
///
/// # Notes
///
/// - The [`FiberCapabilityMetadata`] owns each field.
/// - The `scheduler`'s `Custom` string reference borrows from the enum value.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FiberCapabilityMetadata {
    /// Scheduler kind in use.
    pub scheduler: FiberSchedulerKind,
    /// Whether thread-local storage (TLS) is enabled.
    pub tls_enabled: bool,
}

impl Default for FiberCapabilityMetadata {
    /// Returns standard defaults with a FIFO scheduler and TLS enabled.
    fn default() -> Self {
        Self {
            scheduler: FiberSchedulerKind::Fifo,
            tls_enabled: true,
        }
    }
}

/// Fiber scheduler kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::FiberSchedulerKind;
///
/// let scheduler = FiberSchedulerKind::Custom("work_stealing".to_string());
/// assert!(matches!(scheduler, FiberSchedulerKind::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FiberSchedulerKind {
    /// First-in, first-out scheduling.
    Fifo,
    /// Round-robin scheduling.
    RoundRobin,
    /// Implementation-specific scheduler name.
    Custom(String),
}
