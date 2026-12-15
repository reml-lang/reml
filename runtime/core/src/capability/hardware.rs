//! Handle and metadata for the hardware capability.
//!
//! Models hardware requirements, including accelerator kind and SIMD and GPU support,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the hardware capability.
///
/// Holds a [`CapabilityDescriptor`] and [`HardwareCapabilityMetadata`]
/// to expose the hardware features available to the runtime.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, HardwareCapability, HardwareCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "hardware",
///     StageId::Stable,
///     ["hardware.accelerate"],
///     CapabilityProvider::Core,
/// );
/// let capability = HardwareCapability::new(descriptor, HardwareCapabilityMetadata::default());
/// assert!(!capability.metadata().supports_gpu);
/// ```
///
/// # Notes
///
/// - The [`HardwareCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct HardwareCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for hardware requirements.
    metadata: HardwareCapabilityMetadata,
}

impl HardwareCapability {
    /// Builds a [`HardwareCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, HardwareAcceleratorKind, HardwareCapability,
    ///     HardwareCapabilityMetadata,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "hardware",
    ///     StageId::Stable,
    ///     ["hardware.accelerate"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = HardwareCapability::new(
    ///     descriptor,
    ///     HardwareCapabilityMetadata {
    ///         accelerators: vec![HardwareAcceleratorKind::Gpu],
    ///         supports_simd: true,
    ///         supports_gpu: true,
    ///     },
    /// );
    /// assert_eq!(capability.metadata().accelerators.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: HardwareCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`HardwareCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &HardwareCapabilityMetadata {
        &self.metadata
    }
}

/// Hardware support metadata.
///
/// Records available accelerator types and support for SIMD and GPU.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{HardwareAcceleratorKind, HardwareCapabilityMetadata};
///
/// let metadata = HardwareCapabilityMetadata {
///     accelerators: vec![HardwareAcceleratorKind::Tpu],
///     supports_simd: true,
///     supports_gpu: false,
/// };
/// assert!(metadata.supports_simd);
/// ```
///
/// # Notes
///
/// - The [`HardwareCapabilityMetadata`] owns each field.
/// - A `Custom` string in `accelerators` borrows from its enum value.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HardwareCapabilityMetadata {
    /// Accelerator types in use.
    pub accelerators: Vec<HardwareAcceleratorKind>,
    /// Whether SIMD is available.
    pub supports_simd: bool,
    /// Whether GPU support is available.
    pub supports_gpu: bool,
}

impl Default for HardwareCapabilityMetadata {
    /// Returns minimal defaults with no accelerators configured.
    ///
    /// Disables SIMD and GPU support by default.
    fn default() -> Self {
        Self {
            accelerators: Vec::new(),
            supports_simd: false,
            supports_gpu: false,
        }
    }
}

/// Hardware accelerator kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::HardwareAcceleratorKind;
///
/// let accelerator = HardwareAcceleratorKind::Custom("npu".to_string());
/// assert!(matches!(accelerator, HardwareAcceleratorKind::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HardwareAcceleratorKind {
    /// GPU acceleration.
    Gpu,
    /// TPU acceleration.
    Tpu,
    /// Cryptographic acceleration.
    Cryptography,
    /// Implementation-specific accelerator name.
    Custom(String),
}
