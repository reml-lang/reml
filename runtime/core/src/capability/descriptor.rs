//! Common types for capability descriptors and their metadata.
//!
//! Identifiers, providers, and security attributes shared by registry registration,
//! contract validation, and audit output.

use std::{collections::BTreeSet, path::PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::stage::StageId;

/// Identifier for a capability.
pub type CapabilityId = String;

/// Effect tag required or provided by a capability.
pub type EffectTag = String;

/// Public capability descriptor.
///
/// Holds a unique ID, a stage, an effect scope, and provider and verification metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{CapabilityDescriptor, CapabilityProvider};
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "io",
///     StageId::Stable,
///     ["io.read", "io.write"],
///     CapabilityProvider::Core,
/// );
/// assert_eq!(descriptor.id, "io");
/// ```
///
/// # Notes
///
/// - The [`CapabilityDescriptor`] owns `id`, `effect_scope`, and the metadata.
/// - References returned by accessors borrow from `self`.
/// - Reads through shared references require no additional synchronization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CapabilityDescriptor {
    /// Unique capability identifier.
    pub id: CapabilityId,
    /// Stage provided by the capability.
    pub stage: StageId,
    /// Exposed effect scope.
    pub effect_scope: BTreeSet<EffectTag>,
    /// Metadata containing provider, verification, and security details.
    #[serde(flatten)]
    metadata: CapabilityMetadata,
}

impl CapabilityDescriptor {
    /// Creates a new [`CapabilityDescriptor`].
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{CapabilityDescriptor, CapabilityProvider};
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "plugin.sample.io",
    ///     StageId::Beta,
    ///     ["io.read"],
    ///     CapabilityProvider::Plugin {
    ///         package: "plugin.sample".to_string(),
    ///         version: Some("1.0.0".to_string()),
    ///     },
    /// );
    /// assert!(descriptor.effect_scope().contains("io.read"));
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `id`, `effect_scope`, and `provider`.
    /// - The `effect_scope` is normalized to a `BTreeSet`, which merges duplicate tags.
    /// - The returned value is independent of borrows from the arguments.
    pub fn new(
        id: impl Into<String>,
        stage: StageId,
        effect_scope: impl IntoIterator<Item = impl Into<String>>,
        provider: CapabilityProvider,
    ) -> Self {
        Self {
            id: id.into(),
            stage,
            effect_scope: effect_scope.into_iter().map(Into::into).collect(),
            metadata: CapabilityMetadata::new(provider),
        }
    }

    /// Returns a [`CapabilityDescriptor`] with the manifest path set.
    ///
    /// # Notes
    ///
    /// - Consumes `self` and returns the new value.
    /// - The returned value owns the input `path` as a `PathBuf`.
    /// - This API supports builder-style chaining.
    pub fn with_manifest_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.metadata.manifest_path = Some(path.into());
        self
    }

    /// Returns a [`CapabilityDescriptor`] with the last verification time set.
    ///
    /// # Notes
    ///
    /// - Consumes `self` and returns the new value.
    /// - Stores the `timestamp` as a `Copy` value.
    /// - This API supports builder-style chaining.
    pub fn with_last_verified_at(mut self, timestamp: CapabilityTimestamp) -> Self {
        self.metadata.last_verified_at = Some(timestamp);
        self
    }

    /// Returns the stage by value.
    pub fn stage(&self) -> StageId {
        self.stage
    }

    /// Borrows the effect scope.
    pub fn effect_scope(&self) -> &BTreeSet<EffectTag> {
        &self.effect_scope
    }

    /// Borrows the metadata.
    pub fn metadata(&self) -> &CapabilityMetadata {
        &self.metadata
    }

    /// Mutably borrows the metadata.
    pub fn metadata_mut(&mut self) -> &mut CapabilityMetadata {
        &mut self.metadata
    }
}

