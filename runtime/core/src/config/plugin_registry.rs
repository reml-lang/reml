//! Converts plugin metadata from registry responses to runtime types.
//!
//! Normalizes registry API JSON to the [`PluginMetadataSection`] used in the
//! `plugin` section of a `Manifest`.
//! This helper is limited to parsing registry metadata. The public config facade
//! and manifest validation have separate implementations.

use super::manifest::{PluginMetadataSection, PluginRuntimeArtifactEntry};
use crate::stage::StageRequirement;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::PathBuf;
use thiserror::Error;

/// レジストリが返すプラグインの配布情報。
#[derive(Debug, Deserialize, Serialize)]
pub struct RegistryResolveDocument {
    #[serde(rename = "ref")]
    pub plugin_ref: String,
    pub bundle_url: String,
    pub metadata: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_proof: Option<RegistryMetadataProof>,
}

/// 配布情報の版と適用期限を含む署名情報。
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RegistryMetadataProof {
    pub schema: String,
    pub registry: String,
    pub version: u64,
    pub expires_at_unix: u64,
    pub key_id: String,
    pub signature: String,
}

impl RegistryResolveDocument {
    /// JSONの並びと署名対象を共通化する。
    pub fn signature_payload(
        &self,
        proof: &RegistryMetadataProof,
    ) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&(
            &proof.schema,
            &proof.registry,
            proof.version,
            proof.expires_at_unix,
            &proof.key_id,
            &self.plugin_ref,
            &self.bundle_url,
            &self.metadata,
        ))
    }
}

/// Error converting registry plugin metadata.
#[derive(Debug, Error)]
pub enum RegistryPluginMetadataError {
    /// The JSON could not be deserialized.
    #[error("registry plugin metadata の JSON 解析に失敗しました: {0}")]
    Deserialize(#[from] serde_json::Error),
    /// Plugin metadata was missing.
    #[error("registry 応答に plugin metadata が見つかりません")]
    MissingPluginMetadata,
    /// Required fields were missing.
    #[error("registry plugin metadata の必須フィールド `{field}` が不足しています")]
    MissingField { field: &'static str },
    /// Required artifact fields were missing.
    #[error(
        "registry plugin metadata の runtime_artifacts[{index}] で必須フィールド `{field}` が不足しています"
    )]
    MissingArtifactField { index: usize, field: &'static str },
    /// The retired `module_path` field was supplied on its own.
    #[error("registry plugin metadata の `module_path` は廃止されました。`runtime_artifacts` を指定してください")]
    LegacyModulePath,
}

/// Converts plugin metadata from a registry response encoded as a JSON string.
pub fn parse_registry_plugin_metadata_json(
    input: &str,
) -> Result<PluginMetadataSection, RegistryPluginMetadataError> {
    let value: Value = serde_json::from_str(input)?;
    parse_registry_plugin_metadata_value(&value)
}

/// Converts plugin metadata from a registry response JSON value.
pub fn parse_registry_plugin_metadata_value(
    value: &Value,
) -> Result<PluginMetadataSection, RegistryPluginMetadataError> {
    let envelope: RegistryResponseEnvelope = serde_json::from_value(value.clone())?;
    envelope.into_plugin_metadata()
}

/// Registry response envelope containing plugin metadata.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RegistryResponseEnvelope {
    /// Package name.
    #[serde(default)]
    name: Option<String>,
    /// Package version.
    #[serde(default)]
    version: Option<String>,
    /// Preferred plugin metadata field.
    #[serde(default)]
    plugin: Option<RegistryPluginMetadataPayload>,
}

impl RegistryResponseEnvelope {
    /// Extracts supported plugin metadata and converts it to the internal type.
    fn into_plugin_metadata(self) -> Result<PluginMetadataSection, RegistryPluginMetadataError> {
        let package_name = self.name.clone();
        let package_version = self.version.clone();

        let payload = self
            .plugin
            .ok_or(RegistryPluginMetadataError::MissingPluginMetadata)?;

        payload.into_plugin_metadata(package_name, package_version)
    }
}

/// Plugin metadata payload from registry JSON.
#[derive(Debug, Clone, Deserialize, Default)]
struct RegistryPluginMetadataPayload {
    /// Plugin identifier.
    #[serde(default)]
    plugin_id: Option<String>,
    /// Plugin version.
    #[serde(default)]
    plugin_version: Option<String>,
    /// Exposed capabilities.
    #[serde(default)]
    capabilities: Option<Vec<String>>,
    /// Allowlist of callable Wasm exports.
    #[serde(default)]
    entrypoints: Option<Vec<String>>,
    /// Plugin byte exchange ABI version.
    #[serde(default)]
    abi_version: Option<String>,
    /// Stage requirement.
    #[serde(default)]
    stage: Option<String>,
    /// Executable artifacts.
    #[serde(default)]
    runtime_artifacts: Option<Vec<RegistryRuntimeArtifactPayload>>,
    /// Legacy `module_path` field.
    #[serde(default)]
    module_path: Option<PathBuf>,
    /// Signature information.
    #[serde(default)]
    signature: Option<Value>,
    /// Fields reserved for future extensions.
    #[serde(default, flatten)]
    extra: Map<String, Value>,
}

