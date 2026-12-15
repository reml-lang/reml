//! Handle and metadata for the async runtime capability.
//!
//! Models async execution requirements, including scheduler kind, backpressure, and blocking adapter support,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the async runtime capability.
///
/// Holds a [`CapabilityDescriptor`] and [`AsyncCapabilityMetadata`]
/// to expose async runtime characteristics.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     AsyncCapability, AsyncCapabilityMetadata, CapabilityDescriptor, CapabilityProvider,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "async",
///     StageId::Stable,
///     ["runtime.async"],
///     CapabilityProvider::Core,
/// );
/// let capability = AsyncCapability::new(descriptor, AsyncCapabilityMetadata::default());
/// assert!(capability.metadata().supports_backpressure);
/// ```
///
/// # Notes
///
/// - The [`AsyncCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct AsyncCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for async runtime settings.
    metadata: AsyncCapabilityMetadata,
}

impl AsyncCapability {
    /// Builds a [`AsyncCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     AsyncCapability, AsyncCapabilityMetadata, AsyncSchedulerKind, CapabilityDescriptor,
    ///     CapabilityProvider,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "async",
    ///     StageId::Stable,
    ///     ["runtime.async"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = AsyncCapability::new(
    ///     descriptor,
    ///     AsyncCapabilityMetadata {
    ///         scheduler: AsyncSchedulerKind::Actor,
    ///         supports_backpressure: true,
    ///         supports_blocking_adapter: true,
    ///     },
    /// );
    /// assert!(capability.metadata().supports_blocking_adapter);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: AsyncCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`AsyncCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &AsyncCapabilityMetadata {
        &self.metadata
    }
}

/// Async runtime configuration metadata.
///
/// Records the scheduler kind and support for backpressure and blocking adapters.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{AsyncCapabilityMetadata, AsyncSchedulerKind};
///
/// let metadata = AsyncCapabilityMetadata {
///     scheduler: AsyncSchedulerKind::MultiThread,
///     supports_backpressure: true,
///     supports_blocking_adapter: false,
/// };
/// assert!(matches!(metadata.scheduler, AsyncSchedulerKind::MultiThread));
/// ```
///
/// # Notes
///
/// - The [`AsyncCapabilityMetadata`] owns each field.
/// - The `scheduler`'s `Custom` string reference borrows from the enum value.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AsyncCapabilityMetadata {
    /// Scheduler kind in use.
    pub scheduler: AsyncSchedulerKind,
    /// Whether the runtime supports backpressure.
    pub supports_backpressure: bool,
    /// Whether the runtime supports blocking adapters.
    pub supports_blocking_adapter: bool,
}

impl Default for AsyncCapabilityMetadata {
    /// Returns standard defaults for multithreaded execution.
    ///
    /// Enables backpressure and disables blocking adapters by default.
    fn default() -> Self {
        Self {
            scheduler: AsyncSchedulerKind::MultiThread,
            supports_backpressure: true,
            supports_blocking_adapter: false,
        }
    }
}

/// Async scheduler kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::AsyncSchedulerKind;
///
/// let scheduler = AsyncSchedulerKind::Custom("work_stealing".to_string());
/// assert!(matches!(scheduler, AsyncSchedulerKind::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AsyncSchedulerKind {
    /// Single-threaded scheduler.
    SingleThread,
    /// Multithreaded scheduler.
    MultiThread,
    /// Actor-based scheduler.
    Actor,
    /// Implementation-specific scheduler name.
    Custom(String),
}
