//! Handle and metadata for the process capability.
//!
//! Models process control requirements, including spawn and kill permissions and launch strategies,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the process capability.
///
/// Holds a [`CapabilityDescriptor`] and [`ProcessCapabilityMetadata`]
/// to expose runtime process control requirements.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, ProcessCapability, ProcessCapabilityMetadata,
///     ProcessSpawnStrategy,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "process",
///     StageId::Stable,
///     ["process.spawn", "process.kill"],
///     CapabilityProvider::Core,
/// );
/// let capability = ProcessCapability::new(
///     descriptor,
///     ProcessCapabilityMetadata {
///         supports_spawn: true,
///         supports_kill: true,
///         spawn_strategy: ProcessSpawnStrategy::Async,
///     },
/// );
/// assert!(capability.metadata().supports_spawn);
/// ```
///
/// # Notes
///
/// - The [`ProcessCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct ProcessCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for process control.
    metadata: ProcessCapabilityMetadata,
}

impl ProcessCapability {
    /// Builds a [`ProcessCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, ProcessCapability, ProcessCapabilityMetadata,
    ///     ProcessSpawnStrategy,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "process",
    ///     StageId::Stable,
    ///     ["process.spawn", "process.kill"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = ProcessCapability::new(
    ///     descriptor,
    ///     ProcessCapabilityMetadata {
    ///         supports_spawn: true,
    ///         supports_kill: false,
    ///         spawn_strategy: ProcessSpawnStrategy::Blocking,
    ///     },
    /// );
    /// assert!(!capability.metadata().supports_kill);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: ProcessCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`ProcessCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &ProcessCapabilityMetadata {
        &self.metadata
    }
}

/// Process control metadata.
///
/// Records spawn and kill permissions and the process launch strategy.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{ProcessCapabilityMetadata, ProcessSpawnStrategy};
///
/// let metadata = ProcessCapabilityMetadata {
///     supports_spawn: true,
///     supports_kill: false,
///     spawn_strategy: ProcessSpawnStrategy::ExternalBridge,
/// };
/// assert!(matches!(
///     metadata.spawn_strategy,
///     ProcessSpawnStrategy::ExternalBridge
/// ));
/// ```
///
/// # Notes
///
/// - The [`ProcessCapabilityMetadata`] owns each field.
/// - The string reference in `spawn_strategy` borrows from the enum value.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProcessCapabilityMetadata {
    /// Whether spawning processes is allowed.
    pub supports_spawn: bool,
    /// Whether killing processes is allowed.
    pub supports_kill: bool,
    /// Strategy used to launch processes.
    pub spawn_strategy: ProcessSpawnStrategy,
}

impl Default for ProcessCapabilityMetadata {
    /// Returns standard defaults that allow both spawn and kill operations.
    ///
    /// Uses the synchronous [`ProcessSpawnStrategy::Blocking`] strategy.
    fn default() -> Self {
        Self {
            supports_spawn: true,
            supports_kill: true,
            spawn_strategy: ProcessSpawnStrategy::Blocking,
        }
    }
}

/// Process launch strategy.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::ProcessSpawnStrategy;
///
/// let strategy = ProcessSpawnStrategy::Custom("supervisor_ipc".to_string());
/// assert!(matches!(strategy, ProcessSpawnStrategy::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProcessSpawnStrategy {
    /// Blocks the calling thread during process launch.
    Blocking,
    /// Launches the process on an async runtime.
    Async,
    /// Delegates process launch to an external process or service through a bridge.
    ExternalBridge,
    /// Implementation-specific process launch strategy name.
    Custom(String),
}
