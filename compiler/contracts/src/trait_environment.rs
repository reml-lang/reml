//! Logical artifact contract for trait and impl environments shared across packages.
//!
//! Uses canonical JSON to keep ordering and hashes independent of source and import order.

use crate::stdlib::v3::{
    graphics_profile_abi, graphics_profile_version_supported, GraphicsProfileArtifact,
    GRAPHICS_PROFILE_VERSION,
};
use reml_analysis_model::TRAIT_WITNESS_SCHEMA;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::LazyLock;

pub const TRAIT_ENVIRONMENT_SCHEMA: &str = "reml.trait-environment/4";
/// 標準APIを定義元とする再公開に用いる予約済みの起点。
pub const BUILTIN_DEFINITION_PACKAGE: &str = "builtin";
pub const TRAIT_SOLVER_SCHEMA: &str = "reml.trait-solver/1";
pub const ORPHAN_POLICY_VERSION: &str = "reml.orphan/1";

pub const MAX_ARTIFACT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_TRAIT_EXPORTS: usize = 16_384;
pub const MAX_IMPL_EXPORTS: usize = 65_536;
pub const MAX_TYPE_CONSTRUCTORS: usize = 65_536;
pub const MAX_ITEMS_PER_TRAIT: usize = 4_096;
pub const MAX_ITEM_IMPLEMENTATIONS_PER_IMPL: usize = 4_096;
pub const MAX_REQUIREMENTS_PER_IMPL: usize = 1_024;
pub const MAX_PROOF_BINDINGS: usize = 65_536;
pub const MAX_PACKAGE_NODES: usize = 4_096;
pub const MAX_DEPENDENCY_EDGES: usize = 65_536;
pub const MAX_DEPENDENCY_DEPTH: usize = 128;
pub const MAX_TYPE_PATTERN_NODES: usize = 16_384;
pub const MAX_TYPE_PATTERN_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraitEnvironmentError {
    ArtifactTooLarge {
        actual: usize,
        limit: usize,
    },
    InvalidJson(String),
    SchemaMismatch(String),
    InvalidPackageIdentity(String),
    EffectRowMismatch {
        item: String,
        reason: &'static str,
    },
    LimitExceeded {
        field: &'static str,
        actual: usize,
        limit: usize,
    },
    DuplicateIdentity {
        kind: &'static str,
        identity: String,
    },
    InvalidProofBinding(String),
    HashMismatch {
        expected: String,
        actual: String,
    },
    PackageConflict(String),
    OrphanViolation(String),
    Overlap {
        left: String,
        right: String,
    },
    LockInvalid(String),
    DependencyMissing(String),
    ProfileArtifactRequired(String),
    ProfileArtifactMismatch {
        package: String,
        condition: &'static str,
        expected: String,
        actual: String,
    },
}

impl TraitEnvironmentError {
    pub fn diagnostic_code(&self) -> &'static str {
        match self {
            Self::ArtifactTooLarge { .. } | Self::LimitExceeded { .. } => {
                "typeclass.artifact.resource_limit"
            }
            Self::SchemaMismatch(_) | Self::InvalidJson(_) => "typeclass.artifact.schema_mismatch",
            Self::InvalidPackageIdentity(_) => "typeclass.artifact.package_identity_invalid",
            Self::EffectRowMismatch { .. } => "typeclass.artifact.effect_row_mismatch",
            Self::DuplicateIdentity { .. } => "typeclass.artifact.duplicate_identity",
            Self::InvalidProofBinding(_) => "typeclass.artifact.proof_binding_invalid",
            Self::HashMismatch { .. } => "typeclass.artifact.hash_mismatch",
            Self::PackageConflict(_) => "typeclass.artifact.package_conflict",
            Self::OrphanViolation(_) => "typeclass.impl.orphan",
            Self::Overlap { .. } => "typeclass.impl.overlap",
            Self::LockInvalid(_) => "typeclass.artifact.lock_invalid",
            Self::DependencyMissing(_) => "typeclass.artifact.dependency_missing",
            Self::ProfileArtifactRequired(_) => "profile.artifact.required",
            Self::ProfileArtifactMismatch { condition, .. } => match *condition {
                "version" => "profile.artifact.version_mismatch",
                "abi" => "profile.artifact.abi_mismatch",
                "checksum" => "profile.artifact.checksum_mismatch",
                "provider" => "profile.artifact.provider_conflict",
                _ => "profile.artifact.identity_mismatch",
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TraitEnvironmentSnapshot {
    pub schema: String,
    pub packages: Vec<PackageIdentity>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub graphics_profiles: BTreeMap<String, GraphicsProfileArtifact>,
    pub type_constructors: Vec<TypeConstructorIdentity>,
    pub traits: Vec<TraitExport>,
    pub impls: Vec<ImplExport>,
    pub impl_set_sha256: String,
    pub environment_sha256: String,
}

impl TraitEnvironmentSnapshot {
    pub fn canonical_json(&self) -> Result<Vec<u8>, TraitEnvironmentError> {
        serde_json::to_vec(self)
            .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))
    }
}

pub const TRAIT_CACHE_FINGERPRINT_SCHEMA: &str = "reml.trait-cache/1";
pub const TRAIT_IMPL_SEMVER_SCHEMA: &str = "reml.trait-impl-semver/1";
pub const TRAIT_INCREMENTAL_SCHEMA: &str = "reml.trait-incremental/1";
pub const PACKAGE_RESOLUTION_LOCK_SCHEMA: &str = "reml.package-resolution/1";
pub const TRAIT_CODE_ARTIFACT_SCHEMA: &str = "reml.trait-code/2";

/// リンク時に解決する依存先の項目。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageCodeReference {
    pub package_id: String,
    pub kind: PackageCodeKind,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PackageCodeKind {
    Function,
    ModuleValue,
}

/// Code artifact binding executable MIR for package trait impls to the environment artifact.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TraitCodeArtifact {
    pub schema: String,
    pub package: PackageIdentity,
    pub trait_environment_sha256: String,
    pub mir_schema_version: String,
    pub code_sha256: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub required_package_code: BTreeMap<String, PackageCodeReference>,
    pub module: Value,
}

impl TraitCodeArtifact {
    /// 戻り値の契約を検査したコードと、発行またはリンクするコードを照合する。
    pub fn verify_returned_callable_code(
        &self,
        environment: &TraitEnvironmentArtifact,
    ) -> Result<(), TraitEnvironmentError> {
        if let Some(contract) = environment
            .returned_callables
            .as_ref()
            .filter(|contract| self.code_sha256 != contract.code_sha256)
        {
            return Err(TraitEnvironmentError::HashMismatch {
                expected: contract.code_sha256.clone(),
                actual: self.code_sha256.clone(),
            });
        }
        Ok(())
    }

    /// I/Oの借用を検査した本体と、発行またはリンクする実行コードを照合する。
    pub fn verify_scoped_io_code(
        &self,
        environment: &TraitEnvironmentArtifact,
    ) -> Result<(), TraitEnvironmentError> {
        if let Some(contract) = environment
            .scoped_io_borrows
            .as_ref()
            .filter(|contract| self.code_sha256 != contract.code_sha256)
        {
            return Err(TraitEnvironmentError::HashMismatch {
                expected: contract.code_sha256.clone(),
                actual: self.code_sha256.clone(),
            });
        }
        Ok(())
    }

    /// 同期資源の所有を検査した本体と、リンクする実行コードを照合する。
    pub fn verify_sync_ownership_code(
        &self,
        environment: &TraitEnvironmentArtifact,
    ) -> Result<(), TraitEnvironmentError> {
        if let Some(contract) = environment
            .sync_ownership
            .as_ref()
            .filter(|contract| self.code_sha256 != contract.code_sha256)
        {
            return Err(TraitEnvironmentError::HashMismatch {
                expected: contract.code_sha256.clone(),
                actual: self.code_sha256.clone(),
            });
        }
        Ok(())
    }

    pub fn refresh_code_sha256(&mut self) -> Result<(), TraitEnvironmentError> {
        self.code_sha256 = self.compute_code_sha256()?;
        Ok(())
    }

    pub fn compute_code_sha256(&self) -> Result<String, TraitEnvironmentError> {
        let bytes = if self.required_package_code.is_empty() {
            serde_json::to_vec(&self.module)
        } else {
            serde_json::to_vec(&(&self.module, &self.required_package_code))
        }
        .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }

