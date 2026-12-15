//! Handle and metadata for the memory capability.
//!
//! Models memory management requirements, including allocation limits, guard pages, and the memory model,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the memory capability.
///
/// Holds a [`CapabilityDescriptor`] and [`MemoryCapabilityMetadata`]
/// to expose runtime memory constraints and management policies.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, MemoryCapability, MemoryCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "memory",
///     StageId::Stable,
///     ["memory.allocate"],
///     CapabilityProvider::Core,
/// );
/// let capability = MemoryCapability::new(descriptor, MemoryCapabilityMetadata::default());
/// assert!(capability.metadata().supports_guard_pages);
/// ```
///
/// # Notes
///
/// - The [`MemoryCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct MemoryCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for memory management.
    metadata: MemoryCapabilityMetadata,
}

impl MemoryCapability {
    /// Builds a [`MemoryCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, MemoryCapability, MemoryCapabilityMetadata,
    ///     MemoryModel,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "memory",
    ///     StageId::Stable,
    ///     ["memory.allocate"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = MemoryCapability::new(
    ///     descriptor,
    ///     MemoryCapabilityMetadata {
    ///         model: MemoryModel::Arena,
    ///         max_allocation_bytes: Some(8 * 1024 * 1024),
    ///         supports_guard_pages: false,
    ///     },
    /// );
    /// assert_eq!(capability.metadata().max_allocation_bytes, Some(8 * 1024 * 1024));
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: MemoryCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`MemoryCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &MemoryCapabilityMetadata {
        &self.metadata
    }
}

/// Memory management metadata.
///
/// Records the memory model, allocation limit, and guard page support.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{MemoryCapabilityMetadata, MemoryModel};
///
/// let metadata = MemoryCapabilityMetadata {
///     model: MemoryModel::Region,
///     max_allocation_bytes: Some(64 * 1024 * 1024),
///     supports_guard_pages: true,
/// };
/// assert!(matches!(metadata.model, MemoryModel::Region));
/// ```
///
/// # Notes
///
/// - The [`MemoryCapabilityMetadata`] owns each field.
/// - A `Custom` string in `model` borrows from the enum value.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MemoryCapabilityMetadata {
    /// Memory model in use.
    pub model: MemoryModel,
    /// Maximum allocation in bytes.
    ///
    /// `None` leaves the allocation limit unspecified.
    pub max_allocation_bytes: Option<u64>,
    /// Whether guard pages are supported.
    pub supports_guard_pages: bool,
}

impl Default for MemoryCapabilityMetadata {
    /// Returns standard defaults using virtual memory.
    ///
    /// Enables guard pages and leaves the allocation limit unspecified by default.
    fn default() -> Self {
        Self {
            model: MemoryModel::VirtualMemory,
            max_allocation_bytes: None,
            supports_guard_pages: true,
        }
    }
}

/// Memory model kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::MemoryModel;
///
/// let model = MemoryModel::Custom("slab_allocator".to_string());
/// assert!(matches!(model, MemoryModel::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MemoryModel {
    /// Model based on the operating system's virtual memory facilities.
    VirtualMemory,
    /// Arena model that uses preallocated memory.
    Arena,
    /// Region model that manages lifetimes per region.
    Region,
    /// Implementation-specific memory model name.
    Custom(String),
}
