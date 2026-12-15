//! Handle and metadata for the collection capability.
//!
//! Models effect tracking for interior-mutable collections such as `Ref` and `Cell`
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the collection capability.
///
/// Holds a [`CapabilityDescriptor`] and [`CollectionsCapabilityMetadata`]
/// to expose tracking requirements for `std.collections` operations.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, CollectionsCapability,
///     CollectionsCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "collections",
///     StageId::Stable,
///     ["collections.mut", "collections.rc"],
///     CapabilityProvider::Core,
/// );
/// let capability =
///     CollectionsCapability::new(descriptor, CollectionsCapabilityMetadata::default());
/// assert!(capability.metadata().tracks_mutation);
/// ```
///
/// # Notes
///
/// - The [`CollectionsCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct CollectionsCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for collection tracking requirements.
    metadata: CollectionsCapabilityMetadata,
}

impl CollectionsCapability {
    /// Builds a [`CollectionsCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, CollectionsCapability,
    ///     CollectionsCapabilityMetadata,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "collections",
    ///     StageId::Stable,
    ///     ["collections.mut"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = CollectionsCapability::new(
    ///     descriptor,
    ///     CollectionsCapabilityMetadata {
    ///         collector_effects: vec!["collector.effect.mutation".to_string()],
    ///         tracks_mutation: true,
    ///         tracks_reference_count: false,
    ///     },
    /// );
    /// assert_eq!(capability.metadata().collector_effects.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: CollectionsCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`CollectionsCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &CollectionsCapabilityMetadata {
        &self.metadata
    }
}

/// Metadata for collections that support interior mutability.
///
/// Records audited effect labels and whether mutation and reference counting are tracked.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::CollectionsCapabilityMetadata;
///
/// let metadata = CollectionsCapabilityMetadata {
///     collector_effects: vec![
///         "collector.effect.mutation".to_string(),
///         "collector.effect.rc".to_string(),
///     ],
///     tracks_mutation: true,
///     tracks_reference_count: true,
/// };
/// assert_eq!(metadata.collector_effects.len(), 2);
/// ```
///
/// # Notes
///
/// - The [`CollectionsCapabilityMetadata`] owns each field.
/// - Element references in `collector_effects` borrow from the `Vec<String>`.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CollectionsCapabilityMetadata {
    /// Effect labels audited under `collector.effect.*`.
    pub collector_effects: Vec<String>,
    /// Whether interior mutability (`effect {mut}`) is tracked.
    pub tracks_mutation: bool,
    /// Whether reference counting (`effect {rc}`) is tracked.
    pub tracks_reference_count: bool,
}

impl Default for CollectionsCapabilityMetadata {
    /// Returns standard defaults with tracking enabled.
    ///
    /// Defaults to an empty set of effect labels with mutation and reference-count tracking enabled.
    fn default() -> Self {
        Self {
            collector_effects: vec![],
            tracks_mutation: true,
            tracks_reference_count: true,
        }
    }
}
