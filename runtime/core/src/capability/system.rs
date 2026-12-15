//! Handle and metadata for the system capability.
//!
//! Models the execution environment, including OS, architecture, and profile,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the system capability.
///
/// Holds a [`CapabilityDescriptor`] and [`SystemCapabilityMetadata`]
/// to expose environment information to registries and audit code.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, SystemCapability, SystemCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "platform.system",
///     StageId::Stable,
///     ["system.read"],
///     CapabilityProvider::Core,
/// );
/// let metadata = SystemCapabilityMetadata::default();
/// let capability = SystemCapability::new(descriptor, metadata);
/// assert_eq!(capability.descriptor().id, "platform.system");
/// ```
///
/// # Notes
///
/// - The [`SystemCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct SystemCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for the execution environment.
    metadata: SystemCapabilityMetadata,
}

impl SystemCapability {
    /// Builds a [`SystemCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, SystemCapability, SystemCapabilityMetadata,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "platform.system",
    ///     StageId::Stable,
    ///     ["system.read"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = SystemCapability::new(descriptor, SystemCapabilityMetadata::default());
    /// assert!(capability.metadata().os.is_none());
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: SystemCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`SystemCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &SystemCapabilityMetadata {
        &self.metadata
    }
}

/// Execution environment metadata.
///
/// Records the OS, architecture, and execution profile targeted by the system capability.
/// Each setting is optional.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::SystemCapabilityMetadata;
///
/// let metadata = SystemCapabilityMetadata {
///     os: Some("macos".to_string()),
///     arch: Some("aarch64".to_string()),
///     profile: Some("dev".to_string()),
/// };
/// assert_eq!(metadata.arch.as_deref(), Some("aarch64"));
/// ```
///
/// # Notes
///
/// - The [`SystemCapabilityMetadata`] owns each field.
/// - String references borrow from the `Option<String>` that stores them.
/// - Reads through shared references are thread-safe because the fields contain only optional strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SystemCapabilityMetadata {
    /// OS name, such as `linux`, `macos`, or `windows`.
    pub os: Option<String>,
    /// CPU architecture, such as `x86_64` or `aarch64`.
    pub arch: Option<String>,
    /// Execution profile name, such as `dev`, `ci`, or `production`.
    pub profile: Option<String>,
}

impl Default for SystemCapabilityMetadata {
    /// Returns [`SystemCapabilityMetadata`] with every field unset.
    fn default() -> Self {
        Self {
            os: None,
            arch: None,
            profile: None,
        }
    }
}