    pub fn validate(&self) -> Result<(), TraitEnvironmentError> {
        if self.schema != TRAIT_CODE_ARTIFACT_SCHEMA {
            return Err(TraitEnvironmentError::SchemaMismatch(format!(
                "schema={}（要求: {TRAIT_CODE_ARTIFACT_SCHEMA}）",
                self.schema
            )));
        }
        if self.mir_schema_version != reml_mir::MIR_SCHEMA_VERSION {
            return Err(TraitEnvironmentError::SchemaMismatch(format!(
                "mir_schema_version={}（要求: {}）",
                self.mir_schema_version,
                reml_mir::MIR_SCHEMA_VERSION
            )));
        }
        let embedded_version = self.module.get("schema_version").and_then(Value::as_str);
        if embedded_version != Some(self.mir_schema_version.as_str()) {
            return Err(TraitEnvironmentError::SchemaMismatch(format!(
                "module.schema_version={}（要求: {}）",
                embedded_version.unwrap_or("<missing>"),
                self.mir_schema_version,
            )));
        }
        let target = self
            .module
            .get("target_contract")
            .and_then(|value| reml_mir::MirTargetContract::deserialize(value).ok());
        if !target.is_some_and(|target| target.is_current()) {
            return Err(TraitEnvironmentError::SchemaMismatch(format!(
                "module.target_contract（要求: {} {}）",
                reml_mir::MIR_TARGET_CONTRACT_NAME,
                reml_mir::MIR_TARGET_CONTRACT_VERSION,
            )));
        }
        self.package.validate()?;
        check_limit(
            "code.required_package_code",
            self.required_package_code.len(),
            MAX_IMPL_EXPORTS,
        )?;
        let package_id = self.package.canonical_id();
        for (symbol, reference) in &self.required_package_code {
            if symbol.is_empty()
                || reference.package_id.is_empty()
                || reference.package_id == package_id
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid external code reference: {}::{symbol}",
                    reference.package_id
                )));
            }
        }
        if !valid_sha256(&self.trait_environment_sha256) || !valid_sha256(&self.code_sha256) {
            return Err(TraitEnvironmentError::HashMismatch {
                expected: self.code_sha256.clone(),
                actual: self.compute_code_sha256()?,
            });
        }
        let actual = self.compute_code_sha256()?;
        if actual != self.code_sha256 {
            return Err(TraitEnvironmentError::HashMismatch {
                expected: self.code_sha256.clone(),
                actual,
            });
        }
        let functions = self
            .module
            .get("functions")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                TraitEnvironmentError::InvalidJson(
                    "trait code module.functions must be an array".into(),
                )
            })?;
        if functions
            .iter()
            .any(|function| function.get("name").and_then(Value::as_str) == Some("main"))
        {
            return Err(TraitEnvironmentError::InvalidJson(
                "trait code artifact must not export main".into(),
            ));
        }
        Ok(())
    }

    pub fn to_canonical_json(&self) -> Result<Vec<u8>, TraitEnvironmentError> {
        self.validate()?;
        serde_json::to_vec(self)
            .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, TraitEnvironmentError> {
        if bytes.len() > MAX_ARTIFACT_BYTES {
            return Err(TraitEnvironmentError::ArtifactTooLarge {
                actual: bytes.len(),
                limit: MAX_ARTIFACT_BYTES,
            });
        }
        let artifact: Self = serde_json::from_slice(bytes)
            .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
        artifact.validate()?;
        Ok(artifact)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TraitCacheFingerprint {
    pub schema: String,
    pub environment_sha256: String,
    pub impl_set_sha256: String,
    pub solver_policy_version: String,
    pub witness_abi_version: String,
    pub orphan_policy_version: String,
    pub projection_normalization_version: String,
    pub cache_sha256: String,
}

pub fn trait_cache_fingerprint(
    snapshot: &TraitEnvironmentSnapshot,
    projection_normalization_version: &str,
) -> Result<TraitCacheFingerprint, TraitEnvironmentError> {
    let payload = serde_json::to_vec(&(
        TRAIT_CACHE_FINGERPRINT_SCHEMA,
        &snapshot.environment_sha256,
        &snapshot.impl_set_sha256,
        TRAIT_SOLVER_SCHEMA,
        TRAIT_WITNESS_SCHEMA,
        ORPHAN_POLICY_VERSION,
        projection_normalization_version,
    ))
    .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
    Ok(TraitCacheFingerprint {
        schema: TRAIT_CACHE_FINGERPRINT_SCHEMA.into(),
        environment_sha256: snapshot.environment_sha256.clone(),
        impl_set_sha256: snapshot.impl_set_sha256.clone(),
        solver_policy_version: TRAIT_SOLVER_SCHEMA.into(),
        witness_abi_version: TRAIT_WITNESS_SCHEMA.into(),
        orphan_policy_version: ORPHAN_POLICY_VERSION.into(),
        projection_normalization_version: projection_normalization_version.into(),
        cache_sha256: format!("{:x}", Sha256::digest(payload)),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TraitImplSemverChange {
    pub kind: String,
    pub impl_identity: String,
    pub compatibility: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TraitImplSemverReport {
    pub schema: String,
    pub baseline_environment_sha256: String,
    pub candidate_environment_sha256: String,
    pub changes: Vec<TraitImplSemverChange>,
    pub recommended_bump: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TraitIncrementalImpact {
    pub schema: String,
    pub selection_invalidated_impls: Vec<String>,
    pub selection_invalidated_owners: Vec<String>,
    pub codegen_invalidated_slots: Vec<String>,
    pub codegen_invalidated_owners: Vec<String>,
    pub invalidated_packages: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ValidatedTraitArtifacts {
    artifacts: Vec<TraitEnvironmentArtifact>,
}

impl ValidatedTraitArtifacts {
    pub fn new(artifacts: Vec<TraitEnvironmentArtifact>) -> Result<Self, TraitEnvironmentError> {
        merge_trait_environments(&artifacts)?;
        Ok(Self { artifacts })
    }

    pub fn artifacts(&self) -> &[TraitEnvironmentArtifact] {
        &self.artifacts
    }
}

/// Computes the smallest set of selection cache and code generation entries to invalidate between artifacts.
pub fn trait_incremental_impact(
    baseline: &[TraitEnvironmentArtifact],
    candidate: &[TraitEnvironmentArtifact],
) -> Result<TraitIncrementalImpact, TraitEnvironmentError> {
    // The public convenience path validates individual artifacts, dependency links,
    // and global coherence across the whole environment before processing changes.
    merge_trait_environments(baseline)?;
    merge_trait_environments(candidate)?;
    let baseline_impls = collect_incremental_impls(baseline)?;
    let candidate_impls = collect_incremental_impls(candidate)?;
    Ok(compute_incremental_impact(
        baseline,
        candidate,
        baseline_impls,
        candidate_impls,
    ))
}

/// Incremental fast path for comparing artifact caches previously validated by the loader.
pub fn trait_incremental_impact_validated(
    baseline: &ValidatedTraitArtifacts,
    candidate: &ValidatedTraitArtifacts,
) -> TraitIncrementalImpact {
    let baseline_impls = collect_impls_without_validation(&baseline.artifacts);
    let candidate_impls = collect_impls_without_validation(&candidate.artifacts);
    compute_incremental_impact(
        &baseline.artifacts,
        &candidate.artifacts,
        baseline_impls,
        candidate_impls,
    )
}

fn compute_incremental_impact<'a>(
    baseline: &'a [TraitEnvironmentArtifact],
    candidate: &'a [TraitEnvironmentArtifact],
    baseline_impls: std::collections::BTreeMap<&'a str, &'a ImplExport>,
    candidate_impls: std::collections::BTreeMap<&'a str, &'a ImplExport>,
) -> TraitIncrementalImpact {
    let mut selection_impls = BTreeSet::new();
    for identity in baseline_impls.keys().chain(candidate_impls.keys()) {
        if baseline_impls.get(identity) != candidate_impls.get(identity) {
            selection_impls.insert((*identity).to_string());
        }
    }

    let baseline_codegen = baseline
        .iter()
        .flat_map(|artifact| artifact.codegen_fingerprints.iter())
        .map(|entry| {
            (
                (entry.impl_identity.as_str(), entry.item_slot_id.as_str()),
                entry.implementation_sha256.as_str(),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let candidate_codegen = candidate
        .iter()
        .flat_map(|artifact| artifact.codegen_fingerprints.iter())
        .map(|entry| {
            (
                (entry.impl_identity.as_str(), entry.item_slot_id.as_str()),
                entry.implementation_sha256.as_str(),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut codegen_slots = BTreeSet::new();
    let mut codegen_impls = selection_impls.clone();
    for key in baseline_codegen.keys().chain(candidate_codegen.keys()) {
        if baseline_codegen.get(key) != candidate_codegen.get(key) {
            codegen_slots.insert(format!("{}::{}", key.0, key.1));
            codegen_impls.insert(key.0.to_string());
        }
    }

    let mut selection_owners = BTreeSet::new();
    let mut codegen_owners = BTreeSet::new();
    let mut invalidated_packages = BTreeSet::new();
    for artifact in baseline.iter().chain(candidate) {
        for exported in &artifact.impls {
            if selection_impls.contains(&exported.impl_identity)
                || codegen_impls.contains(&exported.impl_identity)
            {
                invalidated_packages.insert(artifact.package.canonical_id());
            }
        }
        for binding in &artifact.proof_bindings {
            let owner = format!(
                "{}::{}",
                artifact.package.canonical_id(),
                binding.owner_identity
            );
            if selection_impls.contains(&binding.impl_identity) {
                selection_owners.insert(owner.clone());
            }
            if codegen_impls.contains(&binding.impl_identity) {
                codegen_owners.insert(owner);
                invalidated_packages.insert(artifact.package.canonical_id());
            }
        }
    }
    TraitIncrementalImpact {
        schema: TRAIT_INCREMENTAL_SCHEMA.into(),
        selection_invalidated_impls: selection_impls.into_iter().collect(),
        selection_invalidated_owners: selection_owners.into_iter().collect(),
        codegen_invalidated_slots: codegen_slots.into_iter().collect(),
        codegen_invalidated_owners: codegen_owners.into_iter().collect(),
        invalidated_packages: invalidated_packages.into_iter().collect(),
    }
}

fn collect_impls_without_validation(
    artifacts: &[TraitEnvironmentArtifact],
) -> std::collections::BTreeMap<&str, &ImplExport> {
    artifacts
        .iter()
        .flat_map(|artifact| artifact.impls.iter())
        .map(|exported| (exported.impl_identity.as_str(), exported))
        .collect()
}

fn collect_incremental_impls(
    artifacts: &[TraitEnvironmentArtifact],
) -> Result<std::collections::BTreeMap<&str, &ImplExport>, TraitEnvironmentError> {
    let mut packages = BTreeSet::new();
    let mut impls = std::collections::BTreeMap::new();
    for artifact in artifacts {
        artifact.validate()?;
        let package_id = artifact.package.canonical_id();
        if !packages.insert(package_id.clone()) {
            return Err(TraitEnvironmentError::PackageConflict(package_id));
        }
        for exported in &artifact.impls {
            if impls
                .insert(exported.impl_identity.as_str(), exported)
                .is_some()
            {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "impl",
                    identity: exported.impl_identity.clone(),
                });
            }
        }
    }
    Ok(impls)
}

pub fn trait_impl_semver_report(
    baseline: &TraitEnvironmentSnapshot,
    candidate: &TraitEnvironmentSnapshot,
) -> TraitImplSemverReport {
    let baseline_impls = baseline
        .impls
        .iter()
        .map(|exported| (exported.impl_identity.as_str(), exported))
        .collect::<std::collections::BTreeMap<_, _>>();
    let candidate_impls = candidate
        .impls
        .iter()
        .map(|exported| (exported.impl_identity.as_str(), exported))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut changes = Vec::new();
    for (identity, exported) in &baseline_impls {
        match candidate_impls.get(identity) {
            None => changes.push(TraitImplSemverChange {
                kind: "removed".into(),
                impl_identity: (*identity).into(),
                compatibility: "breaking".into(),
            }),
            Some(candidate) if *candidate != *exported => changes.push(TraitImplSemverChange {
                kind: "changed".into(),
                impl_identity: (*identity).into(),
                compatibility: "breaking".into(),
            }),
            Some(_) => {}
        }
    }
    for identity in candidate_impls.keys() {
        if !baseline_impls.contains_key(identity) {
            changes.push(TraitImplSemverChange {
                kind: "added".into(),
                impl_identity: (*identity).into(),
                compatibility: "potentially_breaking_overlap".into(),
            });
        }
    }
    changes.sort_by(|left, right| {
        (&left.impl_identity, &left.kind).cmp(&(&right.impl_identity, &right.kind))
    });
    TraitImplSemverReport {
        schema: TRAIT_IMPL_SEMVER_SCHEMA.into(),
        baseline_environment_sha256: baseline.environment_sha256.clone(),
        candidate_environment_sha256: candidate.environment_sha256.clone(),
        recommended_bump: if changes.is_empty() { "none" } else { "major" }.into(),
        changes,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ResolvedDependencyEdge {
    pub import_alias: String,
    pub package_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ResolvedPackageNode {
    pub identity: PackageIdentity,
    pub artifact_sha256: String,
    pub dependencies: Vec<String>,
    pub reexported_packages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageResolutionLock {
    pub schema: String,
    pub root: PackageIdentity,
    pub direct_dependencies: Vec<ResolvedDependencyEdge>,
    pub packages: Vec<ResolvedPackageNode>,
}

impl PackageResolutionLock {
    pub fn from_json(bytes: &[u8]) -> Result<Self, TraitEnvironmentError> {
        if bytes.len() > MAX_ARTIFACT_BYTES {
            return Err(TraitEnvironmentError::ArtifactTooLarge {
                actual: bytes.len(),
                limit: MAX_ARTIFACT_BYTES,
            });
        }
        let lock: Self = serde_json::from_slice(bytes)
            .map_err(|error| TraitEnvironmentError::LockInvalid(error.to_string()))?;
        lock.validate()?;
        Ok(lock)
    }

    pub fn validate(&self) -> Result<(), TraitEnvironmentError> {
        if self.schema != PACKAGE_RESOLUTION_LOCK_SCHEMA {
            return Err(TraitEnvironmentError::LockInvalid(format!(
                "unsupported schema: {}",
                self.schema
            )));
        }
        self.root.validate()?;
        check_limit("lock.packages", self.packages.len(), MAX_PACKAGE_NODES)?;
        check_limit(
            "lock.direct_dependencies",
            self.direct_dependencies.len(),
            MAX_DEPENDENCY_EDGES,
        )?;
        let mut aliases = BTreeSet::new();
        let mut nodes = std::collections::BTreeMap::new();
        for node in &self.packages {
            node.identity.validate()?;
            if !valid_sha256(&node.artifact_sha256) {
                return Err(TraitEnvironmentError::LockInvalid(format!(
                    "invalid artifact hash: {}",
                    node.identity.canonical_id()
                )));
            }
            let id = node.identity.canonical_id();
            if nodes.insert(id.clone(), node).is_some() {
                return Err(TraitEnvironmentError::LockInvalid(format!(
                    "duplicate package node: {id}"
                )));
            }
        }
        for edge in &self.direct_dependencies {
            if edge.import_alias.is_empty() || !aliases.insert(edge.import_alias.clone()) {
                return Err(TraitEnvironmentError::LockInvalid(format!(
                    "duplicate or empty import alias: {}",
                    edge.import_alias
                )));
            }
            if !nodes.contains_key(&edge.package_id) {
                return Err(TraitEnvironmentError::DependencyMissing(
                    edge.package_id.clone(),
                ));
            }
        }
        let mut total_edges = self.direct_dependencies.len();
        for (id, node) in &nodes {
            total_edges = total_edges
                .saturating_add(node.dependencies.len())
                .saturating_add(node.reexported_packages.len());
            let mut dependencies = BTreeSet::new();
            for dependency in &node.dependencies {
                if dependency == id || !dependencies.insert(dependency) {
                    return Err(TraitEnvironmentError::LockInvalid(format!(
                        "self or duplicate dependency edge: {id} -> {dependency}"
                    )));
                }
                if !nodes.contains_key(dependency) {
                    return Err(TraitEnvironmentError::DependencyMissing(dependency.clone()));
                }
            }
            for reexport in &node.reexported_packages {
                if !node.dependencies.contains(reexport) {
                    return Err(TraitEnvironmentError::LockInvalid(format!(
                        "reexport is not a direct dependency: {id} -> {reexport}"
                    )));
                }
            }
        }
        check_limit("lock.edges", total_edges, MAX_DEPENDENCY_EDGES)?;
        let mut visiting = BTreeSet::new();
        let mut visited = BTreeSet::new();
        for id in nodes.keys() {
            validate_lock_acyclic(id, &nodes, &mut visiting, &mut visited, 0)?;
        }
        Ok(())
    }
}

pub fn trait_artifact_sha256(
    artifact: &TraitEnvironmentArtifact,
) -> Result<String, TraitEnvironmentError> {
    Ok(format!(
        "{:x}",
        Sha256::digest(artifact.to_canonical_json()?)
    ))
}

pub fn resolve_trait_artifact_graph(
    lock: &PackageResolutionLock,
    artifacts: &[TraitEnvironmentArtifact],
) -> Result<Vec<TraitEnvironmentArtifact>, TraitEnvironmentError> {
    lock.validate()?;
    let mut artifacts_by_package = std::collections::BTreeMap::new();
    for artifact in artifacts {
        artifact.validate()?;
        let id = artifact.package.canonical_id();
        if artifacts_by_package.insert(id.clone(), artifact).is_some() {
            return Err(TraitEnvironmentError::PackageConflict(id));
        }
    }
    let nodes = lock
        .packages
        .iter()
        .map(|node| (node.identity.canonical_id(), node))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut ordered_ids = Vec::new();
    let mut visited = BTreeSet::new();
    let mut roots = lock
        .direct_dependencies
        .iter()
        .map(|edge| edge.package_id.as_str())
        .collect::<Vec<_>>();
    roots.sort_unstable();
    for root in roots {
        append_lock_topological(root, &nodes, &mut visited, &mut ordered_ids);
    }
    let mut resolved = Vec::new();
    for id in ordered_ids {
        let node = nodes
            .get(id.as_str())
            .expect("validated lock node must exist");
        let artifact = artifacts_by_package
            .get(id.as_str())
            .copied()
            .ok_or_else(|| {
                use crate::stdlib::v3::{PROFILE_HOST_ID, PROFILE_PLATFORM_ID};
                if graphics_profile_abi(&node.identity.name).is_some() {
                    for artifact in artifacts {
                        let actual = &artifact.package;
                        if actual.source_identity != node.identity.source_identity
                            || actual.resolved_version != node.identity.resolved_version
                        {
                            continue;
                        }
                        let (condition, expected, actual) = if actual.name == node.identity.name {
                            (
                                "checksum",
                                &node.identity.checksum_sha256,
                                &actual.checksum_sha256,
                            )
                        } else if actual.checksum_sha256 == node.identity.checksum_sha256 {
                            ("identity", &node.identity.name, &actual.name)
                        } else {
                            continue;
                        };
                        return TraitEnvironmentError::ProfileArtifactMismatch {
                            package: node.identity.name.clone(),
                            condition,
                            expected: expected.clone(),
                            actual: actual.clone(),
                        };
                    }
                    return TraitEnvironmentError::ProfileArtifactRequired(
                        node.identity.name.clone(),
                    );
                }
                match node.identity.name.as_str() {
                    PROFILE_HOST_ID | PROFILE_PLATFORM_ID => {
                        TraitEnvironmentError::ProfileArtifactRequired(node.identity.name.clone())
                    }
                    _ => TraitEnvironmentError::DependencyMissing(id.clone()),
                }
            })?;
        let actual = trait_artifact_sha256(artifact)?;
        if actual != node.artifact_sha256 {
            if graphics_profile_abi(&node.identity.name).is_some() {
                return Err(TraitEnvironmentError::ProfileArtifactMismatch {
                    package: node.identity.name.clone(),
                    condition: "checksum",
                    expected: node.artifact_sha256.clone(),
                    actual,
                });
            }
            return Err(TraitEnvironmentError::HashMismatch {
                expected: node.artifact_sha256.clone(),
                actual,
            });
        }
        artifact.verified_graphics_profile()?;
        if !artifact.dependency_package_identities.is_empty() {
            let mut reachable = BTreeSet::new();
            let mut traversal = Vec::new();
            append_lock_topological(&id, &nodes, &mut reachable, &mut traversal);
            reachable.remove(&id);
            if let Some(dependency) = artifact
                .dependency_package_identities
                .iter()
                .find(|dep| !reachable.contains(*dep))
            {
                return Err(TraitEnvironmentError::LockInvalid(format!(
                    "artifact dependency is outside its lock edges: {id} -> {dependency}"
                )));
            }
        }
        resolved.push(artifact.clone());
    }
    Ok(resolved)
}

fn validate_lock_acyclic<'a>(
    id: &'a str,
    nodes: &std::collections::BTreeMap<String, &'a ResolvedPackageNode>,
    visiting: &mut BTreeSet<String>,
    visited: &mut BTreeSet<String>,
    depth: usize,
) -> Result<(), TraitEnvironmentError> {
    if depth >= MAX_DEPENDENCY_DEPTH {
        return Err(TraitEnvironmentError::LimitExceeded {
            field: "lock.depth",
            actual: depth.saturating_add(1),
            limit: MAX_DEPENDENCY_DEPTH,
        });
    }
    if visited.contains(id) {
        return Ok(());
    }
    if !visiting.insert(id.to_string()) {
        return Err(TraitEnvironmentError::LockInvalid(format!(
            "dependency cycle at {id}"
        )));
    }
    for dependency in &nodes[id].dependencies {
        validate_lock_acyclic(dependency, nodes, visiting, visited, depth + 1)?;
    }
    visiting.remove(id);
    visited.insert(id.to_string());
    Ok(())
}

fn append_lock_topological(
    id: &str,
    nodes: &std::collections::BTreeMap<String, &ResolvedPackageNode>,
    visited: &mut BTreeSet<String>,
    ordered: &mut Vec<String>,
) {
    if !visited.insert(id.to_string()) {
        return;
    }
    let mut dependencies = nodes[id].dependencies.clone();
    dependencies.sort();
    for dependency in dependencies {
        append_lock_topological(&dependency, nodes, visited, ordered);
    }
    ordered.push(id.to_string());
}

/// Merges dependency artifacts into a single order-independent coherence snapshot.
pub fn merge_trait_environments(
    artifacts: &[TraitEnvironmentArtifact],
) -> Result<TraitEnvironmentSnapshot, TraitEnvironmentError> {
    merge_trait_environments_inner(artifacts, true)
}

fn merge_trait_environments_inner(
    artifacts: &[TraitEnvironmentArtifact],
    validate_dependency_links: bool,
) -> Result<TraitEnvironmentSnapshot, TraitEnvironmentError> {
    let mut by_package = std::collections::BTreeMap::<String, TraitEnvironmentArtifact>::new();
    for artifact in artifacts {
        artifact.validate()?;
        let mut canonical = artifact.clone();
        canonical.canonicalize();
        let package_id = canonical.package.canonical_id();
        match by_package.get(&package_id) {
            Some(existing) if existing == &canonical => continue,
            Some(_) => return Err(TraitEnvironmentError::PackageConflict(package_id)),
            None => {
                by_package.insert(package_id, canonical);
            }
        }
    }

    let mut packages = Vec::new();
    let mut graphics_profiles = BTreeMap::new();
    let mut constructors = std::collections::BTreeMap::new();
    let mut traits = std::collections::BTreeMap::new();
    let mut impls = std::collections::BTreeMap::new();
    for artifact in by_package.values() {
        packages.push(artifact.package.clone());
        if let Some(profile) = artifact.verified_graphics_profile()? {
            if let Some(previous) =
                graphics_profiles.insert(artifact.package.name.clone(), profile.clone())
            {
                if previous.provider != profile.provider {
                    return Err(TraitEnvironmentError::ProfileArtifactMismatch {
                        package: artifact.package.name.clone(),
                        condition: "provider",
                        expected: previous.provider.name().into(),
                        actual: profile.provider.name().into(),
                    });
                }
            }
        }
        for constructor in &artifact.type_constructors {
            insert_consistent(
                &mut constructors,
                constructor.canonical_id(),
                constructor.clone(),
                "type_constructor",
            )?;
        }
        for exported in &artifact.traits {
            insert_consistent(
                &mut traits,
                exported.identity.canonical_id(),
                exported.clone(),
                "trait",
            )?;
        }
        for exported in &artifact.impls {
            validate_orphan(exported)?;
            insert_consistent(
                &mut impls,
                exported.impl_identity.clone(),
                exported.clone(),
                "impl",
            )?;
        }
    }

    let impls = impls.into_values().collect::<Vec<_>>();
    validate_global_overlap(&impls)?;
    for implementation in &impls {
        if let Some(declaration) = traits.get(&implementation.trait_identity.canonical_id()) {
            validate_associated_value_stages(implementation, declaration)?;
        }
    }

    packages.sort();
    let type_constructors = constructors.into_values().collect::<Vec<_>>();
    let traits = traits.into_values().collect::<Vec<_>>();
    let impl_bytes = serde_json::to_vec(&impls)
        .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
    let impl_set_sha256 = format!("{:x}", Sha256::digest(&impl_bytes));
    let environment_inputs = (
        TRAIT_ENVIRONMENT_SCHEMA,
        &packages,
        &type_constructors,
        &traits,
        &impls,
        &impl_set_sha256,
    );
    let public_functions = by_package
        .iter()
        .filter(|(_, artifact)| !artifact.public_functions.is_empty())
        .map(|(package, artifact)| (package, &artifact.public_functions))
        .collect::<Vec<_>>();
    let public_aliases = by_package
        .iter()
        .filter(|(_, artifact)| !artifact.public_function_aliases.is_empty())
        .map(|(package, artifact)| (package, &artifact.public_function_aliases))
        .collect::<Vec<_>>();
    let public_values = by_package
        .iter()
        .filter(|(_, artifact)| !artifact.public_values.is_empty())
        .map(|(package, artifact)| (package, &artifact.public_values))
        .collect::<Vec<_>>();
    let public_value_aliases = by_package
        .iter()
        .filter(|(_, artifact)| !artifact.public_value_aliases.is_empty())
        .map(|(package, artifact)| (package, &artifact.public_value_aliases))
        .collect::<Vec<_>>();
    let type_declarations = by_package
        .iter()
        .filter(|(_, artifact)| {
            !artifact.type_declarations.is_empty() || !artifact.public_type_aliases.is_empty()
        })
        .map(|(package, artifact)| {
            (
                package,
                &artifact.type_declarations,
                &artifact.public_type_aliases,
            )
        })
        .collect::<Vec<_>>();
    let public_trait_aliases = by_package
        .iter()
        .filter(|(_, artifact)| !artifact.public_trait_aliases.is_empty())
        .map(|(package, artifact)| (package, &artifact.public_trait_aliases))
        .collect::<Vec<_>>();
    let environment_payload = if !public_trait_aliases.is_empty() {
        serde_json::to_vec(&(
            environment_inputs,
            public_functions,
            public_aliases,
            public_values,
            public_value_aliases,
            type_declarations,
            public_trait_aliases,
        ))
    } else if !type_declarations.is_empty() {
        serde_json::to_vec(&(
            environment_inputs,
            public_functions,
            public_aliases,
            public_values,
            public_value_aliases,
            type_declarations,
        ))
    } else if !public_value_aliases.is_empty() {
        serde_json::to_vec(&(
            environment_inputs,
            public_functions,
            public_aliases,
            public_values,
            public_value_aliases,
        ))
    } else if !public_values.is_empty() {
        serde_json::to_vec(&(
            environment_inputs,
            public_functions,
            public_aliases,
            public_values,
        ))
    } else if !public_aliases.is_empty() {
        serde_json::to_vec(&(environment_inputs, public_functions, public_aliases))
    } else if public_functions.is_empty() {
        serde_json::to_vec(&environment_inputs)
    } else {
        serde_json::to_vec(&(environment_inputs, public_functions))
    }
    .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
    let mut environment_sha256 = format!("{:x}", Sha256::digest(environment_payload));
    let returned_callables = by_package
        .iter()
        .filter_map(|(package, artifact)| {
            artifact
                .returned_callables
                .as_ref()
                .map(|facts| (package, facts))
        })
        .collect::<Vec<_>>();
    if !returned_callables.is_empty() {
        let bytes = serde_json::to_vec(&(
            "reml.package.returned_callables/1",
            &environment_sha256,
            returned_callables,
        ))
        .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
        environment_sha256 = format!("{:x}", Sha256::digest(bytes));
    }
    let scoped_io_borrows = by_package
        .iter()
        .filter_map(|(package, artifact)| {
            artifact
                .scoped_io_borrows
                .as_ref()
                .map(|facts| (package, facts))
        })
        .collect::<Vec<_>>();
    if !scoped_io_borrows.is_empty() {
        let bytes = serde_json::to_vec(&(
            "reml.package.scoped_io_borrows/1",
            &environment_sha256,
            scoped_io_borrows,
        ))
        .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
        environment_sha256 = format!("{:x}", Sha256::digest(bytes));
    }
    let sync_ownership = by_package
        .iter()
        .filter_map(|(package, artifact)| {
            artifact
                .sync_ownership
                .as_ref()
                .map(|facts| (package, facts))
        })
        .collect::<Vec<_>>();
    if !sync_ownership.is_empty() {
        let bytes = serde_json::to_vec(&(
            "reml.package.sync_ownership/1",
            &environment_sha256,
            sync_ownership,
        ))
        .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
        environment_sha256 = format!("{:x}", Sha256::digest(bytes));
    }
    if !graphics_profiles.is_empty() {
        let bytes = serde_json::to_vec(&(
            "reml.package.graphics_profiles/1",
            &environment_sha256,
            &graphics_profiles,
        ))
        .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
        environment_sha256 = format!("{:x}", Sha256::digest(bytes));
    }
    let snapshot = TraitEnvironmentSnapshot {
        schema: TRAIT_ENVIRONMENT_SCHEMA.into(),
        packages,
        graphics_profiles,
        type_constructors,
        traits,
        impls,
        impl_set_sha256,
        environment_sha256,
    };

    if validate_dependency_links {
        for artifact in by_package.values() {
            if artifact.dependency_environment_sha256.is_none() {
                if !artifact.dependency_impl_identities.is_empty()
                    || !artifact.dependency_package_identities.is_empty()
                {
                    return Err(TraitEnvironmentError::DependencyMissing(
                        "dependency identities require an environment hash".into(),
                    ));
                }
                continue;
            }
            let declared_packages = artifact
                .dependency_package_identities
                .iter()
                .cloned()
                .collect::<BTreeSet<_>>();
            let dependencies = declared_packages
                .iter()
                .map(|package_id| {
                    by_package
                        .get(package_id)
                        .cloned()
                        .ok_or_else(|| TraitEnvironmentError::DependencyMissing(package_id.clone()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            for (kind, aliases) in [
                ("function", &artifact.public_function_aliases),
                ("value", &artifact.public_value_aliases),
                ("type", &artifact.public_type_aliases),
                ("trait", &artifact.public_trait_aliases),
            ] {
                for alias in aliases {
                    let Some(package) = &alias.definition_package_id else {
                        continue;
                    };
                    if package == BUILTIN_DEFINITION_PACKAGE {
                        continue;
                    }
                    let origin = &by_package[package];
                    let matches = |module_path: &str, name: &str| {
                        module_path == alias.definition_module_path && name == alias.definition_name
                    };
                    let resolved = match kind {
                        "function" => origin
                            .public_functions
                            .iter()
                            .any(|item| matches(&item.module_path, &item.name)),
                        "value" => origin
                            .public_values
                            .iter()
                            .any(|item| matches(&item.module_path, &item.name)),
                        "trait" => origin.traits.iter().any(|item| {
                            item.visibility == "public"
                                && matches(
                                    &item.identity.module_path,
                                    &item.identity.declaration_name,
                                )
                        }),
                        _ => origin
                            .type_declarations
                            .iter()
                            .any(|item| item.is_public && matches(&item.module_path, &item.name)),
                    } || crate::stdlib::v3::provider_members(&origin.package.name)
                        .iter()
                        .any(|member| {
                            use crate::stdlib::StdlibCategory;
                            matches!(
                                (kind, member.category),
                                ("function", StdlibCategory::Value)
                                    | ("type", StdlibCategory::Type)
                            ) && matches(&member.module_path, &member.name)
                        });
                    if !resolved {
                        return Err(TraitEnvironmentError::DependencyMissing(format!(
                            "public {kind} reexport target: {package}::{}::{}",
                            alias.definition_module_path, alias.definition_name,
                        )));
                    }
                }
            }
            let dependency_snapshot = merge_trait_environments_inner(&dependencies, false)?;
            for (name, identity) in artifact
                .public_functions
                .iter()
                .flat_map(|function| &function.trait_bindings)
            {
                if identity.definition_package != artifact.package
                    && !dependency_snapshot
                        .traits
                        .iter()
                        .any(|export| export.identity == *identity)
                {
                    return Err(TraitEnvironmentError::DependencyMissing(format!(
                        "public function trait binding: {name}: {}",
                        identity.canonical_id(),
                    )));
                }
            }
            let expected_hash = artifact
                .dependency_environment_sha256
                .as_deref()
                .unwrap_or_default();
            if expected_hash != dependency_snapshot.environment_sha256 {
                return Err(TraitEnvironmentError::HashMismatch {
                    expected: expected_hash.into(),
                    actual: dependency_snapshot.environment_sha256,
                });
            }
            let dependency_impls = dependency_snapshot
                .impls
                .iter()
                .map(|exported| exported.impl_identity.as_str())
                .collect::<BTreeSet<_>>();
            for impl_identity in &artifact.dependency_impl_identities {
                if !dependency_impls.contains(impl_identity.as_str()) {
                    return Err(TraitEnvironmentError::DependencyMissing(
                        impl_identity.clone(),
                    ));
                }
            }
        }
    }

    Ok(snapshot)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum HeadBucketKey {
    Constructor {
        identity: Option<String>,
        name: String,
    },
    Structural {
        shape: String,
        labels: Vec<String>,
        constants: Vec<String>,
    },
    QuantifiedFunction {
        arity: usize,
        labels: Vec<String>,
        requires_unsafe: bool,
    },
}

fn head_bucket_key(pattern: &CanonicalTypePattern) -> Option<HeadBucketKey> {
    match pattern {
        CanonicalTypePattern::Generic { .. } | CanonicalTypePattern::Bound { .. } => None,
        CanonicalTypePattern::Constructor { name, identity, .. } => {
            Some(HeadBucketKey::Constructor {
                identity: identity.as_ref().map(TypeConstructorIdentity::canonical_id),
                name: name.clone(),
            })
        }
        CanonicalTypePattern::Structural {
            shape,
            labels,
            constants,
            ..
        } => Some(HeadBucketKey::Structural {
            shape: shape.clone(),
            labels: labels.clone(),
            constants: constants.clone(),
        }),
        CanonicalTypePattern::QuantifiedFunction {
            arity,
            labels,
            requires_unsafe,
            ..
        } => Some(HeadBucketKey::QuantifiedFunction {
            arity: *arity,
            labels: labels.clone(),
            requires_unsafe: *requires_unsafe,
        }),
    }
}

fn validate_global_overlap(impls: &[ImplExport]) -> Result<(), TraitEnvironmentError> {
    type Buckets<'a> = (
        Vec<&'a ImplExport>,
        std::collections::BTreeMap<HeadBucketKey, Vec<&'a ImplExport>>,
    );
    let mut by_trait = std::collections::BTreeMap::<TraitIdentity, Buckets<'_>>::new();
    for exported in impls {
        let (wildcards, concrete) = by_trait.entry(exported.trait_identity.clone()).or_default();
        match head_bucket_key(&exported.input_patterns[0]) {
            Some(key) => concrete.entry(key).or_default().push(exported),
            None => wildcards.push(exported),
        }
    }
    for (wildcards, concrete) in by_trait.into_values() {
        validate_overlap_pairs(&wildcards)?;
        for wildcard in &wildcards {
            for exported in concrete.values().flatten() {
                validate_overlap_pair(wildcard, exported)?;
            }
        }
        for bucket in concrete.into_values() {
            validate_overlap_pairs(&bucket)?;
        }
    }
    Ok(())
}

fn validate_overlap_pairs(impls: &[&ImplExport]) -> Result<(), TraitEnvironmentError> {
    for left_index in 0..impls.len() {
        for right in &impls[left_index + 1..] {
            validate_overlap_pair(impls[left_index], right)?;
        }
    }
    Ok(())
}

fn validate_overlap_pair(
    left: &ImplExport,
    right: &ImplExport,
) -> Result<(), TraitEnvironmentError> {
    if impl_heads_overlap(left, right) {
        Err(TraitEnvironmentError::Overlap {
            left: left.impl_identity.clone(),
            right: right.impl_identity.clone(),
        })
    } else {
        Ok(())
    }
}

fn insert_consistent<T: PartialEq>(
    entries: &mut std::collections::BTreeMap<String, T>,
    identity: String,
    value: T,
    kind: &'static str,
) -> Result<(), TraitEnvironmentError> {
    match entries.get(&identity) {
        Some(existing) if existing == &value => Ok(()),
        Some(_) => Err(TraitEnvironmentError::DuplicateIdentity { kind, identity }),
        None => {
            entries.insert(identity, value);
            Ok(())
        }
    }
}

fn validate_orphan(exported: &ImplExport) -> Result<(), TraitEnvironmentError> {
    if exported.trait_identity.definition_package == exported.definition_package {
        return Ok(());
    }
    validate_foreign_impl_inputs(&exported.input_patterns, |_, identity| {
        identity.is_some_and(|constructor| {
            constructor.definition_package == exported.definition_package
        })
    })
    .map_err(|reason| {
        let detail = match reason {
            ForeignImplOwnershipError::NoLocalConstructor => {
                "has foreign trait and no local outer constructor"
            }
            ForeignImplOwnershipError::UncoveredGeneric => {
                "has uncovered generic input before the first local constructor"
            }
        };
        TraitEnvironmentError::OrphanViolation(format!("{} {detail}", exported.impl_identity))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForeignImplOwnershipError {
    NoLocalConstructor,
    UncoveredGeneric,
}

/// `Self` から明示型引数へ順に調べ、外部トレイトの実装に必要な所有条件を検証する。
pub fn validate_foreign_impl_inputs<'a>(
    inputs: impl IntoIterator<Item = &'a CanonicalTypePattern>,
    is_local: impl Fn(&str, Option<&TypeConstructorIdentity>) -> bool,
) -> Result<(), ForeignImplOwnershipError> {
    let mut uncovered = false;
    for input in inputs {
        if let CanonicalTypePattern::Constructor { name, identity, .. } = input {
            if is_local(name, identity.as_ref()) {
                return if uncovered {
                    Err(ForeignImplOwnershipError::UncoveredGeneric)
                } else {
                    Ok(())
                };
            }
        }
        uncovered |= pattern_contains_any_generic(input);
    }
    Err(ForeignImplOwnershipError::NoLocalConstructor)
}

fn pattern_contains_any_generic(pattern: &CanonicalTypePattern) -> bool {
    matches!(pattern, CanonicalTypePattern::Generic { .. })
        || pattern.children().iter().any(pattern_contains_any_generic)
}

fn impl_heads_overlap(left: &ImplExport, right: &ImplExport) -> bool {
    if left.trait_identity != right.trait_identity
        || left.explicit_arguments.len() != right.explicit_arguments.len()
    {
        return false;
    }
    let mut substitutions = std::collections::BTreeMap::new();
    left.input_patterns
        .iter()
        .zip(&right.input_patterns)
        .all(|(left, right)| {
            unify_type_patterns(
                ScopedTypePattern::new("left", left.clone()),
                ScopedTypePattern::new("right", right.clone()),
                &mut substitutions,
            )
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ScopedTypePattern {
    scope: &'static str,
    pattern: CanonicalTypePattern,
}

impl ScopedTypePattern {
    fn new(scope: &'static str, pattern: CanonicalTypePattern) -> Self {
        Self { scope, pattern }
    }

    fn variable_key(&self) -> Option<String> {
        match self.pattern {
            CanonicalTypePattern::Generic { index } => Some(format!("{}:{index}", self.scope)),
            _ => None,
        }
    }
}

fn unify_type_patterns(
    left: ScopedTypePattern,
    right: ScopedTypePattern,
    substitutions: &mut std::collections::BTreeMap<String, ScopedTypePattern>,
) -> bool {
    let left = resolve_type_pattern(left, substitutions);
    let right = resolve_type_pattern(right, substitutions);
    if let (Some(left_key), Some(right_key)) = (left.variable_key(), right.variable_key()) {
        if left_key == right_key {
            return true;
        }
    }
    if let Some(variable) = left.variable_key() {
        if right.pattern.has_open_binder()
            || pattern_contains_variable(&right, &variable, substitutions)
        {
            return false;
        }
        substitutions.insert(variable, right);
        return true;
    }
    if let Some(variable) = right.variable_key() {
        if left.pattern.has_open_binder()
            || pattern_contains_variable(&left, &variable, substitutions)
        {
            return false;
        }
        substitutions.insert(variable, left);
        return true;
    }
    let mut unify_arguments = |left_arguments: Vec<_>, right_arguments: Vec<_>| {
        left_arguments.len() == right_arguments.len()
            && left_arguments
                .into_iter()
                .zip(right_arguments)
                .all(|(lhs, rhs)| {
                    unify_type_patterns(
                        ScopedTypePattern::new(left.scope, lhs),
                        ScopedTypePattern::new(right.scope, rhs),
                        substitutions,
                    )
                })
    };
    match (left.pattern, right.pattern) {
        (
            CanonicalTypePattern::Bound {
                depth: left_depth,
                index: left_index,
            },
            CanonicalTypePattern::Bound {
                depth: right_depth,
                index: right_index,
            },
        ) => left_depth == right_depth && left_index == right_index,
        (
            CanonicalTypePattern::QuantifiedFunction {
                arity: left_arity,
                labels: left_labels,
                arguments: left_arguments,
                requires_unsafe: left_safety,
            },
            CanonicalTypePattern::QuantifiedFunction {
                arity: right_arity,
                labels: right_labels,
                arguments: right_arguments,
                requires_unsafe: right_safety,
            },
        ) => {
            left_arity == right_arity
                && left_labels == right_labels
                && left_safety == right_safety
                && unify_arguments(left_arguments, right_arguments)
        }
        (
            CanonicalTypePattern::Constructor {
                name: left_name,
                identity: left_identity,
                arguments: left_arguments,
            },
            CanonicalTypePattern::Constructor {
                name: right_name,
                identity: right_identity,
                arguments: right_arguments,
            },
        ) => {
            let same_constructor = match (&left_identity, &right_identity) {
                (Some(left), Some(right)) => left == right,
                (None, None) => left_name == right_name,
                _ => false,
            };
            same_constructor && unify_arguments(left_arguments, right_arguments)
        }
        (
            CanonicalTypePattern::Structural {
                shape: left_shape,
                labels: left_labels,
                constants: left_constants,
                arguments: left_arguments,
            },
            CanonicalTypePattern::Structural {
                shape: right_shape,
                labels: right_labels,
                constants: right_constants,
                arguments: right_arguments,
            },
        ) => {
            left_shape == right_shape
                && left_labels == right_labels
                && left_constants == right_constants
                && unify_arguments(left_arguments, right_arguments)
        }
        _ => false,
    }
}

fn pattern_contains_variable(
    pattern: &ScopedTypePattern,
    variable: &str,
    substitutions: &std::collections::BTreeMap<String, ScopedTypePattern>,
) -> bool {
    let pattern = resolve_type_pattern(pattern.clone(), substitutions);
    if pattern.variable_key().as_deref() == Some(variable) {
        return true;
    }
    pattern.pattern.children().iter().any(|child| {
        pattern_contains_variable(
            &ScopedTypePattern::new(pattern.scope, child.clone()),
            variable,
            substitutions,
        )
    })
}

fn resolve_type_pattern(
    mut pattern: ScopedTypePattern,
    substitutions: &std::collections::BTreeMap<String, ScopedTypePattern>,
) -> ScopedTypePattern {
    let mut seen = BTreeSet::new();
    while let Some(variable) = pattern.variable_key() {
        if !seen.insert(variable.clone()) {
            break;
        }
        let Some(resolved) = substitutions.get(&variable) else {
            break;
        };
        pattern = resolved.clone();
    }
    pattern
}

impl fmt::Display for TraitEnvironmentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Self::ProfileArtifactRequired(package) = self {
            return write!(
                formatter,
                "{}: 依存パッケージ `{package}` の成果物を依存ロックとともに指定してください。",
                self.diagnostic_code(),
            );
        }
        if let Self::ProfileArtifactMismatch {
            package,
            condition,
            expected,
            actual,
        } = self
        {
            return write!(
                formatter,
                "{}: パッケージ `{package}` の {condition} が一致しません（要求 `{expected}`、実際 `{actual}`）。",
                self.diagnostic_code(),
            );
        }
        if let Self::EffectRowMismatch { item, reason } = self {
            return write!(
                formatter,
                "{}: 項目 `{item}` の依存成果物を再ビルドしてください。{reason}",
                self.diagnostic_code(),
            );
        }
        write!(formatter, "{}: {self:?}", self.diagnostic_code())
    }
}

impl std::error::Error for TraitEnvironmentError {}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct PackageIdentity {
    pub name: String,
    pub resolved_version: String,
    pub source_identity: String,
    pub checksum_sha256: String,
}

impl PackageIdentity {
    /// 言語と標準ライブラリの定義元。どのパッケージの成果物でも同じ値になる。
    pub fn language() -> Self {
        Self {
            name: "reml-language".into(),
            resolved_version: "1".into(),
            source_identity: "builtin:language.prelude".into(),
            checksum_sha256: "0".repeat(64),
        }
    }

    pub fn canonical_id(&self) -> String {
        format!(
            "{}@{}#{}:{}",
            self.name, self.resolved_version, self.source_identity, self.checksum_sha256
        )
    }

    fn validate(&self) -> Result<(), TraitEnvironmentError> {
        if self.name.is_empty()
            || self.resolved_version.is_empty()
            || self.source_identity.is_empty()
        {
            return Err(TraitEnvironmentError::InvalidPackageIdentity(
                "name, resolved_version, source_identityは非空である必要がある".into(),
            ));
        }
        if !valid_sha256(&self.checksum_sha256) {
            return Err(TraitEnvironmentError::InvalidPackageIdentity(
                "checksum_sha256は64桁の小文字16進数である必要がある".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct TraitIdentity {
    pub definition_package: PackageIdentity,
    pub module_path: String,
    pub declaration_name: String,
    pub declaration_id: String,
    pub schema_version: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct TypeConstructorIdentity {
    pub definition_package: PackageIdentity,
    pub module_path: String,
    pub declaration_name: String,
    pub declaration_id: String,
    pub arity: usize,
    pub kind: String,
}

impl TypeConstructorIdentity {
    pub fn canonical_id(&self) -> String {
        format!(
            "{}::{}::{}#{}@{}:{}",
            self.definition_package.canonical_id(),
            self.module_path,
            self.declaration_name,
            self.declaration_id,
            self.arity,
            self.kind
        )
    }
}

impl TraitIdentity {
    /// 成果物の前提条件で使う、言語組み込みの構造制約。
    pub fn immutable_marker() -> Self {
        Self::prelude_marker("Immutable")
    }

    /// 成果物の前提条件で使う、所有参照の共有を許す組み込み制約。
    pub fn shareable_marker() -> Self {
        Self::prelude_marker("Shareable")
    }

    /// 成果物の前提条件で使う、キー比較の組み込み制約。
    pub fn collection_key_marker() -> Self {
        Self::prelude_marker("CollectionKey")
    }

    /// 成果物の前提条件で使う、C ポインタの先を読み書きできる値の組み込み制約。
    pub fn c_value_marker() -> Self {
        Self::prelude_marker("CValue")
    }

    /// 成果物の前提条件で使う、C ポインタの先をアトミックに読み書きできる値の組み込み制約。
    pub fn atomic_value_marker() -> Self {
        Self::prelude_marker("AtomicValue")
    }

    /// 成果物の前提条件で使う、C ポインタの先でアトミックに計算できる整数の組み込み制約。
    pub fn atomic_integer_marker() -> Self {
        Self::prelude_marker("AtomicInteger")
    }

    /// 成果物の前提条件で使う、C に預けたまま何度も読める値の組み込み制約。
    pub fn held_value_marker() -> Self {
        Self::prelude_marker("HeldValue")
    }

    /// 算術演算子に対応する標準トレイト。成果物はこれを宣言できないが、実装はできる。
    pub fn operator(name: &str) -> Self {
        Self {
            module_path: "std.prelude".into(),
            declaration_id: format!("std.prelude::{name}"),
            ..Self::prelude_marker(name)
        }
    }

    fn prelude_marker(name: &str) -> Self {
        Self {
            definition_package: PackageIdentity::language(),
            module_path: "language.prelude".into(),
            declaration_name: name.into(),
            declaration_id: format!("language.prelude::{name}"),
            schema_version: 1,
        }
    }

    pub fn canonical_id(&self) -> String {
        format!(
            "{}::{}::{}#{}@{}",
            self.definition_package.canonical_id(),
            self.module_path,
            self.declaration_name,
            self.declaration_id,
            self.schema_version
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TraitItemExport {
    pub slot_id: String,
    pub kind: String,
    pub name: String,
    pub signature: String,
    pub has_default: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameter_defaults: BTreeMap<usize, TraitParameterDefaultExport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub associated_contract: Option<TraitAssociatedItemContract>,
}

/// トレイト宣言の既定式を、同じパッケージの検査済みコードで評価する。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TraitParameterDefaultExport {
    pub inputs: Vec<usize>,
    pub function: PackageFunctionExport,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TraitAssociatedItemContract {
    Const {
        ty: CanonicalTypePattern,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        comptime: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        default_implementation_symbol: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        default_comptime_value: Option<PackageComptimeValue>,
    },
    Type {
        bounds: Vec<TraitAssociatedTypeBound>,
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<CanonicalTypePattern>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct TraitAssociatedTypeBound {
    pub trait_identity: TraitIdentity,
    pub arguments: Vec<CanonicalTypePattern>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TraitExport {
    pub identity: TraitIdentity,
    pub visibility: String,
    #[serde(default, skip_serializing_if = "TypeSyntaxVersion::is_legacy")]
    pub type_syntax: TypeSyntaxVersion,
    pub generic_parameters: Vec<String>,
    pub requirements: Vec<CanonicalGoal>,
    /// メソッドの `where` に書いた名前が、宣言したモジュールで指すトレイト。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trait_bindings: BTreeMap<String, TraitIdentity>,
    pub items: Vec<TraitItemExport>,
}

/// 文字列で保存した宣言中の `(T)` の解釈。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TypeSyntaxVersion {
    /// 版を記録する前の成果物では、コンマを省略した1要素タプル。
    #[default]
    LegacyTuple,
    /// 括弧によるグループ化。1要素タプルにはコンマを付ける。
    Grouped,
}

impl TypeSyntaxVersion {
    fn is_legacy(&self) -> bool {
        *self == Self::LegacyTuple
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct CanonicalGoal {
    pub trait_identity: TraitIdentity,
    pub self_type: String,
    pub explicit_arguments: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ImplExport {
    pub impl_identity: String,
    pub definition_package: PackageIdentity,
    pub module_path: String,
    pub trait_identity: TraitIdentity,
    pub self_type: String,
    pub explicit_arguments: Vec<String>,
    /// Semantic representation of an impl head taken directly from the frontend AST.
    /// Coherence checks must use the structure and must not reparse display strings such as `self_type`.
    pub input_patterns: Vec<CanonicalTypePattern>,
    pub generic_parameters: Vec<String>,
    pub requirements: Vec<ImplRequirementExport>,
    pub item_implementations: Vec<TraitItemImplementation>,
}

/// Structured obligation for recursively proving conditional impls.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ImplRequirementExport {
    pub goal: CanonicalGoal,
    pub input_patterns: Vec<CanonicalTypePattern>,
}

/// Structured type pattern that preserves impl heads across package boundaries.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CanonicalTypePattern {
    Generic {
        index: usize,
    },
    /// 関数型が束縛する型変数。深さは最も内側の量化から数える。
    Bound {
        depth: usize,
        index: usize,
    },
    QuantifiedFunction {
        arity: usize,
        labels: Vec<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        requires_unsafe: bool,
        /// 引数型に続けて戻り値の型を格納する。
        arguments: Vec<CanonicalTypePattern>,
    },
    Constructor {
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        identity: Option<TypeConstructorIdentity>,
        arguments: Vec<CanonicalTypePattern>,
    },
    Structural {
        shape: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        labels: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        constants: Vec<String>,
        arguments: Vec<CanonicalTypePattern>,
    },
}

impl CanonicalTypePattern {
    fn children(&self) -> &[Self] {
        match self {
            Self::Generic { .. } | Self::Bound { .. } => &[],
            Self::QuantifiedFunction { arguments, .. }
            | Self::Constructor { arguments, .. }
            | Self::Structural { arguments, .. } => arguments,
        }
    }

    /// パターンの外にある関数型の束縛子を参照しているか。
    pub fn has_open_binder(&self) -> bool {
        fn visit(pattern: &CanonicalTypePattern, nested: usize) -> bool {
            match pattern {
                CanonicalTypePattern::Bound { depth, .. } => *depth >= nested,
                _ => {
                    let nested = nested
                        + usize::from(matches!(
                            pattern,
                            CanonicalTypePattern::QuantifiedFunction { .. }
                        ));
                    pattern.children().iter().any(|child| visit(child, nested))
                }
            }
        }
        visit(self, 0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct TraitItemImplementation {
    pub slot_id: String,
    pub kind: String,
    pub item_name: String,
    pub implementation_symbol: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub associated_type_value: Option<CanonicalTypePattern>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comptime_value: Option<PackageComptimeValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ImplCodegenFingerprint {
    pub impl_identity: String,
    pub item_slot_id: String,
    pub implementation_sha256: String,
}

/// Records which proof each obligation at a call site uses.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ObligationProofBinding {
    pub owner_identity: String,
    pub obligation_slot_id: String,
    pub proof_id: String,
    pub goal: CanonicalGoal,
    pub impl_identity: String,
}

/// 型に固有の `impl` で定義した公開項目の所属。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageMethod {
    /// 同じモジュールで宣言した公開型の名前。型引数は含めない。
    pub owner: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_prop: bool,
}

/// A public function interface in a package's verified environment.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageFunctionExport {
    pub module_path: String,
    pub name: String,
    /// 型に固有の `impl` で定義した項目では、所有する型と、ソース上の名前。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<PackageMethod>,
    pub signature: String,
    #[serde(default, skip_serializing_if = "TypeSyntaxVersion::is_legacy")]
    pub type_syntax: TypeSyntaxVersion,
    /// 署名中のトレイト名と、定義元で解決した宣言の対応。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trait_bindings: BTreeMap<String, TraitIdentity>,
    /// 複数ソースを結合した関数に、パッケージの名前空間を付ける前の名前。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    /// 呼び出しの効果を確定できたか。旧成果物にはこの情報がない。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects_complete: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_effects: Option<reml_analysis_model::effect_row::CallableEffectRow>,
    /// 既定式を定義元で実行する仮引数の位置と、その式の効果。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub default_effects: BTreeMap<usize, Vec<String>>,
    /// 既定式の効果を確定できたかを、仮引数の位置ごとに保持する。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub default_effects_complete: BTreeMap<usize, bool>,
    /// 既定式が参照する仮引数の位置を、宣言順に保持する。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub default_inputs: BTreeMap<usize, Vec<usize>>,
    /// 本体が受け取るトレイト辞書の順序と判別値。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dictionaries: Vec<PackageDictionaryParameter>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub default_dictionaries: BTreeMap<usize, Vec<PackageDictionaryParameter>>,
}

/// 公開関数が返した値を呼び出したときの情報と、その情報を検査した実行コード。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageReturnedCallables {
    pub code_sha256: String,
    pub functions: Vec<PackageReturnedCallable>,
}

/// スコープ付きI/Oの借用の流れと、検査した実行コード。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageScopedIoBorrows {
    pub code_sha256: String,
    pub functions: Vec<PackageScopedIoFunction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageScopedIoFunction {
    pub module_path: String,
    pub name: String,
    pub arity: usize,
    /// キーのない引数は未確認。キーに対応するパス集合は、戻り値に借用が現れる位置。
    pub arguments: BTreeMap<usize, BTreeSet<Vec<ScopedIoBorrowProjection>>>,
}

/// 配布する多相関数が複製を必要とする型変数と、検査した実行コード。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageSyncOwnership {
    pub code_sha256: String,
    pub functions: Vec<PackageSyncOwnershipFunction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageSyncOwnershipFunction {
    pub module_path: String,
    pub name: String,
    pub parameter_types: Vec<String>,
    pub copy_required: BTreeSet<String>,
    /// 直接の値を2回以上使うため、ファイルを渡せない型変数。
    pub file_reused: BTreeSet<String>,
}

impl PackageSyncOwnership {
    fn validate(&self, public: &BTreeSet<(&String, &String)>) -> Result<(), TraitEnvironmentError> {
        check_limit(
            "sync_ownership.functions",
            self.functions.len(),
            MAX_IMPL_EXPORTS,
        )?;
        if !valid_sha256(&self.code_sha256) || self.functions.is_empty() {
            return Err(TraitEnvironmentError::InvalidPackageIdentity(
                "invalid synchronization ownership contract".into(),
            ));
        }
        let mut seen = BTreeSet::new();
        for function in &self.functions {
            let key = (&function.module_path, &function.name);
            if !public.contains(&key)
                || !seen.insert(key)
                || function
                    .parameter_types
                    .iter()
                    .any(|ty| ty.trim().is_empty())
                || function
                    .copy_required
                    .iter()
                    .chain(&function.file_reused)
                    .any(|variable| {
                        !variable.strip_prefix("'t").is_some_and(|id| {
                            !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())
                        })
                    })
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid synchronization ownership contract: {}.{}",
                    key.0, key.1,
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum ScopedIoBorrowProjection {
    IteratorSource,
    Field(String),
    Element(usize),
    Variant(String, usize),
}

impl PackageScopedIoBorrows {
    fn validate(&self, public: &BTreeSet<(&String, &String)>) -> Result<(), TraitEnvironmentError> {
        check_limit(
            "scoped_io_borrows.functions",
            self.functions.len(),
            MAX_IMPL_EXPORTS,
        )?;
        if !valid_sha256(&self.code_sha256) || self.functions.is_empty() {
            return Err(TraitEnvironmentError::InvalidPackageIdentity(
                "invalid scoped I/O borrow contract".into(),
            ));
        }
        let mut seen = BTreeSet::new();
        for function in &self.functions {
            let key = (&function.module_path, &function.name);
            if !public.contains(&key)
                || !seen.insert(key)
                || function.arguments.is_empty()
                || function
                    .arguments
                    .keys()
                    .any(|index| *index >= function.arity)
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid scoped I/O borrow contract: {}.{}",
                    key.0, key.1,
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageReturnedCallable {
    pub module_path: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub effects: BTreeSet<String>,
    pub effects_complete: bool,
    pub allocation: reml_mir::MirAllocationSummary,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub expect_callees: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub latent_run_effects: BTreeSet<String>,
    pub generalizable: bool,
}

impl PackageReturnedCallables {
    fn validate(
        &self,
        public_functions: &[PackageFunctionExport],
    ) -> Result<(), TraitEnvironmentError> {
        check_limit(
            "returned_callables.functions",
            self.functions.len(),
            MAX_IMPL_EXPORTS,
        )?;
        if !valid_sha256(&self.code_sha256) || self.functions.is_empty() {
            return Err(TraitEnvironmentError::InvalidPackageIdentity(
                "invalid returned callable contract".into(),
            ));
        }
        let public = public_functions
            .iter()
            .map(|function| ((&function.module_path, &function.name), function))
            .collect::<BTreeMap<_, _>>();
        let mut seen = BTreeSet::new();
        for facts in &self.functions {
            let path = (&facts.module_path, &facts.name);
            let valid_function = public.get(&path).is_some_and(|function| {
                let row = function.resolved_call_effects();
                !facts.generalizable
                    || (row.complete && row.effects.is_empty() && function.dictionaries.is_empty())
            });
            let empty_label = facts
                .effects
                .iter()
                .chain(&facts.expect_callees)
                .chain(&facts.latent_run_effects)
                .any(String::is_empty);
            if !valid_function || !seen.insert(path) || empty_label {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid returned callable contract: {}.{}",
                    facts.module_path, facts.name,
                )));
            }
        }
        Ok(())
    }
}

/// 定義元の実行コードに渡すトレイト辞書の引数。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageDictionaryParameter {
    pub name: String,
    pub trait_module: String,
    pub trait_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trait_package: Option<String>,
    pub trait_arguments: Vec<String>,
    pub target_ty: String,
    pub param_index: usize,
    /// 定義元の実装IDを辞書内の判別値へ対応付ける。
    pub implementation_tags: BTreeMap<String, i64>,
}

impl PackageDictionaryParameter {
    fn is_valid(&self) -> bool {
        let tags = self.implementation_tags.values().collect::<BTreeSet<_>>();
        !self.name.is_empty()
            && !self.trait_name.is_empty()
            && self
                .trait_package
                .as_ref()
                .is_none_or(|package| !package.is_empty())
            && !self.trait_module.is_empty()
            && !self.target_ty.is_empty()
            && !self.implementation_tags.keys().any(String::is_empty)
            && tags.len() == self.implementation_tags.len()
            && tags.iter().all(|tag| **tag >= 0)
    }
}

impl PackageMethod {
    /// 実行コードの名前 `impl__型__項目` と所属が一致するか調べる。
    fn matches_code_name(&self, code_name: &str) -> bool {
        !self.name.is_empty()
            && code_name
                .strip_prefix("impl__")
                .and_then(|rest| rest.strip_suffix(&self.name))
                .and_then(|rest| rest.strip_suffix("__"))
                .is_some_and(|target| target.split('<').next() == Some(self.owner.as_str()))
    }
}

impl PackageFunctionExport {
    pub fn code_name(&self) -> &str {
        self.linked_name.as_deref().unwrap_or(&self.name)
    }

    pub fn resolved_call_effects(&self) -> reml_analysis_model::effect_row::CallableEffectRow {
        self.call_effects.clone().unwrap_or_else(|| {
            reml_analysis_model::effect_row::CallableEffectRow::new(
                self.effects.clone(),
                self.effects_complete == Some(true),
            )
        })
    }

    fn validate_call_effects(
        &self,
        item: impl FnOnce() -> String,
    ) -> Result<(), TraitEnvironmentError> {
        if let Some(row) = &self.call_effects {
            let legacy = (self.effects_complete.is_some() || !self.effects.is_empty())
                .then_some(self.effects.as_slice());
            row.validate_projection(legacy, self.effects_complete)
                .map_err(|reason| TraitEnvironmentError::EffectRowMismatch {
                    item: item(),
                    reason,
                })?;
        }
        Ok(())
    }
}

/// ソースの識別子と衝突しない、既定式の実行コード名を得る。
pub fn package_default_code_name(function: &str, position: usize) -> String {
    format!("{function}$default${position}")
}

/// パッケージの公開値と、その値を初期化する実行コードへの参照。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageValueExport {
    pub module_path: String,
    pub name: String,
    pub type_annotation: String,
    #[serde(default, skip_serializing_if = "TypeSyntaxVersion::is_legacy")]
    pub type_syntax: TypeSyntaxVersion,
    /// 宣言元の型検査で確定したコンパイル時のデータ。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comptime_value: Option<PackageComptimeValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub type_parameters: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    /// 関数値を呼び出すときの効果を確定できたか。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects_complete: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_effects: Option<reml_analysis_model::effect_row::CallableEffectRow>,
}

/// パッケージ間で受け渡せる、評価済みの値の表現。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum PackageComptimeValue {
    Unit,
    Bool(bool),
    Integer(String),
    Float([u8; 8]),
    Char(char),
    Str(String),
    Bytes(Vec<u8>),
    Array(Vec<Self>),
    Tuple(Vec<Self>),
    Record(BTreeMap<String, Self>),
}

impl PackageComptimeValue {
    fn validate(&self, depth: usize, nodes: &mut usize) -> Result<(), TraitEnvironmentError> {
        check_limit(
            "public_value.comptime_value.depth",
            depth,
            MAX_TYPE_PATTERN_DEPTH,
        )?;
        *nodes += 1;
        check_limit(
            "public_value.comptime_value.nodes",
            *nodes,
            MAX_TYPE_PATTERN_NODES,
        )?;
        match self {
            Self::Integer(value)
                if value
                    .parse::<i128>()
                    .ok()
                    .is_none_or(|integer| integer.to_string() != *value) =>
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(
                    "コンパイル時の整数値は正準10進数で記録してください".into(),
                ));
            }
            Self::Float(value) if !f64::from_be_bytes(*value).is_finite() => {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(
                    "非有限のコンパイル時浮動小数点値は成果物に記録できません".into(),
                ));
            }
            Self::Array(values) | Self::Tuple(values) => {
                for value in values {
                    value.validate(depth + 1, nodes)?;
                }
            }
            Self::Record(fields) => {
                for (name, value) in fields {
                    if name.is_empty() {
                        return Err(TraitEnvironmentError::InvalidPackageIdentity(
                            "コンパイル時レコードのフィールド名が空です".into(),
                        ));
                    }
                    value.validate(depth + 1, nodes)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl PackageValueExport {
    pub fn code_name(&self) -> &str {
        self.linked_name.as_deref().unwrap_or(&self.name)
    }

    pub fn resolved_call_effects(&self) -> reml_analysis_model::effect_row::CallableEffectRow {
        self.call_effects.clone().unwrap_or_else(|| {
            reml_analysis_model::effect_row::CallableEffectRow::new(
                self.effects.clone(),
                self.effects_complete == Some(true),
            )
        })
    }
}

/// 定義元の公開項目を指す再公開名。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct PackageItemAlias {
    pub module_path: String,
    pub name: String,
    pub definition_module_path: String,
    pub definition_name: String,
    /// 依存パッケージのID、または標準APIの予約済み起点 `builtin`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition_package_id: Option<String>,
}

impl PackageItemAlias {
    pub fn is_builtin(&self) -> bool {
        self.definition_package_id.as_deref() == Some(BUILTIN_DEFINITION_PACKAGE)
    }

    pub fn definition_path(&self) -> String {
        format!("{}.{}", self.definition_module_path, self.definition_name)
    }
}

pub type PackageFunctionAlias = PackageItemAlias;

/// 署名や値の配置を定義元で解決するための型宣言。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackageTypeDeclaration {
    pub module_path: String,
    pub name: String,
    pub declaration: String,
    #[serde(default, skip_serializing_if = "TypeSyntaxVersion::is_legacy")]
    pub type_syntax: TypeSyntaxVersion,
    pub is_public: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TraitEnvironmentArtifact {
    pub schema: String,
    pub package: PackageIdentity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_profile: Option<GraphicsProfileArtifact>,
    pub orphan_policy_version: String,
    pub witness_abi_version: String,
    pub solver_policy_version: String,
    pub compiler_fingerprint: String,
    pub stdlib_fingerprint: String,
    pub source_fingerprint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependency_environment_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependency_package_identities: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependency_impl_identities: Vec<String>,
    pub type_constructors: Vec<TypeConstructorIdentity>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub type_declarations: Vec<PackageTypeDeclaration>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_type_aliases: Vec<PackageItemAlias>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_trait_aliases: Vec<PackageItemAlias>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_functions: Vec<PackageFunctionExport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returned_callables: Option<PackageReturnedCallables>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scoped_io_borrows: Option<PackageScopedIoBorrows>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_ownership: Option<PackageSyncOwnership>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_function_aliases: Vec<PackageFunctionAlias>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_values: Vec<PackageValueExport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_value_aliases: Vec<PackageItemAlias>,
    pub traits: Vec<TraitExport>,
    pub impls: Vec<ImplExport>,
    pub codegen_fingerprints: Vec<ImplCodegenFingerprint>,
    pub proof_bindings: Vec<ObligationProofBinding>,
    pub impl_set_sha256: String,
}

impl TraitEnvironmentArtifact {
    fn verified_graphics_profile(
        &self,
    ) -> Result<Option<&GraphicsProfileArtifact>, TraitEnvironmentError> {
        let mismatch = |condition, expected: &str, actual: &str| {
            TraitEnvironmentError::ProfileArtifactMismatch {
                package: self.package.name.clone(),
                condition,
                expected: expected.into(),
                actual: actual.into(),
            }
        };
        let Some(expected_abi) = graphics_profile_abi(&self.package.name) else {
            if self.runtime_profile.is_some() {
                return Err(mismatch(
                    "identity",
                    "reml-profile-gpu / reml-profile-gui / reml-profile-media / reml-profile-audio",
                    &self.package.name,
                ));
            }
            return Ok(None);
        };
        if !graphics_profile_version_supported(&self.package.resolved_version) {
            return Err(mismatch(
                "version",
                GRAPHICS_PROFILE_VERSION,
                &self.package.resolved_version,
            ));
        }
        let profile = self
            .runtime_profile
            .as_ref()
            .ok_or_else(|| mismatch("abi", expected_abi, "未指定"))?;
        if profile.abi_variant != expected_abi {
            return Err(mismatch("abi", expected_abi, &profile.abi_variant));
        }
        Ok(Some(profile))
    }

    pub fn canonicalize(&mut self) {
        self.type_constructors
            .sort_by_key(TypeConstructorIdentity::canonical_id);
        self.type_declarations
            .sort_by(|a, b| (&a.module_path, &a.name).cmp(&(&b.module_path, &b.name)));
        self.public_type_aliases.sort();
        self.public_trait_aliases.sort();
        self.public_functions
            .sort_by(|a, b| (&a.module_path, &a.name).cmp(&(&b.module_path, &b.name)));
        if let Some(contract) = &mut self.returned_callables {
            contract
                .functions
                .sort_by(|a, b| (&a.module_path, &a.name).cmp(&(&b.module_path, &b.name)));
        }
        if let Some(contract) = &mut self.scoped_io_borrows {
            contract
                .functions
                .sort_by(|a, b| (&a.module_path, &a.name).cmp(&(&b.module_path, &b.name)));
        }
        if let Some(contract) = &mut self.sync_ownership {
            contract
                .functions
                .sort_by(|a, b| (&a.module_path, &a.name).cmp(&(&b.module_path, &b.name)));
        }
        for function in &mut self.public_functions {
            function.effects.sort();
            function.effects.dedup();
            for effects in function.default_effects.values_mut() {
                effects.sort();
                effects.dedup();
            }
        }
        self.public_function_aliases.sort();
        self.public_value_aliases.sort();
        self.public_values
            .sort_by(|a, b| (&a.module_path, &a.name).cmp(&(&b.module_path, &b.name)));
        for value in &mut self.public_values {
            value.effects.sort();
            value.effects.dedup();
        }
        self.dependency_package_identities.sort();
        self.dependency_package_identities.dedup();
        self.dependency_impl_identities.sort();
        self.dependency_impl_identities.dedup();
        self.traits
            .sort_by_key(|entry| entry.identity.canonical_id());
        for entry in &mut self.traits {
            entry.requirements.sort();
            entry
                .items
                .sort_by(|left, right| left.slot_id.cmp(&right.slot_id));
        }
        self.impls
            .sort_by(|left, right| left.impl_identity.cmp(&right.impl_identity));
        for entry in &mut self.impls {
            // `requirements` の順は、メソッドが受け取る辞書の順なので並べ替えない。
            entry.item_implementations.sort();
        }
        self.codegen_fingerprints.sort();
        self.proof_bindings.sort();
    }

    pub fn refresh_impl_set_sha256(&mut self) -> Result<(), TraitEnvironmentError> {
        self.canonicalize();
        self.impl_set_sha256 = self.compute_impl_set_sha256()?;
        Ok(())
    }

    pub fn compute_impl_set_sha256(&self) -> Result<String, TraitEnvironmentError> {
        let mut canonical = self.impls.clone();
        canonical.sort_by(|left, right| left.impl_identity.cmp(&right.impl_identity));
        for entry in &mut canonical {
            entry.item_implementations.sort();
        }
        let bytes = serde_json::to_vec(&canonical)
            .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }

    pub fn to_canonical_json(&self) -> Result<Vec<u8>, TraitEnvironmentError> {
        let mut canonical = self.clone();
        canonical.canonicalize();
        canonical.validate()?;
        serde_json::to_vec(&canonical)
            .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, TraitEnvironmentError> {
        if bytes.len() > MAX_ARTIFACT_BYTES {
            return Err(TraitEnvironmentError::ArtifactTooLarge {
                actual: bytes.len(),
                limit: MAX_ARTIFACT_BYTES,
            });
        }
        let mut artifact: Self = serde_json::from_slice(bytes)
            .map_err(|error| TraitEnvironmentError::InvalidJson(error.to_string()))?;
        artifact.canonicalize();
        artifact.validate()?;
        Ok(artifact)
    }

    pub fn validate(&self) -> Result<(), TraitEnvironmentError> {
        if self.schema != TRAIT_ENVIRONMENT_SCHEMA {
            return Err(TraitEnvironmentError::SchemaMismatch(format!(
                "schema={}（要求: {TRAIT_ENVIRONMENT_SCHEMA}）",
                self.schema
            )));
        }
        if self.witness_abi_version != TRAIT_WITNESS_SCHEMA
            || self.solver_policy_version != TRAIT_SOLVER_SCHEMA
            || self.orphan_policy_version != ORPHAN_POLICY_VERSION
        {
            return Err(TraitEnvironmentError::SchemaMismatch(format!(
                "schema={}, witness={}, solver={}, orphan={}",
                self.schema,
                self.witness_abi_version,
                self.solver_policy_version,
                self.orphan_policy_version
            )));
        }
        self.package.validate()?;
        let immutable = TraitIdentity::immutable_marker();
        let shareable = TraitIdentity::shareable_marker();
        let collection_key = TraitIdentity::collection_key_marker();
        let c_value = TraitIdentity::c_value_marker();
        let atomic_value = TraitIdentity::atomic_value_marker();
        let atomic_integer = TraitIdentity::atomic_integer_marker();
        let held_value = TraitIdentity::held_value_marker();
        let sealed_traits = [
            &immutable,
            &shareable,
            &collection_key,
            &c_value,
            &atomic_value,
            &atomic_integer,
            &held_value,
        ];
        if self.package == immutable.definition_package {
            return Err(TraitEnvironmentError::InvalidPackageIdentity(
                "言語組み込みのパッケージ識別子は成果物の発行元に使えません".into(),
            ));
        }
        check_limit(
            "public_functions",
            self.public_functions.len(),
            MAX_IMPL_EXPORTS,
        )?;
        let mut public_names = BTreeSet::new();
        let mut code_names = BTreeSet::new();
        for function in &self.public_functions {
            if function.module_path.split('.').any(str::is_empty)
                || function.name.is_empty()
                || function.signature.is_empty()
                || function.linked_name.as_ref().is_some_and(|name| {
                    name != &format!("root.{}.{}", function.module_path, function.name)
                })
                || function.method.as_ref().is_some_and(|method| {
                    !method.matches_code_name(&function.name)
                        || !self.type_declarations.iter().any(|declaration| {
                            declaration.is_public
                                && declaration.module_path == function.module_path
                                && declaration.name == method.owner
                        })
                })
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid public function interface: {}.{}",
                    function.module_path, function.name
                )));
            }
            if !public_names.insert((&function.module_path, &function.name)) {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "public_function",
                    identity: format!("{}.{}", function.module_path, function.name),
                });
            }
            function
                .validate_call_effects(|| format!("{}.{}", function.module_path, function.name))?;
            check_limit(
                "public_function.trait_bindings",
                function.trait_bindings.len(),
                MAX_TRAIT_EXPORTS,
            )?;
            for (name, identity) in &function.trait_bindings {
                let owner = identity.definition_package.canonical_id();
                if name.is_empty()
                    || if identity.definition_package == self.package {
                        !self.traits.iter().any(|entry| entry.identity == *identity)
                    } else {
                        !self.dependency_package_identities.contains(&owner)
                    }
                {
                    return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                        "invalid public function trait binding: {}.{}: {name}",
                        function.module_path, function.name,
                    )));
                }
            }
            if !code_names.insert(function.code_name().to_owned()) {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "public_function_code",
                    identity: function.code_name().to_owned(),
                });
            }
            for &position in function.default_effects.keys() {
                let name = package_default_code_name(function.code_name(), position);
                if !code_names.insert(name.clone()) {
                    return Err(TraitEnvironmentError::DuplicateIdentity {
                        kind: "public_function_code",
                        identity: name,
                    });
                }
            }
            if function
                .default_effects_complete
                .keys()
                .any(|position| !function.default_effects.contains_key(position))
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid public function default effect completeness: {}.{}",
                    function.module_path, function.name
                )));
            }
            if function.default_inputs.iter().any(|(position, inputs)| {
                !function.default_effects.contains_key(position)
                    || inputs.is_empty()
                    || inputs.windows(2).any(|pair| pair[0] >= pair[1])
            }) {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid public function default inputs: {}.{}",
                    function.module_path, function.name
                )));
            }
            if function
                .default_dictionaries
                .iter()
                .any(|(position, dictionaries)| {
                    !function.default_effects.contains_key(position) || dictionaries.is_empty()
                })
                || function
                    .dictionaries
                    .iter()
                    .chain(function.default_dictionaries.values().flatten())
                    .any(|dictionary| !dictionary.is_valid())
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid public function dictionaries: {}.{}",
                    function.module_path, function.name
                )));
            }
        }
        if let Some(contract) = &self.returned_callables {
            contract.validate(&self.public_functions)?;
        }
        if let Some(contract) = &self.scoped_io_borrows {
            contract.validate(&public_names)?;
        }
        if let Some(contract) = &self.sync_ownership {
            contract.validate(&public_names)?;
        }
        check_limit(
            "public_function_aliases",
            self.public_function_aliases.len(),
            MAX_IMPL_EXPORTS,
        )?;
        let mut aliases = BTreeSet::new();
        for alias in &self.public_function_aliases {
            let path = (&alias.module_path, &alias.name);
            if !self.valid_item_alias(
                alias,
                &public_names,
                Some(crate::stdlib_api::StdApiCategory::Value),
            ) {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid public function alias: {}.{}",
                    alias.module_path, alias.name,
                )));
            }
            if public_names.contains(&path) || !aliases.insert(path) {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "public_function_alias",
                    identity: format!("{}.{}", alias.module_path, alias.name),
                });
            }
        }
        check_limit("public_values", self.public_values.len(), MAX_IMPL_EXPORTS)?;
        let mut value_names = BTreeSet::new();
        for value in &self.public_values {
            let path = (&value.module_path, &value.name);
            if value.module_path.split('.').any(str::is_empty)
                || value.name.is_empty()
                || value.type_annotation.is_empty()
                || value.type_parameters.iter().any(String::is_empty)
                || value.type_parameters.iter().collect::<BTreeSet<_>>().len()
                    != value.type_parameters.len()
                || value.linked_name.as_ref().is_some_and(|name| {
                    name != &format!("root.{}.{}", value.module_path, value.name)
                })
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid public value interface: {}.{}",
                    value.module_path, value.name
                )));
            }
            check_limit(
                "public_value.type_parameters",
                value.type_parameters.len(),
                MAX_TYPE_PATTERN_NODES,
            )?;
            if let Some(comptime) = &value.comptime_value {
                if !value.type_parameters.is_empty() {
                    return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                        "コンパイル時の公開値には確定した型が必要です（{}.{})",
                        value.module_path, value.name
                    )));
                }
                comptime.validate(0, &mut 0)?;
            }
            if public_names.contains(&path) || aliases.contains(&path) || !value_names.insert(path)
            {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "public_value",
                    identity: format!("{}.{}", value.module_path, value.name),
                });
            }
            if !code_names.insert(value.code_name().to_owned()) {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "public_value_code",
                    identity: value.code_name().to_owned(),
                });
            }
            if let Some(row) = &value.call_effects {
                let legacy = (value.effects_complete.is_some() || !value.effects.is_empty())
                    .then_some(value.effects.as_slice());
                row.validate_projection(legacy, value.effects_complete)
                    .map_err(|reason| TraitEnvironmentError::EffectRowMismatch {
                        item: format!("{}.{}", value.module_path, value.name),
                        reason,
                    })?;
            }
        }
        check_limit(
            "public_value_aliases",
            self.public_value_aliases.len(),
            MAX_IMPL_EXPORTS,
        )?;
        let mut value_aliases = BTreeSet::new();
        for alias in &self.public_value_aliases {
            let path = (&alias.module_path, &alias.name);
            if !self.valid_item_alias(
                alias,
                &value_names,
                Some(crate::stdlib_api::StdApiCategory::Value),
            ) {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid public value alias: {}.{}",
                    alias.module_path, alias.name
                )));
            }
            if public_names.contains(&path)
                || aliases.contains(&path)
                || value_names.contains(&path)
                || !value_aliases.insert(path)
            {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "public_value_alias",
                    identity: format!("{}.{}", alias.module_path, alias.name),
                });
            }
        }
        check_limit(
            "type_declarations",
            self.type_declarations.len(),
            MAX_TYPE_CONSTRUCTORS,
        )?;
        check_limit(
            "public_type_aliases",
            self.public_type_aliases.len(),
            MAX_TYPE_CONSTRUCTORS,
        )?;
        let mut all_types = BTreeSet::new();
        let mut public_types = BTreeSet::new();
        for declaration in &self.type_declarations {
            let path = (&declaration.module_path, &declaration.name);
            if declaration.module_path.split('.').any(str::is_empty)
                || declaration.name.is_empty()
                || declaration.declaration.is_empty()
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid package type declaration: {}.{}",
                    declaration.module_path, declaration.name,
                )));
            }
            if !all_types.insert(path)
                || declaration.is_public
                    && (public_names.contains(&path)
                        || aliases.contains(&path)
                        || value_names.contains(&path)
                        || value_aliases.contains(&path))
            {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "package_type",
                    identity: format!("{}.{}", declaration.module_path, declaration.name),
                });
            }
            if declaration.is_public {
                public_types.insert(path);
            }
        }
        let mut type_aliases = BTreeSet::new();
        for alias in &self.public_type_aliases {
            let path = (&alias.module_path, &alias.name);
            if !self.valid_item_alias(
                alias,
                &public_types,
                Some(crate::stdlib_api::StdApiCategory::Type),
            ) {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid public type alias: {}.{}",
                    alias.module_path, alias.name,
                )));
            }
            if all_types.contains(&path)
                || public_names.contains(&path)
                || aliases.contains(&path)
                || value_names.contains(&path)
                || value_aliases.contains(&path)
                || !type_aliases.insert(path)
            {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "public_type_alias",
                    identity: format!("{}.{}", alias.module_path, alias.name),
                });
            }
        }
        check_limit(
            "public_trait_aliases",
            self.public_trait_aliases.len(),
            MAX_TRAIT_EXPORTS,
        )?;
        let public_traits = self
            .traits
            .iter()
            .filter(|entry| entry.visibility == "public")
            .map(|entry| {
                (
                    &entry.identity.module_path,
                    &entry.identity.declaration_name,
                )
            })
            .collect::<BTreeSet<_>>();
        let mut trait_aliases = BTreeSet::new();
        for alias in &self.public_trait_aliases {
            let path = (&alias.module_path, &alias.name);
            if !self.valid_item_alias(alias, &public_traits, None) {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid public trait alias: {}.{}",
                    alias.module_path, alias.name,
                )));
            }
            if public_traits.contains(&path)
                || public_names.contains(&path)
                || aliases.contains(&path)
                || value_names.contains(&path)
                || value_aliases.contains(&path)
                || all_types.contains(&path)
                || type_aliases.contains(&path)
                || !trait_aliases.insert(path)
            {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "public_trait_alias",
                    identity: format!("{}.{}", alias.module_path, alias.name),
                });
            }
        }
        if self
            .dependency_environment_sha256
            .as_deref()
            .is_some_and(|hash| !valid_sha256(hash))
        {
            return Err(TraitEnvironmentError::HashMismatch {
                expected: "64 lowercase hexadecimal digits".into(),
                actual: self
                    .dependency_environment_sha256
                    .clone()
                    .unwrap_or_default(),
            });
        }
        if self.dependency_environment_sha256.is_none()
            && (!self.dependency_package_identities.is_empty()
                || !self.dependency_impl_identities.is_empty())
        {
            return Err(TraitEnvironmentError::DependencyMissing(
                "dependency package identities and environment hash must be declared together"
                    .into(),
            ));
        }
        let mut dependency_packages = BTreeSet::new();
        for identity in &self.dependency_package_identities {
            if identity == &self.package.canonical_id()
                || identity.is_empty()
                || !dependency_packages.insert(identity)
            {
                return Err(TraitEnvironmentError::PackageConflict(identity.clone()));
            }
        }
        check_limit(
            "type_constructors",
            self.type_constructors.len(),
            MAX_TYPE_CONSTRUCTORS,
        )?;
        check_limit("traits", self.traits.len(), MAX_TRAIT_EXPORTS)?;
        check_limit("impls", self.impls.len(), MAX_IMPL_EXPORTS)?;
        check_limit(
            "codegen_fingerprints",
            self.codegen_fingerprints.len(),
            MAX_ITEM_IMPLEMENTATIONS_PER_IMPL.saturating_mul(self.impls.len().max(1)),
        )?;
        check_limit(
            "proof_bindings",
            self.proof_bindings.len(),
            MAX_PROOF_BINDINGS,
        )?;

        let mut trait_ids = BTreeSet::new();
        let mut type_ids = BTreeSet::new();
        for constructor in &self.type_constructors {
            constructor.definition_package.validate()?;
            let identity = constructor.canonical_id();
            if !type_ids.insert(identity.clone()) {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "type_constructor",
                    identity,
                });
            }
        }
        for exported in &self.traits {
            if exported.identity.definition_package == immutable.definition_package {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "成果物で組み込み制約 {} を宣言できません",
                    exported.identity.declaration_name
                )));
            }
            exported.identity.definition_package.validate()?;
            check_limit("trait.items", exported.items.len(), MAX_ITEMS_PER_TRAIT)?;
            let mut item_slots = BTreeSet::new();
            for item in &exported.items {
                if item.slot_id.is_empty()
                    || item.name.is_empty()
                    || !item_slots.insert(item.slot_id.clone())
                {
                    return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                        "invalid or duplicate trait item slot: {}",
                        item.slot_id
                    )));
                }
                check_limit(
                    "trait.item.parameter_defaults",
                    item.parameter_defaults.len(),
                    MAX_ITEMS_PER_TRAIT,
                )?;
                if item.parameter_defaults.values().any(|default| {
                    item.kind != "method"
                        || default.function.module_path != exported.identity.module_path
                        || default
                            .function
                            .linked_name
                            .as_deref()
                            .is_none_or(str::is_empty)
                        || default.function.name.is_empty()
                        || default.function.signature.is_empty()
                        || default.function.call_effects.is_none()
                        || default
                            .inputs
                            .windows(2)
                            .any(|inputs| inputs[0] >= inputs[1])
                        || !default.function.default_effects.is_empty()
                        || !default.function.default_effects_complete.is_empty()
                        || !default.function.default_inputs.is_empty()
                        || !default.function.default_dictionaries.is_empty()
                }) {
                    return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                        "invalid trait parameter default: {}",
                        item.slot_id
                    )));
                }
                for (slot, default) in &item.parameter_defaults {
                    default
                        .function
                        .validate_call_effects(|| format!("{}:{slot}", item.slot_id))?;
                }
                let mut nodes = 0usize;
                match (&*item.kind, &item.associated_contract) {
                    ("method", None) => {}
                    (
                        "associated_const",
                        Some(TraitAssociatedItemContract::Const {
                            ty,
                            comptime,
                            default_implementation_symbol,
                            default_comptime_value,
                        }),
                    ) => {
                        validate_type_pattern(
                            ty,
                            exported.generic_parameters.len(),
                            0,
                            &mut nodes,
                        )?;
                        if item.has_default != default_implementation_symbol.is_some() {
                            return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                                "associated const default symbol mismatch: {}",
                                item.slot_id
                            )));
                        }
                        let expects_value =
                            *comptime && item.has_default && exported.visibility == "public";
                        if expects_value != default_comptime_value.is_some() {
                            return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                                "associated compile-time default mismatch: {}",
                                item.slot_id
                            )));
                        }
                        if let Some(value) = default_comptime_value {
                            value.validate(0, &mut 0)?;
                        }
                    }
                    (
                        "associated_type",
                        Some(TraitAssociatedItemContract::Type { bounds, default }),
                    ) => {
                        for bound in bounds {
                            bound.trait_identity.definition_package.validate()?;
                            for argument in &bound.arguments {
                                validate_type_pattern(
                                    argument,
                                    exported.generic_parameters.len(),
                                    0,
                                    &mut nodes,
                                )?;
                            }
                        }
                        if let Some(default) = default {
                            validate_type_pattern(
                                default,
                                exported.generic_parameters.len(),
                                0,
                                &mut nodes,
                            )?;
                        }
                        if item.has_default != default.is_some() {
                            return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                                "associated type default mismatch: {}",
                                item.slot_id
                            )));
                        }
                    }
                    _ => {
                        return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                            "trait item contract mismatch: {}:{}",
                            item.kind, item.slot_id
                        )));
                    }
                }
            }
            let identity = exported.identity.canonical_id();
            if !trait_ids.insert(identity.clone()) {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "trait",
                    identity,
                });
            }
        }

        let mut impl_ids = BTreeSet::new();
        for exported in &self.impls {
            if sealed_traits.contains(&&exported.trait_identity) {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "成果物で組み込み制約 {} を実装できません",
                    exported.trait_identity.declaration_name
                )));
            }
            exported.definition_package.validate()?;
            check_limit(
                "impl.requirements",
                exported.requirements.len(),
                MAX_REQUIREMENTS_PER_IMPL,
            )?;
            check_limit(
                "impl.item_implementations",
                exported.item_implementations.len(),
                MAX_ITEM_IMPLEMENTATIONS_PER_IMPL,
            )?;
            if exported.impl_identity.is_empty() || !impl_ids.insert(exported.impl_identity.clone())
            {
                return Err(TraitEnvironmentError::DuplicateIdentity {
                    kind: "impl",
                    identity: exported.impl_identity.clone(),
                });
            }
            if exported.input_patterns.len() != exported.explicit_arguments.len().saturating_add(1)
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "impl {} input pattern count mismatch",
                    exported.impl_identity
                )));
            }
            let mut pattern_nodes = 0usize;
            for pattern in &exported.input_patterns {
                validate_type_pattern(
                    pattern,
                    exported.generic_parameters.len(),
                    0,
                    &mut pattern_nodes,
                )?;
            }
            for requirement in &exported.requirements {
                if requirement.input_patterns.len()
                    != requirement.goal.explicit_arguments.len().saturating_add(1)
                {
                    return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                        "impl {} requirement input pattern count mismatch",
                        exported.impl_identity
                    )));
                }
                for pattern in &requirement.input_patterns {
                    validate_type_pattern(
                        pattern,
                        exported.generic_parameters.len(),
                        0,
                        &mut pattern_nodes,
                    )?;
                }
            }
            if let Some(declaration) = self
                .traits
                .iter()
                .find(|entry| entry.identity == exported.trait_identity)
            {
                validate_associated_value_stages(exported, declaration)?;
            }
            let mut implementation_slots = BTreeSet::new();
            for item in &exported.item_implementations {
                if item.slot_id.is_empty()
                    || item.item_name.is_empty()
                    || item.implementation_symbol.is_empty()
                    || !implementation_slots.insert(item.slot_id.clone())
                {
                    return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                        "invalid or duplicate impl item slot: {}",
                        item.slot_id
                    )));
                }
                match (
                    item.kind.as_str(),
                    &item.associated_type_value,
                    &item.comptime_value,
                ) {
                    ("method" | "associated_const", None, None) => {}
                    ("associated_const", None, Some(value)) => value.validate(0, &mut 0)?,
                    ("associated_type", Some(value), None) => validate_type_pattern(
                        value,
                        exported.generic_parameters.len(),
                        0,
                        &mut pattern_nodes,
                    )?,
                    _ => {
                        return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                            "impl item contract mismatch: {}:{}",
                            item.kind, item.slot_id
                        )));
                    }
                }
            }
        }

        let mut slots = BTreeSet::new();
        let mut codegen_slots = BTreeSet::new();
        for fingerprint in &self.codegen_fingerprints {
            if !impl_ids.contains(&fingerprint.impl_identity)
                || fingerprint.item_slot_id.is_empty()
                || !valid_sha256(&fingerprint.implementation_sha256)
                || !codegen_slots.insert((
                    fingerprint.impl_identity.clone(),
                    fingerprint.item_slot_id.clone(),
                ))
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "invalid codegen fingerprint: {}:{}",
                    fingerprint.impl_identity, fingerprint.item_slot_id
                )));
            }
        }
        let expected_codegen_slots = self
            .impls
            .iter()
            .flat_map(|exported| {
                exported
                    .item_implementations
                    .iter()
                    .filter(|item| matches!(item.kind.as_str(), "method" | "associated_const"))
                    .map(|item| (exported.impl_identity.clone(), item.slot_id.clone()))
            })
            .collect::<BTreeSet<_>>();
        if codegen_slots != expected_codegen_slots {
            return Err(TraitEnvironmentError::InvalidPackageIdentity(
                "method implementation/codegen fingerprint set mismatch".into(),
            ));
        }
        let available_impl_ids = impl_ids
            .iter()
            .cloned()
            .chain(self.dependency_impl_identities.iter().cloned())
            .collect::<BTreeSet<_>>();
        for binding in &self.proof_bindings {
            if binding.owner_identity.is_empty()
                || binding.obligation_slot_id.is_empty()
                || binding.proof_id.is_empty()
                || binding.impl_identity.is_empty()
            {
                return Err(TraitEnvironmentError::InvalidProofBinding(
                    "owner, slot, proof, impl identityは非空である必要がある".into(),
                ));
            }
            let slot = (
                binding.owner_identity.clone(),
                binding.obligation_slot_id.clone(),
            );
            if !slots.insert(slot) {
                return Err(TraitEnvironmentError::InvalidProofBinding(format!(
                    "duplicate obligation slot: {}:{}",
                    binding.owner_identity, binding.obligation_slot_id
                )));
            }
            if !available_impl_ids.contains(&binding.impl_identity) {
                return Err(TraitEnvironmentError::InvalidProofBinding(format!(
                    "unknown impl identity: {}",
                    binding.impl_identity
                )));
            }
        }

        let actual = self.compute_impl_set_sha256()?;
        if !valid_sha256(&self.impl_set_sha256) || actual != self.impl_set_sha256 {
            return Err(TraitEnvironmentError::HashMismatch {
                expected: self.impl_set_sha256.clone(),
                actual,
            });
        }
        Ok(())
    }

    fn valid_item_alias(
        &self,
        alias: &PackageItemAlias,
        local_items: &BTreeSet<(&String, &String)>,
        builtin_category: Option<crate::stdlib_api::StdApiCategory>,
    ) -> bool {
        if alias.module_path.split('.').any(str::is_empty)
            || alias.name.is_empty()
            || alias.definition_module_path.split('.').any(str::is_empty)
            || alias.definition_name.is_empty()
        {
            return false;
        }
        match &alias.definition_package_id {
            Some(origin) if origin == BUILTIN_DEFINITION_PACKAGE => {
                !alias.definition_name.contains('.')
                    && (crate::stdlib_api::is_library_layer(&alias.definition_module_path)
                        || crate::stdlib_api::is_library_path(&alias.definition_module_path))
                    && builtin_category.is_some_and(|category| {
                        builtin_alias_targets()
                            .get(&alias.definition_path())
                            .is_none_or(|registered| *registered == category)
                    })
            }
            Some(origin) => {
                self.dependency_environment_sha256.is_some()
                    && *origin != self.package.canonical_id()
                    && self.dependency_package_identities.contains(origin)
            }
            None => local_items.contains(&(&alias.definition_module_path, &alias.definition_name)),
        }
    }
}

