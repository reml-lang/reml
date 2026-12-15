//! Handle and metadata for the I/O capability.
//!
//! Models I/O requirements, including adapter kind, operation kind, and async support,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the I/O capability.
///
/// Holds a [`CapabilityDescriptor`] and [`IoCapabilityMetadata`]
/// to expose the I/O features allowed at runtime.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, IoCapability, IoCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "io",
///     StageId::Stable,
///     ["io.read", "io.write"],
///     CapabilityProvider::Core,
/// );
/// let capability = IoCapability::new(descriptor, IoCapabilityMetadata::default());
/// assert!(!capability.metadata().operations.is_empty());
/// ```
///
/// # Notes
///
/// - The [`IoCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct IoCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for I/O requirements.
    metadata: IoCapabilityMetadata,
}

impl IoCapability {
    /// Builds a [`IoCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, IoAdapterKind, IoCapability,
    ///     IoCapabilityMetadata, IoOperationKind,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "io",
    ///     StageId::Stable,
    ///     ["io.read"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = IoCapability::new(
    ///     descriptor,
    ///     IoCapabilityMetadata {
    ///         adapters: vec![IoAdapterKind::FileSystem],
    ///         operations: vec![IoOperationKind::Read, IoOperationKind::Metadata],
    ///         supports_async: true,
    ///     },
    /// );
    /// assert!(capability.metadata().supports_async);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: IoCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`IoCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &IoCapabilityMetadata {
        &self.metadata
    }
}

/// I/O capability metadata.
///
/// Records available adapters, allowed operations, and async I/O support.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{IoAdapterKind, IoCapabilityMetadata, IoOperationKind};
///
/// let metadata = IoCapabilityMetadata {
///     adapters: vec![IoAdapterKind::Network, IoAdapterKind::PathSecurity],
///     operations: vec![IoOperationKind::Read, IoOperationKind::Metadata],
///     supports_async: true,
/// };
/// assert_eq!(metadata.adapters.len(), 2);
/// ```
///
/// # Notes
///
/// - The [`IoCapabilityMetadata`] owns each field.
/// - `Custom` strings in `adapters` and `operations` borrow from their enum values.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IoCapabilityMetadata {
    /// Available I/O adapter types.
    pub adapters: Vec<IoAdapterKind>,
    /// Allowed I/O operations.
    pub operations: Vec<IoOperationKind>,
    /// Whether async I/O is available.
    pub supports_async: bool,
}

impl Default for IoCapabilityMetadata {
    /// Returns standard defaults that allow filesystem reads and writes.
    ///
    /// Defaults to synchronous I/O with async I/O disabled.
    fn default() -> Self {
        Self {
            adapters: vec![IoAdapterKind::FileSystem],
            operations: vec![IoOperationKind::Read, IoOperationKind::Write],
            supports_async: false,
        }
    }
}

/// I/O adapter kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::IoAdapterKind;
///
/// let adapter = IoAdapterKind::Custom("ipc_bridge".to_string());
/// assert!(matches!(adapter, IoAdapterKind::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IoAdapterKind {
    /// Local filesystem adapter.
    FileSystem,
    /// File and directory watcher.
    Watcher,
    /// Adapter for validating path restrictions.
    PathSecurity,
    /// Network I/O adapter.
    Network,
    /// Implementation-specific adapter name.
    Custom(String),
}

/// I/O operation kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::IoOperationKind;
///
/// let operation = IoOperationKind::Custom("truncate".to_string());
/// assert!(matches!(operation, IoOperationKind::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IoOperationKind {
    /// Read operation.
    Read,
    /// Write operation.
    Write,
    /// Metadata lookup.
    Metadata,
    /// Symbolic link operation.
    Symlink,
    /// Watch operation.
    Watcher,
    /// Implementation-specific operation name.
    Custom(String),
}
