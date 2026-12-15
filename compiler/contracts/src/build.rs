//! Shared contracts for building artifacts without running the program.

use crate::cli::{BuildProfileId, CanonicalTarget};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const RUN_ARTIFACT_METADATA_SCHEMA: &str = "reml.run-artifact/1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectArtifactMetadata {
    pub manifest_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock_sha256: Option<String>,
    pub entry: String,
    pub stdlib_revision: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optimization: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub effective_inputs: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub distribution_inputs: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeProfileSelection {
    pub profile: String,
    pub provider: String,
    pub execution_target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<RuntimeProfileEnvironment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeProfileEnvironment {
    pub os: String,
    pub cpu: String,
    pub execution_mode: String,
    pub support: RuntimeProfileSupport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeProfileSupport {
    ConformanceVerified,
    RealOsVerified,
    NotAudited,
    Unsupported,
}

impl RuntimeProfileSupport {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ConformanceVerified => "conformance_verified",
            Self::RealOsVerified => "real_os_verified",
            Self::NotAudited => "not_audited",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildArtifactKind {
    NativeExecutable,
    CoreWasmModule,
    WitLibraryComponent,
    WasiCommandComponent,
}

impl BuildArtifactKind {
    pub fn file_names(self) -> &'static [&'static str] {
        match self {
            Self::NativeExecutable => &["program", "program.exe"],
            Self::CoreWasmModule => &["module.wasm"],
            Self::WitLibraryComponent | Self::WasiCommandComponent => &["module.component.wasm"],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildArtifactRequest {
    pub source: String,
    pub compiler_version: String,
    pub profile: BuildProfileId,
    pub target: CanonicalTarget,
    pub artifact_kind: BuildArtifactKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optimization: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
}

impl BuildArtifactRequest {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.source.is_empty() || self.compiler_version.is_empty() {
            return Err("build.request.identity_missing");
        }
        if self
            .optimization
            .as_deref()
            .is_some_and(|value| !matches!(value, "0" | "1" | "2" | "3" | "s" | "z"))
        {
            return Err("build.request.optimization_invalid");
        }
        let compatible = matches!(
            (&self.target, self.artifact_kind),
            (CanonicalTarget::Native, BuildArtifactKind::NativeExecutable)
                | (
                    CanonicalTarget::Wasm32UnknownUnknown,
                    BuildArtifactKind::CoreWasmModule
                )
                | (
                    CanonicalTarget::Wasm32Wasip2,
                    BuildArtifactKind::WitLibraryComponent
                )
                | (
                    CanonicalTarget::Wasm32Wasip2,
                    BuildArtifactKind::WasiCommandComponent
                )
        );
        if !compatible {
            return Err("build.request.target_artifact_mismatch");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunArtifactMetadata {
    pub schema: String,
    pub compiler_version: String,
    pub profile: BuildProfileId,
    pub target: CanonicalTarget,
    pub artifact_kind: BuildArtifactKind,
    pub artifact_path: String,
    #[serde(default)]
    pub digests: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectArtifactMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_resolution: Option<crate::target_profile::ResolvedTargetProfile>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub toolchain_versions: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtime_profiles: Vec<RuntimeProfileSelection>,
}

impl RunArtifactMetadata {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema != RUN_ARTIFACT_METADATA_SCHEMA {
            return Err("build.metadata.schema_unsupported");
        }
        if self.compiler_version.is_empty() || self.artifact_path.is_empty() {
            return Err("build.metadata.identity_missing");
        }
        if self
            .target_resolution
            .as_ref()
            .is_some_and(|resolution| resolution.canonical_target != self.target)
        {
            return Err("build.metadata.target_resolution_mismatch");
        }
        if self.digests.values().any(|digest| {
            digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
        }) {
            return Err("build.metadata.digest_invalid");
        }
        if self.project.as_ref().is_some_and(|project| {
            project.entry.is_empty()
                || project.stdlib_revision.is_empty()
                || !valid_digest(&project.manifest_sha256)
                || project
                    .lock_sha256
                    .as_deref()
                    .is_some_and(|value| !valid_digest(value))
                || project
                    .effective_inputs
                    .iter()
                    .chain(project.distribution_inputs.iter())
                    .any(|(input, digest)| input.is_empty() || !valid_digest(digest))
                || project
                    .optimization
                    .as_deref()
                    .is_some_and(|value| !matches!(value, "0" | "1" | "2" | "3" | "s" | "z"))
        }) {
            return Err("build.metadata.project_invalid");
        }
        let mut profiles = std::collections::BTreeSet::new();
        if self.runtime_profiles.iter().any(|selection| {
            selection.profile.is_empty()
                || selection.provider.is_empty()
                || selection.execution_target.is_empty()
                || selection.environment.as_ref().is_some_and(|env| {
                    env.os.is_empty() || env.cpu.is_empty() || env.execution_mode.is_empty()
                })
                || !profiles.insert(&selection.profile)
        }) {
            return Err("build.metadata.runtime_profile_invalid");
        }
        BuildArtifactRequest {
            source: "metadata".into(),
            compiler_version: self.compiler_version.clone(),
            profile: self.profile.clone(),
            target: self.target,
            artifact_kind: self.artifact_kind,
            optimization: None,
            capabilities: Vec::new(),
            dependencies: Vec::new(),
        }
        .validate()
    }
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(target: CanonicalTarget, artifact_kind: BuildArtifactKind) -> BuildArtifactRequest {
        BuildArtifactRequest {
            source: "main.reml".into(),
            compiler_version: "test".into(),
            profile: BuildProfileId::Dev,
            target,
            artifact_kind,
            optimization: Some("0".into()),
            capabilities: Vec::new(),
            dependencies: Vec::new(),
        }
    }

    #[test]
    fn wasm_artifact_matrix_is_closed() {
        assert_eq!(
            request(
                CanonicalTarget::Wasm32UnknownUnknown,
                BuildArtifactKind::CoreWasmModule
            )
            .validate(),
            Ok(())
        );
        assert_eq!(
            request(
                CanonicalTarget::Wasm32UnknownUnknown,
                BuildArtifactKind::WasiCommandComponent
            )
            .validate(),
            Err("build.request.target_artifact_mismatch")
        );
    }

    #[test]
    fn native_build_is_not_an_execution_request() {
        assert_eq!(
            request(CanonicalTarget::Native, BuildArtifactKind::NativeExecutable).validate(),
            Ok(())
        );
    }

    #[test]
    fn run_artifact_metadata_uses_the_spec_name_and_validates_digests() {
        let metadata = RunArtifactMetadata {
            schema: RUN_ARTIFACT_METADATA_SCHEMA.into(),
            compiler_version: "test".into(),
            profile: BuildProfileId::Release,
            target: CanonicalTarget::Wasm32UnknownUnknown,
            artifact_kind: BuildArtifactKind::CoreWasmModule,
            artifact_path: "build/demo".into(),
            digests: BTreeMap::from([("module".into(), "a".repeat(64))]),
            project: None,
            target_resolution: None,
            toolchain_versions: BTreeMap::new(),
            runtime_profiles: Vec::new(),
        };
        assert_eq!(metadata.validate(), Ok(()));
    }
}