fn builtin_alias_targets() -> &'static BTreeMap<String, crate::stdlib_api::StdApiCategory> {
    static TARGETS: LazyLock<BTreeMap<String, crate::stdlib_api::StdApiCategory>> =
        LazyLock::new(|| {
            crate::stdlib_api::manifest()
                .entries
                .into_iter()
                .filter(|entry| crate::stdlib_api::is_library_path(&entry.source_path))
                .map(|entry| (entry.source_path, entry.category))
                .collect()
        });
    &TARGETS
}

fn check_limit(
    field: &'static str,
    actual: usize,
    limit: usize,
) -> Result<(), TraitEnvironmentError> {
    if actual > limit {
        Err(TraitEnvironmentError::LimitExceeded {
            field,
            actual,
            limit,
        })
    } else {
        Ok(())
    }
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn validate_associated_value_stages(
    implementation: &ImplExport,
    declaration: &TraitExport,
) -> Result<(), TraitEnvironmentError> {
    for item in &implementation.item_implementations {
        let slot = declaration
            .items
            .iter()
            .find(|slot| slot.slot_id == item.slot_id);
        let expects_value = matches!(
            slot.and_then(|slot| slot.associated_contract.as_ref()),
            Some(TraitAssociatedItemContract::Const { comptime: true, .. })
        );
        if item.comptime_value.is_some() != expects_value {
            return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                "associated compile-time value stage mismatch: {}",
                item.slot_id
            )));
        }
    }
    for slot in &declaration.items {
        if matches!(
            slot.associated_contract,
            Some(TraitAssociatedItemContract::Const { comptime: true, .. })
        ) && !implementation
            .item_implementations
            .iter()
            .any(|item| item.slot_id == slot.slot_id)
        {
            return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                "associated compile-time value missing: {}",
                slot.slot_id
            )));
        }
    }
    Ok(())
}

