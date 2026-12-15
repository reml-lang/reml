//! Handle and metadata for the native capability.
//!
//! Models the identity needed to use host-native implementations
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the native capability.
///
/// Holds a [`CapabilityDescriptor`] and [`NativeCapabilityMetadata`]
/// to expose implementation identity to runtime code that needs native integration.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, NativeCapability, NativeCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "native",
///     StageId::Stable,
///     ["native.bridge"],
///     CapabilityProvider::Core,
/// );
/// let capability = NativeCapability::new(descriptor, NativeCapabilityMetadata::default());
/// assert_eq!(capability.descriptor().id, "native");
/// ```
///
/// # Notes
///
/// - The [`NativeCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct NativeCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for native integration.
    metadata: NativeCapabilityMetadata,
}

impl NativeCapability {
    /// Builds a [`NativeCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, NativeCapability, NativeCapabilityMetadata,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "native",
    ///     StageId::Stable,
    ///     ["native.bridge"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = NativeCapability::new(descriptor, NativeCapabilityMetadata {});
    /// assert_eq!(capability.metadata(), &NativeCapabilityMetadata {});
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: NativeCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`NativeCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &NativeCapabilityMetadata {
        &self.metadata
    }
}

/// Auxiliary metadata for the native capability.
///
/// Reserved for future attributes. This type currently has no fields.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::NativeCapabilityMetadata;
///
/// let metadata = NativeCapabilityMetadata::default();
/// assert_eq!(metadata, NativeCapabilityMetadata {});
/// ```
///
/// # Notes
///
/// - Moving this value adds no cost because it stores no data.
/// - The returned reference has the lifetime of its source.
/// - The value is immutable and has no shared state, so reads through shared references are thread-safe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
pub struct NativeCapabilityMetadata {}
