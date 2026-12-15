//! Handle and metadata for the audit capability.
//!
//! Models audit output requirements, including transport, schema version, and history persistence,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the audit capability.
///
/// Holds a [`CapabilityDescriptor`] and [`AuditCapabilityMetadata`]
/// to expose audit log output settings.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     AuditCapability, AuditCapabilityMetadata, CapabilityDescriptor, CapabilityProvider,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "audit",
///     StageId::Stable,
///     ["audit.emit"],
///     CapabilityProvider::Core,
/// );
/// let capability = AuditCapability::new(descriptor, AuditCapabilityMetadata::default());
/// assert!(capability.metadata().persists_history);
/// ```
///
/// # Notes
///
/// - The [`AuditCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct AuditCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for audit output settings.
    metadata: AuditCapabilityMetadata,
}

impl AuditCapability {
    /// Builds a [`AuditCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     AuditCapability, AuditCapabilityMetadata, AuditTransport, CapabilityDescriptor,
    ///     CapabilityProvider,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "audit",
    ///     StageId::Stable,
    ///     ["audit.emit"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = AuditCapability::new(
    ///     descriptor,
    ///     AuditCapabilityMetadata {
    ///         transport: AuditTransport::Stdout,
    ///         schema_version: "3.0.0-alpha".to_string(),
    ///         persists_history: false,
    ///     },
    /// );
    /// assert!(!capability.metadata().persists_history);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: AuditCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`AuditCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &AuditCapabilityMetadata {
        &self.metadata
    }
}

/// Audit output metadata.
///
/// Records the transport, audit schema version, and whether to persist history.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{AuditCapabilityMetadata, AuditTransport};
///
/// let metadata = AuditCapabilityMetadata {
///     transport: AuditTransport::JsonLines,
///     schema_version: "3.0.0-alpha".to_string(),
///     persists_history: true,
/// };
/// assert_eq!(metadata.schema_version, "3.0.0-alpha");
/// ```
///
/// # Notes
///
/// - The [`AuditCapabilityMetadata`] owns each field.
/// - String references borrow from the underlying `String`.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditCapabilityMetadata {
    /// Audit log transport.
    pub transport: AuditTransport,
    /// Audit schema version.
    pub schema_version: String,
    /// Whether to persist audit history.
    pub persists_history: bool,
}

impl Default for AuditCapabilityMetadata {
    /// Returns standard defaults using JSON Lines transport.
    ///
    /// Defaults to schema `3.0.0-alpha` with history persistence enabled.
    fn default() -> Self {
        Self {
            transport: AuditTransport::JsonLines,
            schema_version: "3.0.0-alpha".to_string(),
            persists_history: true,
        }
    }
}

/// Audit transport kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::AuditTransport;
///
/// let transport = AuditTransport::ExternalBridge;
/// assert!(matches!(transport, AuditTransport::ExternalBridge));
/// ```
///
/// # Notes
///
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AuditTransport {
    /// Sends audit records as JSON Lines.
    JsonLines,
    /// Sends audit records to standard output.
    Stdout,
    /// Sends audit records to a file.
    File,
    /// Sends audit records through an external bridge.
    ExternalBridge,
}