/// The entity providing the capability.
///
/// Serde serializes this with a `kind` tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CapabilityProvider {
    /// Built into the runtime.
    Core,
    /// Provided by a plugin.
    Plugin {
        /// Plugin package name.
        package: String,
        /// Plugin version.
        version: Option<String>,
    },
    /// Provided through an external bridge.
    ExternalBridge {
        /// Bridge implementation name.
        name: String,
        /// Bridge implementation version.
        version: Option<String>,
    },
    /// Provided by an internal runtime component.
    RuntimeComponent {
        /// Component name.
        name: String,
    },
}

/// Lightweight timestamp representation used by descriptors.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::CapabilityTimestamp;
///
/// let ts = CapabilityTimestamp::new(1_700_000_000, 123_000_000);
/// assert_eq!(ts.nanos, 123_000_000);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CapabilityTimestamp {
    /// Unix seconds.
    pub seconds: i64,
    /// Additional nanoseconds.
    pub nanos: i32,
}

impl CapabilityTimestamp {
    /// Creates a [`CapabilityTimestamp`] from seconds and nanoseconds.
    pub const fn new(seconds: i64, nanos: i32) -> Self {
        Self { seconds, nanos }
    }
}

/// Public metadata associated with a [`CapabilityDescriptor`].
///
/// Includes the provider, manifest location, verification time, and security attributes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CapabilityMetadata {
    /// Provider identity.
    pub provider: CapabilityProvider,
    /// Manifest path.
    pub manifest_path: Option<PathBuf>,
    /// Last verification time.
    pub last_verified_at: Option<CapabilityTimestamp>,
    /// Security metadata.
    pub security: CapabilitySecurityMetadata,
}

impl CapabilityMetadata {
    /// Creates [`CapabilityMetadata`] for the specified provider.
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `provider`.
    /// - The `manifest_path` and `last_verified_at` start as `None`.
    /// - The `security` field uses [`CapabilitySecurityMetadata::default`].
    pub fn new(provider: CapabilityProvider) -> Self {
        Self {
            provider,
            manifest_path: None,
            last_verified_at: None,
            security: CapabilitySecurityMetadata::default(),
        }
    }
}

/// Security and audit attributes of a capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CapabilitySecurityMetadata {
    /// Whether auditing is required.
    pub audit_required: bool,
    /// Required isolation level.
    pub isolation_level: CapabilityIsolationLevel,
    /// Required permissions.
    pub permissions: Vec<CapabilityPermission>,
    /// Sandbox profile to apply.
    pub sandbox_profile: Option<CapabilitySandboxProfile>,
    /// Signature information.
    pub signature: Option<CapabilitySecuritySignature>,
    /// Auxiliary policy name.
    pub policy: Option<String>,
}

impl Default for CapabilitySecurityMetadata {
    /// Returns the minimal security configuration without restrictions.
    fn default() -> Self {
        Self {
            audit_required: false,
            isolation_level: CapabilityIsolationLevel::None,
            permissions: Vec::new(),
            sandbox_profile: None,
            signature: None,
            policy: None,
        }
    }
}

/// Isolation level required by a capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityIsolationLevel {
    /// No isolation.
    None,
    /// Sandbox isolation.
    Sandboxed,
    /// Full isolation.
    FullIsolation,
}

/// Permission required by a capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CapabilityPermission {
    /// Permission to read configuration.
    ReadConfig,
    /// Permission to write configuration.
    WriteConfig,
    /// Filesystem permission.
    FileSystem {
        /// Pattern matching allowed paths.
        pattern: String,
    },
    /// Network permission.
    Network {
        /// Pattern matching allowed hosts or URLs.
        pattern: String,
    },
    /// Runtime operation permission.
    Runtime {
        /// Name of the allowed runtime operation.
        operation: String,
    },
}

/// Sandbox profile applied to a capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CapabilitySandboxProfile {
    /// Profile name.
    pub name: String,
    /// Profile version.
    pub version: Option<String>,
}

/// Signature information associated with a capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CapabilitySecuritySignature {
    /// Signature issuer.
    pub issuer: Option<String>,
    /// Signing algorithm.
    pub algorithm: Option<String>,
    /// Signature digest.
    pub digest: Option<String>,
}
