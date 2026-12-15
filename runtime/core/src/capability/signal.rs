//! Handle and metadata for the signal capability.
//!
//! Models requirements for monitoring process signals
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the signal capability.
///
/// Holds a [`CapabilityDescriptor`] and [`SignalCapabilityMetadata`]
/// to expose runtime signal handling requirements.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, SignalCapability, SignalCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "signal",
///     StageId::Stable,
///     ["signal.watch"],
///     CapabilityProvider::Core,
/// );
/// let metadata = SignalCapabilityMetadata::default();
/// let capability = SignalCapability::new(descriptor, metadata);
/// assert!(capability.metadata().supports_subscribe);
/// ```
///
/// # Notes
///
/// - The [`SignalCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct SignalCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for signal handling requirements.
    metadata: SignalCapabilityMetadata,
}

impl SignalCapability {
    /// Builds a [`SignalCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, SignalCapability, SignalCapabilityMetadata,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "signal",
    ///     StageId::Stable,
    ///     ["signal.watch"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = SignalCapability::new(descriptor, SignalCapabilityMetadata::default());
    /// assert!(capability.metadata().handled_signals.is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: SignalCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`SignalCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &SignalCapabilityMetadata {
        &self.metadata
    }
}

/// Signal handling metadata.
///
/// Records monitored signals, subscription API availability, and whether native support is required.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::SignalCapabilityMetadata;
///
/// let metadata = SignalCapabilityMetadata {
///     handled_signals: vec!["SIGINT".to_string(), "SIGTERM".to_string()],
///     supports_subscribe: true,
///     requires_native_support: true,
/// };
/// assert_eq!(metadata.handled_signals.len(), 2);
/// ```
///
/// # Notes
///
/// - This value owns the strings in `handled_signals`.
/// - String references borrow from the `Vec<String>`.
/// - The strings and Boolean flags are thread-safe to read through shared references.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SignalCapabilityMetadata {
    /// Signal names handled by the runtime, such as `SIGINT` and `SIGTERM`.
    pub handled_signals: Vec<String>,
    /// Whether the subscription API is available.
    pub supports_subscribe: bool,
    /// Whether signal integration requires native support.
    pub requires_native_support: bool,
}

impl Default for SignalCapabilityMetadata {
    /// Returns defaults for ordinary signal handling.
    ///
    /// Starts with an empty monitored signal list, the subscription API available, and native support required.
    fn default() -> Self {
        Self {
            handled_signals: Vec::new(),
            supports_subscribe: true,
            requires_native_support: true,
        }
    }
}
