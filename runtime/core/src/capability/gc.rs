//! Handle and metadata for the garbage collector capability.
//!
//! Models garbage collection requirements, including strategy, compaction, and concurrency,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the garbage collector capability.
///
/// Holds a [`CapabilityDescriptor`] and [`GcCapabilityMetadata`]
/// to expose garbage collection requirements.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, GcCapability, GcCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "gc",
///     StageId::Stable,
///     ["memory.gc"],
///     CapabilityProvider::Core,
/// );
/// let capability = GcCapability::new(descriptor, GcCapabilityMetadata::default());
/// assert!(capability.metadata().supports_compaction);
/// ```
///
/// # Notes
///
/// - The [`GcCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct GcCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for garbage collection requirements.
    metadata: GcCapabilityMetadata,
}

impl GcCapability {
    /// Builds a [`GcCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, GcCapability, GcCapabilityMetadata,
    ///     GcStrategy,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "gc",
    ///     StageId::Stable,
    ///     ["memory.gc"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = GcCapability::new(
    ///     descriptor,
    ///     GcCapabilityMetadata {
    ///         strategy: GcStrategy::Generational,
    ///         supports_compaction: true,
    ///         concurrent: true,
    ///     },
    /// );
    /// assert!(capability.metadata().concurrent);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: GcCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`GcCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &GcCapabilityMetadata {
        &self.metadata
    }
}

/// Garbage collector implementation metadata.
///
/// Records the strategy and support for compaction and concurrent collection.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{GcCapabilityMetadata, GcStrategy};
///
/// let metadata = GcCapabilityMetadata {
///     strategy: GcStrategy::Immix,
///     supports_compaction: true,
///     concurrent: false,
/// };
/// assert!(matches!(metadata.strategy, GcStrategy::Immix));
/// ```
///
/// # Notes
///
/// - The [`GcCapabilityMetadata`] owns each field.
/// - A `Custom` string in `strategy` borrows from the enum value.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GcCapabilityMetadata {
    /// Garbage collection strategy in use.
    pub strategy: GcStrategy,
    /// Whether compaction is supported.
    pub supports_compaction: bool,
    /// Whether garbage collection runs concurrently.
    pub concurrent: bool,
}

impl Default for GcCapabilityMetadata {
    /// Returns standard defaults using a mark-and-sweep strategy.
    ///
    /// Enables compaction and disables concurrent collection by default.
    fn default() -> Self {
        Self {
            strategy: GcStrategy::MarkSweep,
            supports_compaction: true,
            concurrent: false,
        }
    }
}

/// Garbage collection strategy.
///
/// Serde uses a tagged representation with `kind` and `detail`.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::GcStrategy;
///
/// let strategy = GcStrategy::Custom("snapshot_at_the_beginning".to_string());
/// assert!(matches!(strategy, GcStrategy::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "kind", content = "detail")]
pub enum GcStrategy {
    /// Mark-and-sweep collection.
    MarkSweep,
    /// Generational collection.
    Generational,
    /// Reference counting.
    ReferenceCounting,
    /// Immix collection.
    Immix,
    /// Implementation-specific garbage collection strategy name.
    Custom(String),
}
