//! Handle and metadata for the security capability.
//!
//! Models the applicable security policy
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Sandbox profile applied to a plugin.
///
/// `Strict` is for production, `Balanced` is for ordinary operations,
/// and `Permissive` relaxes constraints for development.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PluginSandboxProfile {
    /// Strict production profile.
    Strict,
    /// Balanced profile for ordinary operations.
    Balanced,
    /// Permissive profile for development.
    Permissive,
}

impl PluginSandboxProfile {
    /// Returns the profile's rank by strictness.
    ///
    /// Higher ranks mean fewer restrictions.
    pub fn strictness_rank(self) -> u8 {
        match self {
            PluginSandboxProfile::Strict => 0,
            PluginSandboxProfile::Balanced => 1,
            PluginSandboxProfile::Permissive => 2,
        }
    }

    /// Returns the string representation.
    pub fn as_str(self) -> &'static str {
        match self {
            PluginSandboxProfile::Strict => "strict",
            PluginSandboxProfile::Balanced => "balanced",
            PluginSandboxProfile::Permissive => "permissive",
        }
    }
}

/// Reference handle for the security capability.
///
/// Holds a [`CapabilityDescriptor`] and [`SecurityCapabilityMetadata`]
/// to expose runtime security policy requirements.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, SecurityCapability, SecurityCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "security",
///     StageId::Stable,
///     ["security.enforce"],
///     CapabilityProvider::Core,
/// );
/// let capability = SecurityCapability::new(descriptor, SecurityCapabilityMetadata::default());
/// assert!(capability.metadata().enforces_path_sandbox);
/// ```
///
/// # Notes
///
/// - The [`SecurityCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct SecurityCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for security requirements.
    metadata: SecurityCapabilityMetadata,
}

impl SecurityCapability {
    /// Builds a [`SecurityCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, SecurityCapability, SecurityCapabilityMetadata,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "security",
    ///     StageId::Stable,
    ///     ["security.enforce"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = SecurityCapability::new(descriptor, SecurityCapabilityMetadata::default());
    /// assert!(capability.metadata().tracks_manifest);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: SecurityCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`SecurityCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &SecurityCapabilityMetadata {
        &self.metadata
    }
}

/// Metadata for applying security policies.
///
/// Records the applied policies, path sandbox enforcement, and manifest tracking.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{SecurityCapabilityMetadata, SecurityPolicyKind};
///
/// let metadata = SecurityCapabilityMetadata {
///     policies: vec![SecurityPolicyKind::FsSandbox, SecurityPolicyKind::ManifestContract],
///     enforces_path_sandbox: true,
///     tracks_manifest: true,
/// };
/// assert_eq!(metadata.policies.len(), 2);
/// ```
///
/// # Notes
///
/// - This value owns each element stored in `policies`.
/// - Element references borrow from the `Vec<SecurityPolicyKind>`.
/// - The immutable policy and Boolean fields can be read across threads through shared references.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SecurityCapabilityMetadata {
    /// Security policies to apply.
    pub policies: Vec<SecurityPolicyKind>,
    /// Whether the path sandbox is enforced.
    pub enforces_path_sandbox: bool,
    /// Whether manifest tracking is enabled.
    pub tracks_manifest: bool,
}

impl Default for SecurityCapabilityMetadata {
    /// Returns defaults reflecting standard security requirements.
    ///
    /// Applies [`SecurityPolicyKind::FsSandbox`] and enables path sandbox enforcement
    /// and manifest tracking by default.
    fn default() -> Self {
        Self {
            policies: vec![SecurityPolicyKind::FsSandbox],
            enforces_path_sandbox: true,
            tracks_manifest: true,
        }
    }
}

/// Security policy kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::SecurityPolicyKind;
///
/// let policy = SecurityPolicyKind::Custom("tenant_guard".to_string());
/// assert!(matches!(policy, SecurityPolicyKind::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SecurityPolicyKind {
    /// Restricts filesystem operations.
    FsSandbox,
    /// Allows use of approved capabilities only.
    CapabilityWhitelist,
    /// Checks consistency against the manifest contract.
    ManifestContract,
    /// Implementation-specific custom policy name.
    Custom(String),
}

#[cfg(test)]
mod tests {
    use super::PluginSandboxProfile;

    #[test]
    fn sandbox_profile_has_stable_strictness_order() {
        assert!(
            PluginSandboxProfile::Strict.strictness_rank()
                < PluginSandboxProfile::Balanced.strictness_rank()
        );
        assert!(
            PluginSandboxProfile::Balanced.strictness_rank()
                < PluginSandboxProfile::Permissive.strictness_rank()
        );
    }
}
