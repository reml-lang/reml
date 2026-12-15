//! `reml.lock` のロケール依存をfrontendの依存グラフへ射影する。

use std::{
    fs,
    path::{Path, PathBuf},
};
use toml_edit::{DocumentMut, Item};

use reml_contracts::stdlib::v3::OFFICIAL_LOCALE_PACKAGE_VERSION;
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};

use super::ResolvedDependency;

pub use reml_contracts::stdlib::v3::OFFICIAL_LOCALE_PACKAGE_ID as PACKAGE_ID;
const IMPORT_ALIAS: &str = "OfficialLocale";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedLocalePackage {
    root: PackageIdentity,
    provider: ResolvedPackageNode,
    artifact: Vec<u8>,
}

impl LockedLocalePackage {
    pub(super) fn load(
        resolved: &ResolvedDependency,
        path: &Path,
        artifact: Vec<u8>,
        manifest: &DocumentMut,
        manifest_sha256: &str,
    ) -> Result<Self, String> {
        let file = TraitEnvironmentArtifact::from_json(&artifact).map_err(|error| {
            format!(
                "manifest.lock.locale_artifact_invalid: {}: {error}",
                path.display()
            )
        })?;
        if file.package.name != PACKAGE_ID || file.package.resolved_version != resolved.version {
            return Err(format!(
                "manifest.lock.locale_identity_mismatch: {}",
                path.display()
            ));
        }
        let version = semver::Version::parse(&resolved.version)
            .map_err(|error| format!("manifest.lock.locale_version_invalid: {error}"))?;
        let requirement = semver::VersionReq::parse(&resolved.requirement)
            .map_err(|error| format!("manifest.lock.locale_requirement_invalid: {error}"))?;
        if !requirement.matches(&version) {
            return Err(
                "manifest.lock.outdated: official.locale version does not satisfy the requirement"
                    .into(),
            );
        }
        if resolved.version != OFFICIAL_LOCALE_PACKAGE_VERSION {
            return Err(format!(
                "manifest.lock.locale_provider_unavailable: {PACKAGE_ID}@{}",
                resolved.version
            ));
        }
        let manifest_value = |key, default| {
            manifest
                .get("project")
                .and_then(Item::as_table)
                .and_then(|table| table.get(key))
                .and_then(Item::as_str)
                .filter(|value| !value.is_empty())
                .unwrap_or(default)
                .to_owned()
        };
        let root = PackageIdentity {
            name: manifest_value("name", "project"),
            resolved_version: manifest_value("version", "0.0.0"),
            source_identity: "project-manifest".into(),
            checksum_sha256: manifest_sha256.into(),
        };
        let provider = ResolvedPackageNode {
            artifact_sha256: trait_artifact_sha256(&file).map_err(|error| error.to_string())?,
            identity: file.package,
            dependencies: file.dependency_package_identities,
            reexported_packages: Vec::new(),
        };
        Ok(Self {
            root,
            provider,
            artifact,
        })
    }

    pub fn version(&self) -> &str {
        &self.provider.identity.resolved_version
    }

    pub fn prepare_trait_inputs(
        &self,
        lock_path: &mut Option<PathBuf>,
        artifacts: &mut Vec<PathBuf>,
    ) -> Result<tempfile::TempDir, String> {
        let mut effective_lock = if let Some(path) = lock_path {
            let contents = fs::read(path)
                .map_err(|error| format!("manifest.lock.trait_lock_read_failed: {error}"))?;
            PackageResolutionLock::from_json(&contents).map_err(|error| error.to_string())?
        } else {
            PackageResolutionLock {
                schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
                root: self.root.clone(),
                direct_dependencies: Vec::new(),
                packages: Vec::new(),
            }
        };
        let mut contains_locale = false;
        for node in effective_lock
            .packages
            .iter()
            .filter(|node| node.identity.name == PACKAGE_ID)
        {
            if node.identity != self.provider.identity
                || node.artifact_sha256 != self.provider.artifact_sha256
            {
                return Err("manifest.lock.locale_trait_lock_mismatch".into());
            }
            contains_locale = true;
        }
        let package_id = self.provider.identity.canonical_id();
        if !effective_lock
            .direct_dependencies
            .iter()
            .any(|edge| edge.package_id == package_id)
        {
            effective_lock
                .direct_dependencies
                .push(ResolvedDependencyEdge {
                    import_alias: IMPORT_ALIAS.into(),
                    package_id,
                });
        }
        if !contains_locale {
            effective_lock.packages.push(self.provider.clone());
        }
        effective_lock
            .validate()
            .map_err(|error| format!("manifest.lock.locale_trait_lock_invalid: {error}"))?;

        let temporary = tempfile::Builder::new()
            .prefix("reml-project-locale-")
            .tempdir()
            .map_err(|error| format!("manifest.lock.locale_snapshot_failed: {error}"))?;
        let mut pinned_artifacts = Vec::new();
        for path in artifacts.iter() {
            let contents = fs::read(path)
                .map_err(|error| format!("manifest.lock.trait_artifact_read_failed: {error}"))?;
            let package = TraitEnvironmentArtifact::from_json(&contents)
                .map_err(|error| error.to_string())?;
            if package.package.name == PACKAGE_ID {
                if contents != self.artifact {
                    return Err("manifest.lock.locale_trait_artifact_mismatch".into());
                }
            } else {
                pinned_artifacts.push(path.clone());
            }
        }
        let artifact = temporary.path().join("official-locale.traits.json");
        let lock = temporary.path().join("package-resolution.json");
        let lock_json = serde_json::to_vec(&effective_lock).map_err(|error| error.to_string())?;
        fs::write(&artifact, &self.artifact)
            .and_then(|_| fs::write(&lock, lock_json))
            .map_err(|error| format!("manifest.lock.locale_snapshot_failed: {error}"))?;
        pinned_artifacts.push(artifact);
        *artifacts = pinned_artifacts;
        *lock_path = Some(lock);
        Ok(temporary)
    }
}