impl RegistryPluginMetadataPayload {
    /// Converts the payload to runtime plugin metadata.
    fn into_plugin_metadata(
        self,
        package_name: Option<String>,
        package_version: Option<String>,
    ) -> Result<PluginMetadataSection, RegistryPluginMetadataError> {
        let plugin_id = self
            .plugin_id
            .or(package_name)
            .ok_or(RegistryPluginMetadataError::MissingField { field: "plugin_id" })?;
        let plugin_version = self.plugin_version.or(package_version).ok_or(
            RegistryPluginMetadataError::MissingField {
                field: "plugin_version",
            },
        )?;
        let capabilities = self
            .capabilities
            .ok_or(RegistryPluginMetadataError::MissingField {
                field: "capabilities",
            })?;
        let stage = self
            .stage
            .ok_or(RegistryPluginMetadataError::MissingField { field: "stage" })?;
        let signature = self
            .signature
            .ok_or(RegistryPluginMetadataError::MissingField { field: "signature" })?;

        let runtime_artifacts = self
            .runtime_artifacts
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(index, artifact)| artifact.try_into_runtime_artifact(index))
            .collect::<Result<Vec<_>, _>>()?;
        if runtime_artifacts.is_empty() && self.module_path.is_some() {
            return Err(RegistryPluginMetadataError::LegacyModulePath);
        }
        if runtime_artifacts.is_empty() {
            return Err(RegistryPluginMetadataError::MissingField {
                field: "runtime_artifacts",
            });
        }

        Ok(PluginMetadataSection {
            plugin_id: Some(plugin_id),
            plugin_version: Some(plugin_version),
            capabilities,
            entrypoints: self.entrypoints.unwrap_or_default(),
            abi_version: self.abi_version,
            stage: Some(stage),
            runtime_artifacts: runtime_artifacts.clone(),
            module_path: None,
            signature: Some(signature),
            extra: self.extra,
        })
    }
}

/// Runtime artifact data from registry JSON.
#[derive(Debug, Clone, Deserialize, Default)]
struct RegistryRuntimeArtifactPayload {
    /// Execution format.
    #[serde(default)]
    kind: Option<String>,
    /// Target identifier.
    #[serde(default)]
    target: Option<String>,
    /// Path or URI.
    #[serde(default)]
    path_or_uri: Option<String>,
    #[serde(default)]
    abi_version: Option<String>,
    /// Artifact digest.
    #[serde(default)]
    digest: Option<String>,
    /// Artifact signature.
    #[serde(default)]
    signature: Option<String>,
    /// Capability profile.
    #[serde(default)]
    capability_profile: Option<String>,
    /// Stage requirement.
    #[serde(default)]
    stage_requirement: Option<StageRequirement>,
    /// Fields reserved for future extensions.
    #[serde(default, flatten)]
    extra: Map<String, Value>,
}

impl RegistryRuntimeArtifactPayload {
    /// Converts artifact input to the internal representation.
    fn try_into_runtime_artifact(
        self,
        index: usize,
    ) -> Result<PluginRuntimeArtifactEntry, RegistryPluginMetadataError> {
        let kind = self
            .kind
            .ok_or(RegistryPluginMetadataError::MissingArtifactField {
                index,
                field: "kind",
            })?;
        let target = self
            .target
            .ok_or(RegistryPluginMetadataError::MissingArtifactField {
                index,
                field: "target",
            })?;
        let path_or_uri =
            self.path_or_uri
                .ok_or(RegistryPluginMetadataError::MissingArtifactField {
                    index,
                    field: "path_or_uri",
                })?;
        let digest = self
            .digest
            .ok_or(RegistryPluginMetadataError::MissingArtifactField {
                index,
                field: "digest",
            })?;
        let signature =
            self.signature
                .ok_or(RegistryPluginMetadataError::MissingArtifactField {
                    index,
                    field: "signature",
                })?;
        let capability_profile =
            self.capability_profile
                .ok_or(RegistryPluginMetadataError::MissingArtifactField {
                    index,
                    field: "capability_profile",
                })?;
        let stage_requirement =
            self.stage_requirement
                .ok_or(RegistryPluginMetadataError::MissingArtifactField {
                    index,
                    field: "stage_requirement",
                })?;

        Ok(PluginRuntimeArtifactEntry {
            kind,
            target,
            path_or_uri,
            abi_version: self.abi_version,
            digest: Some(digest),
            signature: Some(signature),
            capability_profile: Some(capability_profile),
            stage_requirement: Some(stage_requirement),
            extra: self.extra,
        })
    }
}
