#![cfg_attr(feature = "runtime_support", allow(dead_code))]

//! Shared metadata types for capability IDs, providers, and stage requirements.

use serde::{Deserialize, Serialize};
use std::{fmt, time::SystemTime};

use reml_runtime_core::stage::StageId;

/// Capability identifier.
pub type CapabilityId = String;

/// Kind of capability provider.
#[derive(Debug, Clone)]
pub enum CapabilityProvider {
    /// Capability provided by the Reml core implementation.
    Core,
    /// Capability provided by a plugin.
    Plugin {
        /// Plugin package name.
        package: String,
        /// Package version.
        version: Option<String>,
    },
    /// Capability provided by an external bridge.
    ExternalBridge {
        /// Bridge name.
        name: String,
        /// Bridge version.
        version: Option<String>,
    },
    /// Capability provided by an internal runtime component.
    RuntimeComponent {
        /// Component name.
        name: String,
    },
}

impl fmt::Display for CapabilityProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CapabilityProvider::Core => write!(f, "core"),
            CapabilityProvider::Plugin { package, version } => {
                write!(f, "plugin/{}", package)?;
                if let Some(version) = version {
                    write!(f, "@{}", version)?;
                }
                Ok(())
            }
            CapabilityProvider::ExternalBridge { name, version } => {
                write!(f, "bridge/{}", name)?;
                if let Some(version) = version {
                    write!(f, "@{}", version)?;
                }
                Ok(())
            }
            CapabilityProvider::RuntimeComponent { name } => write!(f, "runtime/{}", name),
        }
    }
}

/// Public capability metadata.
#[derive(Debug, Clone)]
pub struct CapabilityDescriptor {
    /// Capability ID.
    pub id: CapabilityId,
    /// Current stage.
    pub stage: StageId,
    /// Allowed effect scope.
    pub effect_scope: Vec<String>,
    /// Provider information.
    pub provider: CapabilityProvider,
    /// Path of the associated manifest.
    pub manifest_path: Option<String>,
    /// Time of the most recent validation.
    pub last_verified_at: Option<SystemTime>,
}

/// Public plugin metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct PluginCapabilityMetadata {
    /// Plugin package name.
    pub package: String,
    /// Plugin version.
    pub version: Option<String>,
    /// Bundle ID.
    pub bundle_id: Option<String>,
    /// Bundle version.
    pub bundle_version: Option<String>,
    /// Publicly exposed capability IDs.
    pub exposed_capabilities: Vec<String>,
}

impl PluginCapabilityMetadata {
    /// Constructs a plugin descriptor from its basic metadata.
    ///
    /// # Notes
    ///
    /// - The result takes ownership of `package` and `version`.
    /// - The result takes ownership of `exposed_capabilities`.
    /// - The result contains only value types, so reads through shared references are thread-safe.
    #[allow(dead_code)]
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
            exposed_capabilities,
        }
    }
}

impl Default for PluginCapabilityMetadata {
    fn default() -> Self {
        Self {
            package: "plugin".to_string(),
            version: None,
            bundle_id: None,
            bundle_version: None,
            exposed_capabilities: Vec::new(),
        }
    }
}

impl CapabilityDescriptor {
    /// Constructs a capability descriptor from its basic metadata.
    ///
    /// # Notes
    ///
    /// - The result takes ownership of `id` and `effect_scope`.
    /// - `manifest_path` and `last_verified_at` are initially unset.
    /// - The result contains only value types, so reads through shared references are thread-safe.
    pub fn new(
        id: impl Into<CapabilityId>,
        stage: StageId,
        effect_scope: Vec<String>,
        provider: CapabilityProvider,
    ) -> Self {
        Self {
            id: id.into(),
            stage,
            effect_scope,
            provider,
            manifest_path: None,
            last_verified_at: None,
        }
    }
}
