//! Handle and metadata for the plugin capability.
//!
//! Models exposed plugin information, including package, version, and public capabilities,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Safety class of a plugin capability.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum PluginCapabilityClass {
    /// Safe class.
    #[default]
    Safe,
    /// Privileged class.
    Privileged,
    /// Dangerous class.
    Unsafe,
}

impl PluginCapabilityClass {
    /// Resolves the capability class from a profile string.
    pub fn from_profile_label(label: &str) -> Option<Self> {
        let normalized = label.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "safe" => Some(Self::Safe),
            "privileged" => Some(Self::Privileged),
            "unsafe" => Some(Self::Unsafe),
            _ => None,
        }
    }

    /// Returns the class name as a string.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Safe => "safe",
            Self::Privileged => "privileged",
            Self::Unsafe => "unsafe",
        }
    }
}

/// Reference handle for the plugin capability.
///
/// Holds a [`CapabilityDescriptor`] and [`PluginCapabilityMetadata`]
/// to expose installed plugin details.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, PluginCapability, PluginCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "plugin.example.capability",
///     StageId::Beta,
///     ["io.read"],
///     CapabilityProvider::Plugin {
///         package: "plugin.example".to_string(),
///         version: Some("1.0.0".to_string()),
///     },
/// );
/// let metadata = PluginCapabilityMetadata::new(
///     "plugin.example",
///     Some("1.0.0"),
///     vec!["plugin.example.capability".to_string()],
/// );
/// let capability = PluginCapability::new(descriptor, metadata);
/// assert_eq!(capability.metadata().package, "plugin.example");
/// ```
///
/// # Notes
///
/// - The [`PluginCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct PluginCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata publicly exposed by the plugin.
    metadata: PluginCapabilityMetadata,
}

impl PluginCapability {
    /// Builds a [`PluginCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, PluginCapability, PluginCapabilityMetadata,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "plugin.example.capability",
    ///     StageId::Beta,
    ///     ["io.read"],
    ///     CapabilityProvider::Plugin {
    ///         package: "plugin.example".to_string(),
    ///         version: Some("1.0.0".to_string()),
    ///     },
    /// );
    /// let capability = PluginCapability::new(
    ///     descriptor,
    ///     PluginCapabilityMetadata::new(
    ///         "plugin.example",
    ///         Some("1.0.0"),
    ///         vec!["plugin.example.capability".to_string()],
    ///     ),
    /// );
    /// assert_eq!(capability.metadata().exposed_capabilities.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: PluginCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`PluginCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &PluginCapabilityMetadata {
        &self.metadata
    }
}

/// Metadata holding public plugin information.
///
/// Records the package name, version, bundle identifier, and exposed capabilities.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::PluginCapabilityMetadata;
///
/// let metadata = PluginCapabilityMetadata::new(
///     "plugin.example",
///     Some("1.0.0"),
///     vec![
///         "plugin.example.io".to_string(),
///         "plugin.example.metrics".to_string(),
///     ],
/// );
/// assert_eq!(metadata.exposed_capabilities.len(), 2);
/// ```
///
/// # Notes
///
/// - The [`PluginCapabilityMetadata`] owns the strings and the list of exposed capabilities.
/// - Field references borrow from their `String`, `Option<String>`, or `Vec<String>`.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PluginCapabilityMetadata {
    /// Plugin package name.
    pub package: String,
    /// Plugin version string.
    pub version: Option<String>,
    /// Distribution bundle identifier.
    pub bundle_id: Option<String>,
    /// Distribution bundle version string.
    pub bundle_version: Option<String>,
    /// Safety class of the capability.
    pub capability_class: PluginCapabilityClass,
    /// Capability IDs exposed by the plugin.
    pub exposed_capabilities: Vec<String>,
}

impl PluginCapabilityMetadata {
    /// Builds [`PluginCapabilityMetadata`] from the required fields.
    ///
    /// Initializes `bundle_id` and `bundle_version` to `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::PluginCapabilityMetadata;
    ///
    /// let metadata = PluginCapabilityMetadata::new(
    ///     "plugin.example",
    ///     Some("1.2.3"),
    ///     vec!["plugin.example.capability".to_string()],
    /// );
    /// assert!(metadata.bundle_id.is_none());
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `package`, `version`, and `exposed_capabilities`.
    /// - Receives `package` and `version` as `Into<String>` values and converts them to `String`.
    /// - The result retains no borrows from the inputs, so callers can reuse values they passed by reference.
    pub fn new(
        package: impl Into<String>,
        version: Option<impl Into<String>>,
        exposed_capabilities: Vec<String>,
    ) -> Self {
        Self {
            package: package.into(),
            version: version.map(Into::into),
            bundle_id: None,
            bundle_version: None,
            capability_class: PluginCapabilityClass::Safe,
            exposed_capabilities,
        }
    }

    /// Overrides the capability safety class.
    pub fn with_capability_class(mut self, class: PluginCapabilityClass) -> Self {
        self.capability_class = class;
        self
    }
}

impl Default for PluginCapabilityMetadata {
    /// Returns minimal defaults for local validation.
    ///
    /// Default package name is `"plugin"`, with optional fields unset and no exposed capabilities.
    fn default() -> Self {
        Self {
            package: "plugin".to_string(),
            version: None,
            bundle_id: None,
            bundle_version: None,
            capability_class: PluginCapabilityClass::Safe,
            exposed_capabilities: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PluginCapabilityClass, PluginCapabilityMetadata};

    #[test]
    fn metadata_defaults_to_safe_class() {
        let metadata = PluginCapabilityMetadata::default();
        assert_eq!(metadata.capability_class, PluginCapabilityClass::Safe);
    }

    #[test]
    fn metadata_can_store_capability_class() {
        let metadata = PluginCapabilityMetadata::new(
            "plugin.example",
            Some("1.0.0"),
            vec!["plugin.example.capability".to_string()],
        )
        .with_capability_class(PluginCapabilityClass::Privileged);
        assert_eq!(metadata.capability_class, PluginCapabilityClass::Privileged);
    }

    #[test]
    fn class_profile_label_parses_case_insensitive() {
        assert_eq!(
            PluginCapabilityClass::from_profile_label("SAFE"),
            Some(PluginCapabilityClass::Safe)
        );
        assert_eq!(
            PluginCapabilityClass::from_profile_label(" privileged "),
            Some(PluginCapabilityClass::Privileged)
        );
        assert_eq!(
            PluginCapabilityClass::from_profile_label("unsafe"),
            Some(PluginCapabilityClass::Unsafe)
        );
        assert_eq!(PluginCapabilityClass::from_profile_label("invalid"), None);
    }
}