fn validate_type_pattern(
    pattern: &CanonicalTypePattern,
    generic_count: usize,
    depth: usize,
    nodes: &mut usize,
) -> Result<(), TraitEnvironmentError> {
    validate_pattern_in_scope(pattern, generic_count, depth, nodes, &mut Vec::new())
}

fn validate_pattern_in_scope(
    pattern: &CanonicalTypePattern,
    generic_count: usize,
    depth: usize,
    nodes: &mut usize,
    binders: &mut Vec<usize>,
) -> Result<(), TraitEnvironmentError> {
    if depth >= MAX_TYPE_PATTERN_DEPTH {
        return Err(TraitEnvironmentError::LimitExceeded {
            field: "impl.input_pattern.depth",
            actual: depth.saturating_add(1),
            limit: MAX_TYPE_PATTERN_DEPTH,
        });
    }
    *nodes = nodes.saturating_add(1);
    check_limit("impl.input_pattern.nodes", *nodes, MAX_TYPE_PATTERN_NODES)?;
    let arguments = match pattern {
        CanonicalTypePattern::Generic { index } => {
            if *index >= generic_count {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "impl input pattern generic index {index} exceeds {generic_count}"
                )));
            }
            return Ok(());
        }
        CanonicalTypePattern::Bound { depth, index } => {
            if !binders
                .iter()
                .rev()
                .nth(*depth)
                .is_some_and(|arity| index < arity)
            {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "関数型の型変数が束縛の範囲外です。深さ {depth}、位置 {index}"
                )));
            }
            return Ok(());
        }
        CanonicalTypePattern::QuantifiedFunction {
            arity,
            labels,
            arguments,
            ..
        } => {
            if *arity == 0 || labels.len().checked_add(1) != Some(arguments.len()) {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(
                    "多相関数型の型引数または仮引数の数が不正です".into(),
                ));
            }
            *nodes = nodes.saturating_add(*arity);
            check_limit("impl.input_pattern.nodes", *nodes, MAX_TYPE_PATTERN_NODES)?;
            binders.push(*arity);
            arguments
        }
        CanonicalTypePattern::Constructor {
            name,
            identity,
            arguments,
        } => {
            if name.is_empty() {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(
                    "impl input pattern constructor name is empty".into(),
                ));
            }
            if let Some(identity) = identity {
                identity.definition_package.validate()?;
                if identity.declaration_name != *name {
                    return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                        "constructor display name {name} does not match identity {}",
                        identity.declaration_name
                    )));
                }
                if identity.arity != arguments.len() {
                    return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                        "constructor {} arity {} does not match pattern arity {}",
                        identity.canonical_id(),
                        identity.arity,
                        arguments.len()
                    )));
                }
            } else if !is_builtin_type_pattern_constructor(name, arguments.len()) {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
                    "impl input pattern constructor {name} has no package provenance"
                )));
            }
            arguments
        }
        CanonicalTypePattern::Structural {
            shape,
            labels,
            constants,
            arguments,
        } => {
            if shape.is_empty() {
                return Err(TraitEnvironmentError::InvalidPackageIdentity(
                    "impl input pattern structural shape is empty".into(),
                ));
            }
            validate_structural_shape(shape, labels, constants, arguments.len())?;
            arguments
        }
    };
    for argument in arguments {
        validate_pattern_in_scope(argument, generic_count, depth + 1, nodes, binders)?;
    }
    if matches!(pattern, CanonicalTypePattern::QuantifiedFunction { .. }) {
        binders.pop();
    }
    Ok(())
}

fn is_builtin_type_pattern_constructor(name: &str, arity: usize) -> bool {
    match name {
        "Int" | "Int8" | "Int16" | "Int32" | "Int64" | "i8" | "i16" | "i32" | "i64" | "isize"
        | "UInt" | "UInt8" | "UInt16" | "UInt32" | "UInt64" | "u8" | "u16" | "u32" | "u64"
        | "usize" | "Float" | "Float32" | "Float64" | "f32" | "f64" | "Bool" | "Char" | "char"
        | "Str" | "String" | "Text" | "Bytes" | "Unit" | "Json" => arity == 0,
        "Option" | "Array" | "Slice" | "List" | "Set" | "Buffer" => arity == 1,
        "Result" | "Map" | "Table" => arity == 2,
        "Record" | "Tuple" => true,
        _ => false,
    }
}

fn validate_structural_shape(
    shape: &str,
    labels: &[String],
    constants: &[String],
    argument_count: usize,
) -> Result<(), TraitEnvironmentError> {
    let valid = match shape {
        "literal" => {
            labels.is_empty()
                && argument_count == 0
                && constants.len() == 1
                && (constants[0].starts_with("int:") || constants[0].starts_with("string:"))
        }
        "array" => labels.is_empty() && constants.len() == 1 && argument_count == 1,
        "tuple" => constants.is_empty() && labels.len() == argument_count,
        "record" => {
            constants.is_empty()
                && labels.len() == argument_count
                && labels.iter().all(|label| !label.is_empty())
                && labels.iter().collect::<BTreeSet<_>>().len() == labels.len()
        }
        "slice" => labels.is_empty() && constants.is_empty() && argument_count == 1,
        "ref" => {
            labels.is_empty()
                && argument_count == 1
                && matches!(constants, [value] if value == "shared" || value == "mutable")
        }
        "function" => {
            (constants.is_empty() || matches!(constants, [flag] if flag == "unsafe"))
                && argument_count >= 1
                && labels.len() == argument_count.saturating_sub(1)
        }
        "union" => labels.is_empty() && constants.is_empty(),
        "variant" => {
            constants.len() == 2
                && !constants[0].is_empty()
                && matches!(constants[1].as_str(), "unit" | "record" | "tuple")
                && labels.len() == argument_count
        }
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(TraitEnvironmentError::InvalidPackageIdentity(format!(
            "invalid structural type pattern: {shape}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn package(name: &str, version: &str, checksum: char) -> PackageIdentity {
        PackageIdentity {
            name: name.into(),
            resolved_version: version.into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: checksum.to_string().repeat(64),
        }
    }

    fn identity(package: &PackageIdentity, name: &str) -> TraitIdentity {
        TraitIdentity {
            definition_package: package.clone(),
            module_path: "demo.show".into(),
            declaration_name: name.into(),
            declaration_id: format!("trait:{name}"),
            schema_version: 1,
        }
    }

    fn builtin_pattern(name: &str) -> CanonicalTypePattern {
        CanonicalTypePattern::Constructor {
            name: name.into(),
            identity: None,
            arguments: vec![],
        }
    }

    fn nominal_pattern(constructor: &TypeConstructorIdentity) -> CanonicalTypePattern {
        CanonicalTypePattern::Constructor {
            name: constructor.declaration_name.clone(),
            identity: Some(constructor.clone()),
            arguments: vec![],
        }
    }

    #[test]
    fn quantified_function_patterns_reject_out_of_scope_binders() {
        let quantify = |argument| CanonicalTypePattern::QuantifiedFunction {
            requires_unsafe: false,
            arity: 1,
            labels: vec![],
            arguments: vec![argument],
        };
        let bound = |depth, index| CanonicalTypePattern::Bound { depth, index };
        let check = |pattern: CanonicalTypePattern| validate_type_pattern(&pattern, 1, 0, &mut 0);
        assert!(check(quantify(quantify(bound(1, 0)))).is_ok());
        for pattern in [bound(0, 0), quantify(bound(1, 0)), quantify(bound(0, 1))] {
            assert!(matches!(
                check(pattern),
                Err(TraitEnvironmentError::InvalidPackageIdentity(_))
            ));
        }
    }

    #[test]
    fn impl_overlap_keeps_quantified_function_variables_rigid() {
        let quantify = |result| CanonicalTypePattern::QuantifiedFunction {
            requires_unsafe: false,
            arity: 1,
            labels: vec![],
            arguments: vec![result],
        };
        let generic = CanonicalTypePattern::Generic { index: 0 };
        let bound = CanonicalTypePattern::Bound { depth: 0, index: 0 };
        let overlaps = |lhs, rhs| {
            unify_type_patterns(
                ScopedTypePattern::new("left", lhs),
                ScopedTypePattern::new("right", rhs),
                &mut BTreeMap::new(),
            )
        };
        assert!(!overlaps(
            quantify(generic.clone()),
            quantify(bound.clone())
        ));
        assert!(overlaps(quantify(bound.clone()), quantify(bound.clone())));
        assert!(overlaps(generic, quantify(bound)));
    }

    fn artifact() -> TraitEnvironmentArtifact {
        let owner = package("demo", "1.0.0", 'a');
        let show = identity(&owner, "Show");
        let mut artifact = TraitEnvironmentArtifact {
            schema: TRAIT_ENVIRONMENT_SCHEMA.into(),
            package: owner.clone(),
            runtime_profile: None,
            orphan_policy_version: ORPHAN_POLICY_VERSION.into(),
            witness_abi_version: TRAIT_WITNESS_SCHEMA.into(),
            solver_policy_version: TRAIT_SOLVER_SCHEMA.into(),
            compiler_fingerprint: "compiler:test".into(),
            stdlib_fingerprint: "stdlib:test".into(),
            source_fingerprint: "source:test".into(),
            dependency_environment_sha256: None,
            dependency_package_identities: vec![],
            dependency_impl_identities: vec![],
            type_constructors: vec![],
            public_functions: vec![],
            returned_callables: None,
            scoped_io_borrows: None,
            sync_ownership: None,
            public_function_aliases: vec![],
            public_values: vec![],
            public_value_aliases: vec![],
            type_declarations: vec![],
            public_type_aliases: vec![],
            public_trait_aliases: vec![],
            traits: vec![TraitExport {
                identity: show.clone(),
                visibility: "public".into(),
                type_syntax: TypeSyntaxVersion::LegacyTuple,
                generic_parameters: vec!["T".into()],
                requirements: vec![],
                trait_bindings: BTreeMap::new(),
                items: vec![TraitItemExport {
                    slot_id: "show:method:show".into(),
                    kind: "method".into(),
                    parameter_defaults: BTreeMap::new(),
                    name: "show".into(),
                    signature: "fn(T) -> int".into(),
                    has_default: false,
                    associated_contract: None,
                }],
            }],
            impls: vec![
                ImplExport {
                    impl_identity: "impl:show:int".into(),
                    definition_package: owner.clone(),
                    module_path: "demo.show".into(),
                    trait_identity: show.clone(),
                    self_type: "Int".into(),
                    explicit_arguments: vec!["Int".into()],
                    input_patterns: vec![builtin_pattern("Int"), builtin_pattern("Int")],
                    generic_parameters: vec![],
                    requirements: vec![],
                    item_implementations: vec![TraitItemImplementation {
                        slot_id: "show:method:show".into(),
                        kind: "method".into(),
                        item_name: "show".into(),
                        implementation_symbol: "show_int".into(),
                        associated_type_value: None,
                        comptime_value: None,
                    }],
                },
                ImplExport {
                    impl_identity: "impl:show:bool".into(),
                    definition_package: owner,
                    module_path: "demo.show".into(),
                    trait_identity: show.clone(),
                    self_type: "Bool".into(),
                    explicit_arguments: vec!["Bool".into()],
                    input_patterns: vec![builtin_pattern("Bool"), builtin_pattern("Bool")],
                    generic_parameters: vec![],
                    requirements: vec![],
                    item_implementations: vec![TraitItemImplementation {
                        slot_id: "show:method:show".into(),
                        kind: "method".into(),
                        item_name: "show".into(),
                        implementation_symbol: "show_bool".into(),
                        associated_type_value: None,
                        comptime_value: None,
                    }],
                },
            ],
            codegen_fingerprints: vec![
                ImplCodegenFingerprint {
                    impl_identity: "impl:show:int".into(),
                    item_slot_id: "show:method:show".into(),
                    implementation_sha256: "1".repeat(64),
                },
                ImplCodegenFingerprint {
                    impl_identity: "impl:show:bool".into(),
                    item_slot_id: "show:method:show".into(),
                    implementation_sha256: "2".repeat(64),
                },
            ],
            proof_bindings: vec![
                ObligationProofBinding {
                    owner_identity: "fn:show_pair".into(),
                    obligation_slot_id: "constraint:1".into(),
                    proof_id: "proof:int".into(),
                    goal: CanonicalGoal {
                        trait_identity: show.clone(),
                        self_type: "Int".into(),
                        explicit_arguments: vec!["Int".into()],
                    },
                    impl_identity: "impl:show:int".into(),
                },
                ObligationProofBinding {
                    owner_identity: "fn:show_pair".into(),
                    obligation_slot_id: "constraint:0".into(),
                    proof_id: "proof:bool".into(),
                    goal: CanonicalGoal {
                        trait_identity: show,
                        self_type: "Bool".into(),
                        explicit_arguments: vec!["Bool".into()],
                    },
                    impl_identity: "impl:show:bool".into(),
                },
            ],
            impl_set_sha256: String::new(),
        };
        artifact.refresh_impl_set_sha256().unwrap();
        artifact
    }

    #[test]
    fn immutable_marker_is_reserved_for_requirements() {
        let marker = TraitIdentity::immutable_marker();
        let mut requirement = artifact();
        requirement.impls[0]
            .requirements
            .push(ImplRequirementExport {
                goal: CanonicalGoal {
                    trait_identity: marker.clone(),
                    self_type: "Int".into(),
                    explicit_arguments: vec!["Int".into()],
                },
                input_patterns: vec![builtin_pattern("Int"), builtin_pattern("Int")],
            });
        requirement.refresh_impl_set_sha256().unwrap();
        assert!(requirement.validate().is_ok());

        let mut operator = artifact();
        operator.impls[0].trait_identity = TraitIdentity::operator("Add");
        operator.refresh_impl_set_sha256().unwrap();
        assert!(operator.validate().is_ok());
        operator.traits[0].identity = TraitIdentity::operator("Add");
        assert!(matches!(
            operator.validate(),
            Err(TraitEnvironmentError::InvalidPackageIdentity(message)) if message.contains("Add")
        ));

        let mut forged_trait = artifact();
        forged_trait.traits[0].identity = marker.clone();
        assert!(matches!(
            forged_trait.validate(),
            Err(TraitEnvironmentError::InvalidPackageIdentity(message))
                if message.contains("Immutable")
        ));

        let mut forged_impl = artifact();
        forged_impl.impls[0].trait_identity = marker;
        assert!(matches!(
            forged_impl.validate(),
            Err(TraitEnvironmentError::InvalidPackageIdentity(message))
                if message.contains("Immutable")
        ));
    }

    #[test]
    fn roundtrip_preserves_obligation_slot_to_proof_mapping() {
        let artifact = artifact();
        let bytes = artifact.to_canonical_json().unwrap();
        let decoded = TraitEnvironmentArtifact::from_json(&bytes).unwrap();
        assert_eq!(decoded.proof_bindings.len(), 2);
        assert_eq!(decoded.proof_bindings[0].obligation_slot_id, "constraint:0");
        assert_eq!(decoded.proof_bindings[0].proof_id, "proof:bool");
        assert_eq!(decoded.proof_bindings[0].impl_identity, "impl:show:bool");
        assert_eq!(decoded.proof_bindings[1].obligation_slot_id, "constraint:1");
        assert_eq!(decoded.proof_bindings[1].proof_id, "proof:int");
        assert_eq!(decoded.proof_bindings[1].impl_identity, "impl:show:int");
    }

    #[test]
    fn rejects_retired_correctness_fields_in_trait_environments() {
        let artifact = artifact();
        let baseline: serde_json::Value =
            serde_json::from_slice(&artifact.to_canonical_json().unwrap()).unwrap();
        let retired_fields = [
            ("/traits/0/items/0", "proof_contract"),
            ("/traits/0", "laws"),
            ("/impls/0", "proof_substitution"),
        ];
        for (path, field) in retired_fields {
            let mut input = baseline.clone();
            input.pointer_mut(path).unwrap()[field] = serde_json::Value::Null;
            let bytes = serde_json::to_vec(&input).unwrap();
            let error = TraitEnvironmentArtifact::from_json(&bytes).unwrap_err();
            assert!(error
                .to_string()
                .contains(&format!("unknown field `{field}`")));
        }
    }

    #[test]
    fn import_order_leaves_canonical_json_and_impl_set_hash_unchanged() {
        let left = artifact();
        let mut right = artifact();
        right.impls.reverse();
        right.traits.reverse();
        right.proof_bindings.reverse();
        assert_eq!(
            left.to_canonical_json().unwrap(),
            right.to_canonical_json().unwrap()
        );
        assert_eq!(
            left.compute_impl_set_sha256().unwrap(),
            right.compute_impl_set_sha256().unwrap()
        );
    }

    #[test]
    fn hash_preserves_semantically_significant_generic_parameter_order() {
        let left = artifact();
        let mut right = artifact();
        right.impls[0].generic_parameters = vec!["T".into(), "U".into()];
        right.refresh_impl_set_sha256().unwrap();
        let ordered = right.impl_set_sha256.clone();
        right.impls[0].generic_parameters.reverse();
        right.refresh_impl_set_sha256().unwrap();
        assert_ne!(ordered, right.impl_set_sha256);
        assert_ne!(left.impl_set_sha256, right.impl_set_sha256);
    }

    #[test]
    fn distinct_obligation_slots_can_reference_the_same_proof() {
        let mut artifact = artifact();
        artifact.proof_bindings[1].proof_id = artifact.proof_bindings[0].proof_id.clone();
        artifact.validate().unwrap();
    }

    #[test]
    fn rejects_unknown_fields_unknown_schemas_and_hash_mismatches() {
        let bytes = artifact().to_canonical_json().unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        value["unknown"] = serde_json::json!(true);
        let error =
            TraitEnvironmentArtifact::from_json(&serde_json::to_vec(&value).unwrap()).unwrap_err();
        assert_eq!(
            error.diagnostic_code(),
            "typeclass.artifact.schema_mismatch"
        );

        for schema in ["reml.trait-environment/1", "reml.trait-environment/3"] {
            let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            value["schema"] = serde_json::json!(schema);
            let error = TraitEnvironmentArtifact::from_json(&serde_json::to_vec(&value).unwrap())
                .unwrap_err();
            assert_eq!(
                error.diagnostic_code(),
                "typeclass.artifact.schema_mismatch"
            );
        }

        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        value["impls"][0]["self_type"] = serde_json::json!("Float");
        let error =
            TraitEnvironmentArtifact::from_json(&serde_json::to_vec(&value).unwrap()).unwrap_err();
        assert_eq!(error.diagnostic_code(), "typeclass.artifact.hash_mismatch");
    }

    #[test]
    fn package_identity_distinguishes_versions_sources_and_checksums() {
        let first = package("dep", "1.0.0", 'a');
        let version = package("dep", "2.0.0", 'a');
        let source = PackageIdentity {
            source_identity: "git:https://example.invalid/dep#abc".into(),
            ..first.clone()
        };
        let checksum = package("dep", "1.0.0", 'b');
        let ids = [first, version, source, checksum]
            .into_iter()
            .map(|package| package.canonical_id())
            .collect::<BTreeSet<_>>();
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn rejects_duplicate_identity_and_proofs_for_unknown_impls() {
        let mut duplicate = artifact();
        duplicate.impls.push(duplicate.impls[0].clone());
        duplicate.refresh_impl_set_sha256().unwrap();
        assert_eq!(
            duplicate.validate().unwrap_err().diagnostic_code(),
            "typeclass.artifact.duplicate_identity"
        );

        let mut unknown = artifact();
        unknown.proof_bindings[0].impl_identity = "impl:missing".into();
        assert_eq!(
            unknown.validate().unwrap_err().diagnostic_code(),
            "typeclass.artifact.proof_binding_invalid"
        );
    }

    fn repackage(
        mut artifact: TraitEnvironmentArtifact,
        package: PackageIdentity,
    ) -> TraitEnvironmentArtifact {
        artifact.package = package.clone();
        for exported in &mut artifact.traits {
            exported.identity.definition_package = package.clone();
        }
        let trait_identity = artifact.traits[0].identity.clone();
        let mut renamed = BTreeMap::new();
        for exported in &mut artifact.impls {
            let old = exported.impl_identity.clone();
            exported.definition_package = package.clone();
            exported.trait_identity = trait_identity.clone();
            exported.impl_identity = format!("{}::{old}", package.canonical_id());
            renamed.insert(old, exported.impl_identity.clone());
        }
        for binding in &mut artifact.proof_bindings {
            binding.goal.trait_identity = trait_identity.clone();
            binding.impl_identity = renamed[&binding.impl_identity].clone();
        }
        for fingerprint in &mut artifact.codegen_fingerprints {
            fingerprint.impl_identity = renamed[&fingerprint.impl_identity].clone();
        }
        artifact.refresh_impl_set_sha256().unwrap();
        artifact
    }

    fn empty_artifact(package: PackageIdentity) -> TraitEnvironmentArtifact {
        let mut artifact = repackage(artifact(), package);
        artifact.type_constructors.clear();
        artifact.traits.clear();
        artifact.impls.clear();
        artifact.codegen_fingerprints.clear();
        artifact.proof_bindings.clear();
        artifact.refresh_impl_set_sha256().unwrap();
        artifact
    }

    #[test]
    fn audio_profile_checks_artifact_before_enabling_operations() {
        use crate::stdlib::v3::{GraphicsProfileProvider, PROFILE_AUDIO_ID};
        let id = package(PROFILE_AUDIO_ID, "0.1.0", 'a');
        let mut profile = empty_artifact(id.clone());
        profile.runtime_profile = Some(GraphicsProfileArtifact {
            provider: GraphicsProfileProvider::System,
            abi_variant: graphics_profile_abi(PROFILE_AUDIO_ID).unwrap().into(),
        });
        let mut lock = PackageResolutionLock {
            schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
            root: package("player", "0.1.0", 'b'),
            packages: vec![ResolvedPackageNode {
                identity: id.clone(),
                artifact_sha256: trait_artifact_sha256(&profile).unwrap(),
                dependencies: vec![],
                reexported_packages: vec![],
            }],
            direct_dependencies: vec![ResolvedDependencyEdge {
                import_alias: "AudioProfile".into(),
                package_id: id.canonical_id(),
            }],
        };
        assert!(matches!(
            resolve_trait_artifact_graph(&lock, &[]),
            Err(TraitEnvironmentError::ProfileArtifactRequired(_))
        ));
        let resolve = |lock: &PackageResolutionLock, item: &TraitEnvironmentArtifact| {
            resolve_trait_artifact_graph(lock, std::slice::from_ref(item))
        };
        resolve(&lock, &profile).unwrap();
        profile.runtime_profile.as_mut().unwrap().provider = GraphicsProfileProvider::Conformance;
        assert!(matches!(
            resolve(&lock, &profile),
            Err(TraitEnvironmentError::ProfileArtifactMismatch {
                condition: "checksum",
                ..
            })
        ));
        lock.packages[0].artifact_sha256 = trait_artifact_sha256(&profile).unwrap();
        resolve(&lock, &profile).unwrap();
        profile.runtime_profile.as_mut().unwrap().abi_variant = "other-v1".into();
        lock.packages[0].artifact_sha256 = trait_artifact_sha256(&profile).unwrap();
        assert!(matches!(
            resolve(&lock, &profile),
            Err(TraitEnvironmentError::ProfileArtifactMismatch {
                condition: "abi",
                ..
            })
        ));
        profile.runtime_profile = None;
        assert!(profile.verified_graphics_profile().is_err());
    }

    fn retain_codegen_for_current_impls(artifact: &mut TraitEnvironmentArtifact) {
        let impl_ids = artifact
            .impls
            .iter()
            .map(|exported| exported.impl_identity.as_str())
            .collect::<BTreeSet<_>>();
        artifact
            .codegen_fingerprints
            .retain(|fingerprint| impl_ids.contains(fingerprint.impl_identity.as_str()));
    }

    fn local_constructor(package: &PackageIdentity, name: &str) -> TypeConstructorIdentity {
        TypeConstructorIdentity {
            definition_package: package.clone(),
            module_path: "fixture.types".into(),
            declaration_name: name.into(),
            declaration_id: format!("fixture.types::{name}"),
            arity: 0,
            kind: "newtype".into(),
        }
    }

    #[test]
    fn dependency_merge_is_independent_of_diamonds_and_import_order() {
        let first = repackage(artifact(), package("first", "1.0.0", 'a'));
        let second = repackage(artifact(), package("second", "2.0.0", 'b'));
        let left =
            merge_trait_environments(&[first.clone(), second.clone(), first.clone()]).unwrap();
        let right = merge_trait_environments(&[second, first]).unwrap();
        assert_eq!(left.environment_sha256, right.environment_sha256);
        assert_eq!(
            left.canonical_json().unwrap(),
            right.canonical_json().unwrap()
        );
        assert_eq!(left.packages.len(), 2);
    }

    #[test]
    fn declared_dependencies_must_match_package_set_hash_and_impl_set() {
        let dependency = artifact();
        let dependency_snapshot = merge_trait_environments(std::slice::from_ref(&dependency))
            .expect("dependency snapshot");
        let mut consumer = empty_artifact(package("consumer", "1.0.0", 'c'));
        consumer.dependency_environment_sha256 =
            Some(dependency_snapshot.environment_sha256.clone());
        consumer.dependency_package_identities = dependency_snapshot
            .packages
            .iter()
            .map(PackageIdentity::canonical_id)
            .collect();
        consumer.dependency_impl_identities = dependency_snapshot
            .impls
            .iter()
            .map(|exported| exported.impl_identity.clone())
            .collect();
        merge_trait_environments(&[dependency.clone(), consumer.clone()])
            .expect("matching dependency declaration");

        let mut wrong_hash = consumer.clone();
        wrong_hash.dependency_environment_sha256 = Some("f".repeat(64));
        assert_eq!(
            merge_trait_environments(&[dependency.clone(), wrong_hash])
                .unwrap_err()
                .diagnostic_code(),
            "typeclass.artifact.hash_mismatch"
        );

        let mut missing_impl = consumer.clone();
        missing_impl
            .dependency_impl_identities
            .push("impl:not-published".into());
        assert_eq!(
            merge_trait_environments(&[dependency.clone(), missing_impl])
                .unwrap_err()
                .diagnostic_code(),
            "typeclass.artifact.dependency_missing"
        );

        consumer.dependency_package_identities =
            vec![package("missing", "1.0.0", 'd').canonical_id()];
        assert_eq!(
            merge_trait_environments(&[dependency, consumer])
                .unwrap_err()
                .diagnostic_code(),
            "typeclass.artifact.dependency_missing"
        );
    }

    #[test]
    fn accepts_local_newtype_impl_of_foreign_trait_and_rejects_foreign_pairs() {
        let trait_package = package("trait-owner", "1.0.0", 'a');
        let mut dependency = repackage(artifact(), trait_package);
        dependency.impls.clear();
        dependency.codegen_fingerprints.clear();
        dependency.proof_bindings.clear();
        dependency.refresh_impl_set_sha256().unwrap();

        let implementation_package = package("implementation", "1.0.0", 'b');
        let constructor = local_constructor(&implementation_package, "Local");
        let mut implementation = empty_artifact(implementation_package.clone());
        implementation.type_constructors.push(constructor.clone());
        implementation.impls.push(ImplExport {
            impl_identity: format!(
                "{}::impl:foreign:local",
                implementation_package.canonical_id()
            ),
            definition_package: implementation_package,
            module_path: "fixture.impl".into(),
            trait_identity: dependency.traits[0].identity.clone(),
            self_type: "Local".into(),
            explicit_arguments: vec!["Local".into()],
            input_patterns: vec![nominal_pattern(&constructor), nominal_pattern(&constructor)],
            generic_parameters: vec![],
            requirements: vec![],
            item_implementations: vec![],
        });
        implementation.refresh_impl_set_sha256().unwrap();
        merge_trait_environments(&[dependency.clone(), implementation.clone()]).unwrap();

        let mut uncovered = implementation.clone();
        uncovered.impls[0].impl_identity.push_str(":uncovered");
        uncovered.impls[0].self_type = "display-without-generic".into();
        uncovered.impls[0].generic_parameters = vec!["$g0".into()];
        uncovered.impls[0].input_patterns[0] = CanonicalTypePattern::Generic { index: 0 };
        uncovered.refresh_impl_set_sha256().unwrap();
        assert_eq!(
            merge_trait_environments(&[dependency.clone(), uncovered])
                .unwrap_err()
                .diagnostic_code(),
            "typeclass.impl.orphan"
        );

        implementation.impls[0].input_patterns =
            vec![builtin_pattern("Int"), builtin_pattern("Int")];
        implementation.refresh_impl_set_sha256().unwrap();
        let error = merge_trait_environments(&[dependency, implementation]).unwrap_err();
        assert_eq!(error.diagnostic_code(), "typeclass.impl.orphan");
    }

    #[test]
    fn artifact_boundary_rejects_unknown_constructor_without_package_provenance() {
        let mut artifact = artifact();
        artifact.impls[0].input_patterns[0] = builtin_pattern("UnresolvedExternalType");
        artifact.refresh_impl_set_sha256().unwrap();
        let error = artifact.validate().unwrap_err();
        assert_eq!(
            error.diagnostic_code(),
            "typeclass.artifact.package_identity_invalid"
        );
    }

    #[test]
    fn rejects_blanket_and_concrete_impl_overlap_across_dependencies() {
        let trait_package = package("trait-owner", "1.0.0", 'a');
        let mut dependency = repackage(artifact(), trait_package.clone());
        dependency.impls.truncate(1);
        retain_codegen_for_current_impls(&mut dependency);
        dependency.proof_bindings.clear();
        let blanket = &mut dependency.impls[0];
        blanket.impl_identity = format!("{}::impl:blanket", trait_package.canonical_id());
        blanket.self_type = "$g0".into();
        blanket.explicit_arguments = vec!["$g0".into()];
        blanket.input_patterns = vec![
            CanonicalTypePattern::Generic { index: 0 },
            CanonicalTypePattern::Generic { index: 0 },
        ];
        blanket.generic_parameters = vec!["$g0".into()];
        dependency.codegen_fingerprints[0].impl_identity = blanket.impl_identity.clone();
        dependency.refresh_impl_set_sha256().unwrap();

        let implementation_package = package("implementation", "1.0.0", 'b');
        let constructor = local_constructor(&implementation_package, "Local");
        let mut implementation = empty_artifact(implementation_package.clone());
        implementation.type_constructors.push(constructor.clone());
        implementation.impls.push(ImplExport {
            impl_identity: format!("{}::impl:concrete", implementation_package.canonical_id()),
            definition_package: implementation_package,
            module_path: "fixture.impl".into(),
            trait_identity: dependency.traits[0].identity.clone(),
            self_type: "Local".into(),
            explicit_arguments: vec!["Local".into()],
            input_patterns: vec![nominal_pattern(&constructor), nominal_pattern(&constructor)],
            generic_parameters: vec![],
            requirements: vec![],
            item_implementations: vec![],
        });
        implementation.refresh_impl_set_sha256().unwrap();
        let error = merge_trait_environments(&[dependency, implementation]).unwrap_err();
        assert_eq!(error.diagnostic_code(), "typeclass.impl.overlap");
    }

    #[test]
    fn coherence_uses_structural_impl_heads_independently_of_display_text() {
        let mut blanket = artifact().impls.remove(0);
        blanket.self_type = "not-a-generic-display".into();
        blanket.explicit_arguments = vec!["also-not-generic".into()];
        blanket.generic_parameters = vec!["$g0".into()];
        blanket.input_patterns = vec![
            CanonicalTypePattern::Generic { index: 0 },
            CanonicalTypePattern::Generic { index: 0 },
        ];
        let concrete = artifact().impls.remove(0);
        assert!(impl_heads_overlap(&blanket, &concrete));

        let container = |nested: TypeConstructorIdentity| CanonicalTypePattern::Constructor {
            name: "List".into(),
            identity: None,
            arguments: vec![nominal_pattern(&nested)],
        };
        let first_nested = local_constructor(&package("first", "1.0.0", 'a'), "SameName");
        let second_nested = local_constructor(&package("second", "1.0.0", 'b'), "SameName");
        let mut first = concrete.clone();
        let mut second = concrete;
        first.self_type = "List<SameName>".into();
        second.self_type = "List<SameName>".into();
        first.input_patterns = vec![container(first_nested.clone()), container(first_nested)];
        second.input_patterns = vec![container(second_nested.clone()), container(second_nested)];
        assert!(!impl_heads_overlap(&first, &second));
    }

    #[test]
    fn rejects_invalid_impl_head_generic_indices_and_resource_limits() {
        let mut invalid_index = artifact();
        invalid_index.impls[0].input_patterns[0] = CanonicalTypePattern::Generic { index: 0 };
        assert_eq!(
            invalid_index.validate().unwrap_err().diagnostic_code(),
            "typeclass.artifact.package_identity_invalid"
        );

        let mut too_deep = artifact();
        let mut pattern = builtin_pattern("Int");
        for _ in 0..=MAX_TYPE_PATTERN_DEPTH {
            pattern = CanonicalTypePattern::Structural {
                shape: "slice".into(),
                labels: vec![],
                constants: vec![],
                arguments: vec![pattern],
            };
        }
        too_deep.impls[0].input_patterns[0] = pattern;
        assert_eq!(
            too_deep.validate().unwrap_err().diagnostic_code(),
            "typeclass.artifact.resource_limit"
        );
    }

    #[test]
    fn impl_set_and_projection_policy_changes_invalidate_cache() {
        let mut baseline_artifact = artifact();
        baseline_artifact.impls.truncate(1);
        retain_codegen_for_current_impls(&mut baseline_artifact);
        baseline_artifact.proof_bindings.clear();
        baseline_artifact.refresh_impl_set_sha256().unwrap();
        let baseline = merge_trait_environments(&[baseline_artifact]).unwrap();
        let candidate = merge_trait_environments(&[artifact()]).unwrap();
        let baseline_cache = trait_cache_fingerprint(&baseline, "projection/1").unwrap();
        let candidate_cache = trait_cache_fingerprint(&candidate, "projection/1").unwrap();
        let policy_cache = trait_cache_fingerprint(&baseline, "projection/2").unwrap();
        assert_ne!(baseline_cache.cache_sha256, candidate_cache.cache_sha256);
        assert_ne!(baseline_cache.cache_sha256, policy_cache.cache_sha256);
    }

    #[test]
    fn incremental_impact_distinguishes_body_and_selection_changes_and_keeps_unrelated_packages() {
        let baseline = artifact();
        let unrelated = empty_artifact(package("unrelated", "1.0.0", 'e'));

        let mut body_candidate = baseline.clone();
        let int_codegen = body_candidate
            .codegen_fingerprints
            .iter_mut()
            .find(|entry| entry.impl_identity == "impl:show:int")
            .unwrap();
        int_codegen.implementation_sha256 = "9".repeat(64);
        let body_impact = trait_incremental_impact(
            &[baseline.clone(), unrelated.clone()],
            &[body_candidate.clone(), unrelated.clone()],
        )
        .unwrap();
        assert!(body_impact.selection_invalidated_impls.is_empty());
        assert!(body_impact.selection_invalidated_owners.is_empty());
        assert_eq!(body_impact.codegen_invalidated_slots.len(), 1);
        assert_eq!(body_impact.codegen_invalidated_owners.len(), 1);
        assert_eq!(
            body_impact.invalidated_packages,
            vec![baseline.package.canonical_id()]
        );
        let validated_baseline =
            ValidatedTraitArtifacts::new(vec![baseline.clone(), unrelated.clone()]).unwrap();
        let validated_candidate =
            ValidatedTraitArtifacts::new(vec![body_candidate, unrelated.clone()]).unwrap();
        assert_eq!(
            trait_incremental_impact_validated(&validated_baseline, &validated_candidate),
            body_impact
        );

        let mut selection_candidate = baseline.clone();
        selection_candidate.impls[0].item_implementations[0]
            .implementation_symbol
            .push_str(":changed");
        selection_candidate.refresh_impl_set_sha256().unwrap();
        let selection_impact = trait_incremental_impact(
            &[baseline, unrelated.clone()],
            &[selection_candidate, unrelated],
        )
        .unwrap();
        assert_eq!(selection_impact.selection_invalidated_impls.len(), 1);
        assert_eq!(selection_impact.selection_invalidated_owners.len(), 1);
        assert_eq!(selection_impact.invalidated_packages.len(), 1);
    }

    #[test]
    fn impl_semver_report_uses_the_coherence_snapshot_hash() {
        let mut baseline_artifact = artifact();
        baseline_artifact.impls.truncate(1);
        retain_codegen_for_current_impls(&mut baseline_artifact);
        baseline_artifact.proof_bindings.clear();
        baseline_artifact.refresh_impl_set_sha256().unwrap();
        let baseline = merge_trait_environments(&[baseline_artifact]).unwrap();
        let candidate = merge_trait_environments(&[artifact()]).unwrap();
        let report = trait_impl_semver_report(&baseline, &candidate);
        assert_eq!(
            report.baseline_environment_sha256,
            baseline.environment_sha256
        );
        assert_eq!(
            report.candidate_environment_sha256,
            candidate.environment_sha256
        );
        assert_eq!(report.recommended_bump, "major");
        assert_eq!(report.changes.len(), 1);
        assert_eq!(report.changes[0].kind, "added");
        assert_eq!(
            report.changes[0].compatibility,
            "potentially_breaking_overlap"
        );
    }

    #[test]
    fn resolved_lock_is_deterministic_for_transitive_versions_diamonds_and_reexports() {
        let shared = repackage(artifact(), package("shared", "1.0.0", 'a'));
        let left_v1 = repackage(artifact(), package("left", "1.0.0", 'b'));
        let left_v2 = repackage(artifact(), package("left", "2.0.0", 'c'));
        let right = repackage(artifact(), package("right", "1.0.0", 'd'));
        let shared_id = shared.package.canonical_id();
        let left_v1_id = left_v1.package.canonical_id();
        let left_v2_id = left_v2.package.canonical_id();
        let right_id = right.package.canonical_id();
        let node = |artifact: &TraitEnvironmentArtifact,
                    dependencies: Vec<String>,
                    reexports: Vec<String>| {
            ResolvedPackageNode {
                identity: artifact.package.clone(),
                artifact_sha256: trait_artifact_sha256(artifact).unwrap(),
                dependencies,
                reexported_packages: reexports,
            }
        };
        let lock = PackageResolutionLock {
            schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
            root: package("root", "1.0.0", 'e'),
            direct_dependencies: vec![
                ResolvedDependencyEdge {
                    import_alias: "left_old".into(),
                    package_id: left_v1_id.clone(),
                },
                ResolvedDependencyEdge {
                    import_alias: "left_new".into(),
                    package_id: left_v2_id.clone(),
                },
                ResolvedDependencyEdge {
                    import_alias: "right".into(),
                    package_id: right_id.clone(),
                },
            ],
            packages: vec![
                node(&shared, vec![], vec![]),
                node(&left_v1, vec![shared_id.clone()], vec![]),
                node(&left_v2, vec![shared_id.clone()], vec![]),
                node(&right, vec![shared_id.clone()], vec![shared_id.clone()]),
            ],
        };
        let resolved =
            resolve_trait_artifact_graph(&lock, &[right, left_v2, shared, left_v1]).unwrap();
        let ids = resolved
            .iter()
            .map(|artifact| artifact.package.canonical_id())
            .collect::<Vec<_>>();
        assert_eq!(ids.iter().filter(|id| *id == &shared_id).count(), 1);
        assert!(ids.contains(&left_v1_id));
        assert!(ids.contains(&left_v2_id));
        assert!(ids.contains(&right_id));
        assert!(
            ids.iter().position(|id| id == &shared_id).unwrap()
                < ids.iter().position(|id| id == &right_id).unwrap()
        );
    }

    #[test]
    fn lock_aliases_preserve_package_identity_and_reject_hash_mismatches() {
        let dependency = repackage(artifact(), package("dep", "1.0.0", 'a'));
        let dependency_id = dependency.package.canonical_id();
        let mut lock = PackageResolutionLock {
            schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
            root: package("root", "1.0.0", 'b'),
            direct_dependencies: vec![ResolvedDependencyEdge {
                import_alias: "display_name".into(),
                package_id: dependency_id.clone(),
            }],
            packages: vec![ResolvedPackageNode {
                identity: dependency.package.clone(),
                artifact_sha256: trait_artifact_sha256(&dependency).unwrap(),
                dependencies: vec![],
                reexported_packages: vec![],
            }],
        };
        let first = resolve_trait_artifact_graph(&lock, std::slice::from_ref(&dependency)).unwrap();
        lock.direct_dependencies[0].import_alias = "renamed".into();
        let renamed =
            resolve_trait_artifact_graph(&lock, std::slice::from_ref(&dependency)).unwrap();
        assert_eq!(first[0].package, renamed[0].package);

        lock.packages[0].artifact_sha256 = "f".repeat(64);
        let error = resolve_trait_artifact_graph(&lock, &[dependency]).unwrap_err();
        assert_eq!(error.diagnostic_code(), "typeclass.artifact.hash_mismatch");
    }

    #[test]
    fn rejects_artifact_item_counts_and_lock_depth_beyond_resource_ceilings() {
        let mut oversized = artifact();
        let item = oversized.traits[0].items[0].clone();
        oversized.traits[0].items = vec![item; MAX_ITEMS_PER_TRAIT + 1];
        let error = oversized.validate().unwrap_err();
        assert_eq!(error.diagnostic_code(), "typeclass.artifact.resource_limit");

        let identities = (0..=MAX_DEPENDENCY_DEPTH)
            .map(|index| package(&format!("depth-{index}"), "1.0.0", 'a'))
            .collect::<Vec<_>>();
        let nodes = identities
            .iter()
            .enumerate()
            .map(|(index, identity)| ResolvedPackageNode {
                identity: identity.clone(),
                artifact_sha256: "a".repeat(64),
                dependencies: identities
                    .get(index + 1)
                    .map(|dependency| vec![dependency.canonical_id()])
                    .unwrap_or_default(),
                reexported_packages: vec![],
            })
            .collect::<Vec<_>>();
        let lock = PackageResolutionLock {
            schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
            root: package("root", "1.0.0", 'b'),
            direct_dependencies: vec![ResolvedDependencyEdge {
                import_alias: "deep".into(),
                package_id: identities[0].canonical_id(),
            }],
            packages: nodes,
        };
        let error = lock.validate().unwrap_err();
        assert_eq!(error.diagnostic_code(), "typeclass.artifact.resource_limit");
    }

    #[test]
    fn trait_code_artifact_validates_environment_and_code_hash() {
        let mut code = TraitCodeArtifact {
            schema: TRAIT_CODE_ARTIFACT_SCHEMA.into(),
            package: package("code", "1.0.0", 'c'),
            trait_environment_sha256: "d".repeat(64),
            mir_schema_version: reml_mir::MIR_SCHEMA_VERSION.into(),
            code_sha256: String::new(),
            required_package_code: BTreeMap::new(),
            module: serde_json::json!({
                "schema_version": reml_mir::MIR_SCHEMA_VERSION,
                "target_contract": reml_mir::MirTargetContract::current(),
                "functions": [{"name":"pkg__code__impl__i64__run"}]
            }),
        };
        code.refresh_code_sha256().unwrap();
        let bytes = code.to_canonical_json().unwrap();
        assert_eq!(TraitCodeArtifact::from_json(&bytes).unwrap(), code);

        let mut old_wrapper = code.clone();
        old_wrapper.schema = "reml.trait-code/1".into();
        let error = old_wrapper.validate().unwrap_err();
        assert!(matches!(error, TraitEnvironmentError::SchemaMismatch(_)));

        let mut old_module = code.clone();
        old_module.module["schema_version"] = serde_json::json!("frontend-mir/0.2");
        old_module.refresh_code_sha256().unwrap();
        let error = old_module.validate().unwrap_err();
        assert!(matches!(
            error,
            TraitEnvironmentError::SchemaMismatch(message) if message.contains("module.schema_version")
        ));

        let mut old_target = code.clone();
        old_target.module["target_contract"]["version"] = serde_json::json!("0.2");
        old_target.refresh_code_sha256().unwrap();
        let error = old_target.validate().unwrap_err();
        assert!(matches!(
            error,
            TraitEnvironmentError::SchemaMismatch(message) if message.contains("module.target_contract")
        ));

        code.required_package_code.insert(
            "pkg__provider__seed".into(),
            PackageCodeReference {
                package_id: package("provider", "1.0.0", 'd').canonical_id(),
                kind: PackageCodeKind::ModuleValue,
            },
        );
        let error = code.validate().unwrap_err();
        assert_eq!(error.diagnostic_code(), "typeclass.artifact.hash_mismatch");
        code.refresh_code_sha256().unwrap();
        let bytes = code.to_canonical_json().unwrap();
        assert_eq!(TraitCodeArtifact::from_json(&bytes).unwrap(), code);

        code.module["functions"][0]["name"] = serde_json::json!("tampered");
        let error = code.validate().unwrap_err();
        assert_eq!(error.diagnostic_code(), "typeclass.artifact.hash_mismatch");

        code.refresh_code_sha256().unwrap();
        code.module["functions"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"name":"main"}));
        code.refresh_code_sha256().unwrap();
        let error = code.validate().unwrap_err();
        assert_eq!(
            error.diagnostic_code(),
            "typeclass.artifact.schema_mismatch"
        );
    }
}
