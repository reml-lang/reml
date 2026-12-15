//! `reml-profile-package` runtime-profile interface contract.
//!
//! The core `authored_contract()` excludes this surface. The frontend and backend
//! enable it only through an explicit import of a resolved profile artifact.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiShape, AbiType, ArtifactAbiContractV3, ArtifactKind,
    ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration, ConstructorTagPolicy,
    ExecutionContractV3, ExecutionRouteV3, FailureEnvelope, FingerprintPolicy, FrontendSemantics,
    ProviderRole, RecordField, RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry,
    SurfaceDeclaration, SurfaceKey, TypeDeclaration, TypeDeclarationKind,
};

pub const PROFILE_ID: &str = "reml-profile-package";
pub const PROFILE_NAMESPACE: &str = "profile.package";
pub const ABI_VARIANT: &str = "reml-profile-package-0.1-v1";

const SPEC_OWNER: &str = "runtime/profiles/package/reference.md";
const VALUE_PATHS: &[&str] = &[
    "profile.package.fetch.cleanup_partial",
    "profile.package.fetch.extract",
    "profile.package.fetch.fetch",
    "profile.package.fetch.find_offline",
    "profile.package.fetch.find_offline_with_evidence",
    "profile.package.fetch.store",
    "profile.package.fetch.store_with_evidence",
    "profile.package.fetch.verify",
    "profile.package.index_from_json",
    "profile.package.lock",
    "profile.package.lock_from_json",
    "profile.package.lock_json",
    "profile.package.read_manifest",
    "profile.package.resolve",
    "profile.package.resolve_with_lock",
    "profile.package.update",
    "profile.package.validate",
    "profile.package.verify_profile",
    "profile.package.write_lockfile",
    "profile.package.security.advisories",
    "profile.package.security.deprecate",
    "profile.package.security.minimum_safe_version",
    "profile.package.security.mutation_result",
    "profile.package.security.promote",
    "profile.package.security.restore",
    "profile.package.security.verify_provenance",
    "profile.package.security.yank",
];
const ERROR_VARIANTS: &[&str] = &[
    "InvalidInput",
    "CapabilityDenied",
    "UnsupportedTransport",
    "NotFound",
    "Timeout",
    "LimitExceeded",
    "IntegrityMismatch",
    "SignatureRejected",
    "CacheFailure",
    "ArchiveRejected",
    "ManifestInvalid",
    "Conflict",
    "IoFailure",
    "ResolutionFailed",
    "AdvisoryDatabaseInvalid",
    "ProvenanceRejected",
    "RegistryRejected",
    "RevisionMismatch",
    "ReplayConflict",
    "ProfileMismatch",
    "LockfileInvalid",
    "DowngradePermissionRequired",
    "OfflineCacheMiss",
    "OfflineCacheMismatch",
    "OfflineEvidenceMissing",
    "OfflineEvidenceRejected",
    "OfflineRevocationUnavailable",
];
const EVIDENCE_STATUSES: &[&str] = &["Missing", "Unchecked", "Verified", "Rejected"];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = vec![
        record_type_surface(
            "ArtifactIdentity",
            vec![
                field("algorithm", named("Str"), 0),
                field("digest", named("Str"), 1),
                field("size", named("USize"), 2),
            ],
        ),
        record_type_surface(
            "ArtifactRef",
            vec![
                field("identity", named("ArtifactIdentity"), 0),
                field("locations", list(named("Str")), 1),
            ],
        ),
        opaque_type_surface("CachedArtifact"),
        sum_type_surface("CacheEvidenceStatus", EVIDENCE_STATUSES),
        record_type_surface(
            "OfflineCachePolicy",
            vec![
                field("require_signature", named("Bool"), 0),
                field("require_provenance", named("Bool"), 1),
                field("require_fresh_revocation", named("Bool"), 2),
                field("trusted_roots", list(named("Str")), 3),
                field("revoked_roots", list(named("Str")), 4),
            ],
        ),
        record_type_surface(
            "OfflineCacheHit",
            vec![
                field("artifact", named("CachedArtifact"), 0),
                field("signature", named("CacheEvidenceStatus"), 1),
                field("provenance", named("CacheEvidenceStatus"), 2),
            ],
        ),
        record_type_surface(
            "CleanupReport",
            vec![
                field("removed_entries", named("USize"), 0),
                field("removed_bytes", named("USize"), 1),
            ],
        ),
        opaque_type_surface("DownloadedArtifact"),
        record_type_surface(
            "ExtractLimits",
            vec![
                field("max_files", named("USize"), 0),
                field("max_total_bytes", named("USize"), 1),
                field("max_path_bytes", named("USize"), 2),
                field("max_depth", named("USize"), 3),
            ],
        ),
        record_type_surface(
            "FetchOptions",
            vec![
                field("deadline", named("Deadline"), 0),
                field("max_bytes", named("USize"), 1),
                field("max_redirects", named("USize"), 2),
            ],
        ),
        opaque_type_surface("Lockfile"),
        opaque_type_surface("LockfileStore"),
        record_type_surface(
            "LockfileWriteOptions",
            vec![
                field("deadline", named("Deadline"), 0),
                field("max_bytes", named("USize"), 1),
                field("expected_previous_digest", option(named("Str")), 2),
            ],
        ),
        record_type_surface(
            "ManifestValidationPolicy",
            vec![
                field("max_dependencies", named("USize"), 0),
                field("max_requirement_bytes", named("USize"), 1),
                field("max_profiles", named("USize"), 2),
            ],
        ),
        record_type_surface("PackageCache", vec![field("root", named("Path"), 0)]),
        sum_type_surface("PackageError", ERROR_VARIANTS),
        record_type_surface(
            "PackageManifest",
            vec![
                field("name", named("Str"), 0),
                field("version", named("Str"), 1),
                field("dependencies", list(named("PackageRequirement")), 2),
            ],
        ),
        opaque_type_surface("PackageResolution"),
        opaque_type_surface("PackageTree"),
        opaque_type_surface("VerifiedArtifact"),
        record_type_surface(
            "Advisory",
            vec![
                field("id", named("Str"), 0),
                field("package", named("PackageName"), 1),
                field("affected", named("VersionReq"), 2),
                field("severity", named("USize"), 3),
                field("summary", named("Str"), 4),
            ],
        ),
        opaque_type_surface("AdvisoryDatabase"),
        opaque_type_surface("PackageIndex"),
        record_type_surface("PackageName", vec![field("canonical", named("Str"), 0)]),
        record_type_surface(
            "PackageProfileId",
            vec![field("canonical", named("Str"), 0)],
        ),
        record_type_surface(
            "PackageRequirement",
            vec![
                field("package", named("PackageName"), 0),
                field("requirement", named("VersionReq"), 1),
            ],
        ),
        record_type_surface(
            "PackageRelease",
            vec![
                field("package", named("PackageName"), 0),
                field("version", named("PackageVersion"), 1),
            ],
        ),
        record_type_surface("PackageVersion", vec![field("canonical", named("Str"), 0)]),
        opaque_type_surface("Provenance"),
        opaque_type_surface("RegistryAuthority"),
        record_type_surface(
            "RegistryMutationOptions",
            vec![
                field("deadline", named("Deadline"), 0),
                field("idempotency_key", named("Str"), 1),
                field("expected_revision", named("Str"), 2),
            ],
        ),
        record_type_surface(
            "RegistryMutationReceipt",
            vec![
                field("operation", named("Str"), 0),
                field("before_revision", named("Str"), 1),
                field("revision", named("Str"), 2),
            ],
        ),
        sum_type_surface("ReleaseChannel", &["Stable", "Beta", "Canary"]),
        record_type_surface(
            "ResolvePolicy",
            vec![
                field("deadline", named("Deadline"), 0),
                field("max_candidates", named("USize"), 1),
                field("max_backtracks", named("USize"), 2),
                field("allow_prerelease", named("Bool"), 3),
            ],
        ),
        record_type_surface(
            "TrustPolicy",
            vec![
                field("trusted_roots", list(named("Str")), 0),
                field("require_transparency", named("Bool"), 1),
                field("max_statements", named("USize"), 2),
            ],
        ),
        opaque_type_surface("ValidatedManifest"),
        record_type_surface(
            "UpdateRequest",
            vec![
                field("package", named("PackageName"), 0),
                field("requirement", named("VersionReq"), 1),
                field("expected_lock_digest", named("Str"), 2),
                field("allow_downgrade", named("Bool"), 3),
            ],
        ),
        record_type_surface("VersionReq", vec![field("canonical", named("Str"), 0)]),
    ];
    surfaces.extend(
        ERROR_VARIANTS
            .iter()
            .enumerate()
            .map(|(tag, variant)| constructor_surface("PackageError", variant, tag as u32)),
    );
    surfaces.extend(
        EVIDENCE_STATUSES
            .iter()
            .enumerate()
            .map(|(tag, variant)| constructor_surface("CacheEvidenceStatus", variant, tag as u32)),
    );
    surfaces.extend(
        ["Stable", "Beta", "Canary"]
            .iter()
            .enumerate()
            .map(|(tag, variant)| constructor_surface("ReleaseChannel", variant, tag as u32)),
    );
    surfaces.extend(VALUE_PATHS.iter().map(|path| value_surface(path)));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .filter(|surface| surface.category != StdlibCategory::Value)
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: None,
            binding: FrontendBinding::None,
            registration_phase: if surface.category == StdlibCategory::Constructor {
                RegistrationPhase::Constructor
            } else {
                RegistrationPhase::StdlibType
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_profile_package_types".into(),
        })
        .chain(VALUE_PATHS.iter().map(|path| FrontendSemantics {
            surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            signature: Some(signature(path)),
            binding: FrontendBinding::Generated,
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_profile_package_contract".into(),
        }))
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    let mut execution = VALUE_PATHS
        .iter()
        .map(|path| value_execution(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = VALUE_PATHS
        .iter()
        .map(|path| value_abi(path))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));

    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

pub fn direct_symbol(path: &str) -> Option<&'static str> {
    match path {
        "profile.package.fetch.cleanup_partial" => {
            Some("reml_profile_package_fetch_cleanup_partial_v1")
        }
        "profile.package.fetch.extract" => Some("reml_profile_package_fetch_extract_v1"),
        "profile.package.fetch.fetch" => Some("reml_profile_package_fetch_fetch_v1"),
        "profile.package.fetch.find_offline" => Some("reml_profile_package_fetch_find_offline_v1"),
        "profile.package.fetch.find_offline_with_evidence" => {
            Some("reml_profile_package_fetch_find_offline_with_evidence_v1")
        }
        "profile.package.fetch.store" => Some("reml_profile_package_fetch_store_v1"),
        "profile.package.fetch.store_with_evidence" => {
            Some("reml_profile_package_fetch_store_with_evidence_v1")
        }
        "profile.package.fetch.verify" => Some("reml_profile_package_fetch_verify_v1"),
        "profile.package.index_from_json" => Some("reml_profile_package_index_from_json_v1"),
        "profile.package.lock" => Some("reml_profile_package_lock_v1"),
        "profile.package.lock_from_json" => Some("reml_profile_package_lock_from_json_v1"),
        "profile.package.lock_json" => Some("reml_profile_package_lock_json_v1"),
        "profile.package.read_manifest" => Some("reml_profile_package_read_manifest_v1"),
        "profile.package.resolve" => Some("reml_profile_package_resolve_v1"),
        "profile.package.resolve_with_lock" => Some("reml_profile_package_resolve_with_lock_v1"),
        "profile.package.update" => Some("reml_profile_package_update_v1"),
        "profile.package.validate" => Some("reml_profile_package_validate_v1"),
        "profile.package.verify_profile" => Some("reml_profile_package_verify_profile_v1"),
        "profile.package.write_lockfile" => Some("reml_profile_package_write_lockfile_v1"),
        "profile.package.security.advisories" => {
            Some("reml_profile_package_security_advisories_v1")
        }
        "profile.package.security.deprecate" => Some("reml_profile_package_security_deprecate_v1"),
        "profile.package.security.minimum_safe_version" => {
            Some("reml_profile_package_security_minimum_safe_version_v1")
        }
        "profile.package.security.mutation_result" => {
            Some("reml_profile_package_security_mutation_result_v1")
        }
        "profile.package.security.promote" => Some("reml_profile_package_security_promote_v1"),
        "profile.package.security.restore" => Some("reml_profile_package_security_restore_v1"),
        "profile.package.security.verify_provenance" => {
            Some("reml_profile_package_security_verify_provenance_v1")
        }
        "profile.package.security.yank" => Some("reml_profile_package_security_yank_v1"),
        _ => None,
    }
}

fn signature(path: &str) -> Signature {
    let result = |ok| TypeExpr::named("Result", vec![ok, named("PackageError")]);
    let (parameters, output, effects, ownership) = match path {
        "profile.package.fetch.cleanup_partial" => (
            vec![parameter("cache", named("PackageCache"))],
            result(named("CleanupReport")),
            vec!["io"],
            vec![Ownership::Borrowed],
        ),
        "profile.package.fetch.extract" => (
            vec![
                parameter("artifact", named("CachedArtifact")),
                parameter("destination", named("Path")),
                parameter("limits", named("ExtractLimits")),
            ],
            result(named("PackageTree")),
            vec!["io"],
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "profile.package.fetch.fetch" => (
            vec![
                parameter("artifact", named("ArtifactRef")),
                parameter("options", named("FetchOptions")),
            ],
            result(named("DownloadedArtifact")),
            vec!["net", "io.async"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.package.fetch.find_offline" => (
            vec![
                parameter("cache", named("PackageCache")),
                parameter("identity", named("ArtifactIdentity")),
            ],
            result(option(named("CachedArtifact"))),
            vec!["io"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.package.fetch.find_offline_with_evidence" => (
            vec![
                parameter("cache", named("PackageCache")),
                parameter("identity", named("ArtifactIdentity")),
                parameter("policy", named("OfflineCachePolicy")),
            ],
            result(named("OfflineCacheHit")),
            vec!["io"],
            vec![Ownership::Borrowed; 3],
        ),
        "profile.package.fetch.store_with_evidence" => (
            vec![
                parameter("cache", named("PackageCache")),
                parameter("artifact", named("VerifiedArtifact")),
                parameter("evidence", named("Str")),
            ],
            result(named("CachedArtifact")),
            vec!["io"],
            vec![Ownership::Borrowed, Ownership::Owned, Ownership::Borrowed],
        ),
        "profile.package.fetch.store" => (
            vec![
                parameter("cache", named("PackageCache")),
                parameter("artifact", named("VerifiedArtifact")),
            ],
            result(named("CachedArtifact")),
            vec!["io"],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "profile.package.fetch.verify" => (
            vec![
                parameter("artifact", named("DownloadedArtifact")),
                parameter("expected", named("ArtifactIdentity")),
            ],
            result(named("VerifiedArtifact")),
            vec!["io", "security"],
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "profile.package.index_from_json" => (
            vec![parameter("snapshot", named("Str"))],
            result(named("PackageIndex")),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "profile.package.lock_from_json" => (
            vec![parameter("document", named("Str"))],
            result(named("Lockfile")),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "profile.package.lock_json" => (
            vec![parameter("lockfile", named("Lockfile"))],
            result(named("Str")),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "profile.package.lock" => (
            vec![parameter("resolution", named("PackageResolution"))],
            named("Lockfile"),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "profile.package.read_manifest" => (
            vec![parameter("path", named("Path"))],
            result(named("PackageManifest")),
            vec!["io"],
            vec![Ownership::Borrowed],
        ),
        "profile.package.resolve" => (
            vec![
                parameter("manifest", named("ValidatedManifest")),
                parameter("index", named("PackageIndex")),
                parameter("policy", named("ResolvePolicy")),
            ],
            result(named("PackageResolution")),
            vec!["net"],
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "profile.package.resolve_with_lock" => (
            vec![
                parameter("manifest", named("ValidatedManifest")),
                parameter("index", named("PackageIndex")),
                parameter("lockfile", named("Lockfile")),
                parameter("policy", named("ResolvePolicy")),
                parameter("allow_downgrade", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            result(named("PackageResolution")),
            Vec::new(),
            vec![Ownership::Borrowed; 5],
        ),
        "profile.package.update" => (
            vec![
                parameter("lockfile", named("Lockfile")),
                parameter("request", named("UpdateRequest")),
                parameter("index", named("PackageIndex")),
                parameter("policy", named("ResolvePolicy")),
            ],
            result(named("Lockfile")),
            vec!["net"],
            vec![Ownership::Borrowed; 4],
        ),
        "profile.package.validate" => (
            vec![
                parameter("manifest", named("PackageManifest")),
                parameter("profile", named("PackageProfileId")),
                parameter("policy", named("ManifestValidationPolicy")),
            ],
            result(named("ValidatedManifest")),
            Vec::new(),
            vec![Ownership::Borrowed; 3],
        ),
        "profile.package.verify_profile" => (
            vec![
                parameter("lockfile", named("Lockfile")),
                parameter("profile", named("PackageProfileId")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
            vec![Ownership::Borrowed; 2],
        ),
        "profile.package.write_lockfile" => (
            vec![
                parameter("store", named("LockfileStore")),
                parameter("path", named("Path")),
                parameter("lockfile", named("Lockfile")),
                parameter("options", named("LockfileWriteOptions")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec!["io"],
            vec![Ownership::Borrowed; 4],
        ),
        "profile.package.security.advisories" => (
            vec![
                parameter("lockfile", named("Lockfile")),
                parameter("database", named("AdvisoryDatabase")),
            ],
            result(list(named("Advisory"))),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.package.security.deprecate" => (
            vec![
                parameter("authority", named("RegistryAuthority")),
                parameter("release", named("PackageRelease")),
                parameter("message", named("Str")),
                parameter("options", named("RegistryMutationOptions")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec!["registry"],
            vec![Ownership::Borrowed; 4],
        ),
        "profile.package.security.minimum_safe_version" => (
            vec![
                parameter("package", named("PackageName")),
                parameter("requirement", named("VersionReq")),
                parameter("database", named("AdvisoryDatabase")),
            ],
            result(named("PackageVersion")),
            Vec::new(),
            vec![Ownership::Borrowed; 3],
        ),
        "profile.package.security.mutation_result" => (
            vec![
                parameter("authority", named("RegistryAuthority")),
                parameter("release", named("PackageRelease")),
                parameter("idempotency_key", named("Str")),
            ],
            result(option(named("RegistryMutationReceipt"))),
            vec!["registry"],
            vec![Ownership::Borrowed; 3],
        ),
        "profile.package.security.promote" => (
            vec![
                parameter("authority", named("RegistryAuthority")),
                parameter("release", named("PackageRelease")),
                parameter("channel", named("ReleaseChannel")),
                parameter("options", named("RegistryMutationOptions")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec!["registry"],
            vec![Ownership::Borrowed; 4],
        ),
        "profile.package.security.restore" => (
            vec![
                parameter("authority", named("RegistryAuthority")),
                parameter("release", named("PackageRelease")),
                parameter("options", named("RegistryMutationOptions")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec!["registry"],
            vec![Ownership::Borrowed; 3],
        ),
        "profile.package.security.verify_provenance" => (
            vec![
                parameter("artifact", named("VerifiedArtifact")),
                parameter("policy", named("TrustPolicy")),
            ],
            result(named("Provenance")),
            vec!["security"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.package.security.yank" => (
            vec![
                parameter("authority", named("RegistryAuthority")),
                parameter("release", named("PackageRelease")),
                parameter("reason", named("Str")),
                parameter("options", named("RegistryMutationOptions")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec!["registry"],
            vec![Ownership::Borrowed; 4],
        ),
        _ => unreachable!("fixed profile package path"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: Vec::new(),
        parameters,
        result: output,
        effects: EffectSet {
            effects: effects.into_iter().map(str::to_string).collect(),
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn value_execution(path: &str) -> ExecutionContractV3 {
    let slice_owner = if matches!(
        path,
        "profile.package.fetch.find_offline_with_evidence"
            | "profile.package.fetch.store_with_evidence"
    ) {
        "N161"
    } else if matches!(
        path,
        "profile.package.index_from_json"
            | "profile.package.lock_from_json"
            | "profile.package.lock_json"
            | "profile.package.resolve_with_lock"
    ) {
        "N156"
    } else if matches!(
        path,
        "profile.package.update"
            | "profile.package.validate"
            | "profile.package.verify_profile"
            | "profile.package.write_lockfile"
    ) {
        "P50-package-delivery-runtime-profile-multi-layer-gap-003"
    } else if path == "profile.package.resolve" || path.starts_with("profile.package.security.") {
        "P50-package-delivery-runtime-profile-multi-layer-gap-002"
    } else {
        "P50-package-delivery-runtime-profile-multi-layer-gap-001"
    };
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "resolved reml-profile-package artifactのversioned ABIで提供".into(),
            owner: "PROFILE-PACKAGE".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "profile ABI majorまたはprovider identityが変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "このruntime-profile sliceでは未監査".into(),
            owner: slice_owner.into(),
            evidence: Vec::new(),
            reopen_condition: "対象engine/provider fixtureを追加する".into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:profile:{PROFILE_ID}:value:{path}")),
        },
        availability: AvailabilityContract {
            engines: vec![
                supported(Engine::Frontend, "compiler/analysis/src/typeck/driver.rs"),
                supported(Engine::DirectRuntime, "runtime/profiles/package/src/mod.rs"),
                supported(
                    Engine::LlvmAot,
                    "compiler/backend/llvm/src/builtin_api_routes.rs",
                ),
                not_audited(Engine::Jit),
                not_audited(Engine::Interpreter),
                EngineAvailability {
                    engine: Engine::Wasm,
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "profile.package.unsupported_target".into(),
                        owner: "PROFILE-PACKAGE".into(),
                        evidence: Vec::new(),
                        reopen_condition: "compatible Wasm package hostとexecution証拠を追加する"
                            .into(),
                    },
                },
            ],
            targets: vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Supported,
                        reason: "Darwin arm64 profile provider staticlib ABI".into(),
                        owner: "PROFILE-PACKAGE".into(),
                        evidence: vec!["runtime/profiles/package/src/mod.rs".into()],
                        reopen_condition: "Darwin providerまたはABIが変化する".into(),
                    },
                },
                TargetAvailability {
                    target: "wasm32-*".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "profile.package.unsupported_target".into(),
                        owner: "PROFILE-PACKAGE".into(),
                        evidence: Vec::new(),
                        reopen_condition: "compatible package hostを追加する".into(),
                    },
                },
            ],
            required_features: vec![PROFILE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/profiles/package/src/mod.rs".into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: slice_owner.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_runtime_profile_direct_symbol"
                .into(),
    }
}

fn value_abi(path: &str) -> ArtifactAbiContractV3 {
    let value = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_profile_package_value_v1".into(),
        },
        ownership,
    };
    let parameters = match path {
        "profile.package.fetch.cleanup_partial" => vec![value("cache", Ownership::Borrowed)],
        "profile.package.fetch.extract" => vec![
            value("artifact", Ownership::Borrowed),
            value("destination", Ownership::Borrowed),
            value("limits", Ownership::Borrowed),
        ],
        "profile.package.fetch.fetch" => vec![
            value("artifact", Ownership::Borrowed),
            value("options", Ownership::Borrowed),
        ],
        "profile.package.fetch.find_offline" => vec![
            value("cache", Ownership::Borrowed),
            value("identity", Ownership::Borrowed),
        ],
        "profile.package.fetch.find_offline_with_evidence" => vec![
            value("cache", Ownership::Borrowed),
            value("identity", Ownership::Borrowed),
            value("policy", Ownership::Borrowed),
        ],
        "profile.package.fetch.store_with_evidence" => vec![
            value("cache", Ownership::Borrowed),
            value("artifact", Ownership::Owned),
            value("evidence", Ownership::Borrowed),
        ],
        "profile.package.fetch.store" => vec![
            value("cache", Ownership::Borrowed),
            value("artifact", Ownership::Owned),
        ],
        "profile.package.fetch.verify" => vec![
            value("artifact", Ownership::Owned),
            value("expected", Ownership::Borrowed),
        ],
        "profile.package.index_from_json" => vec![value("snapshot", Ownership::Borrowed)],
        "profile.package.lock_from_json" => vec![value("document", Ownership::Borrowed)],
        "profile.package.lock_json" => vec![value("lockfile", Ownership::Borrowed)],
        "profile.package.lock" => vec![value("resolution", Ownership::Borrowed)],
        "profile.package.read_manifest" => vec![value("path", Ownership::Borrowed)],
        "profile.package.resolve" => vec![
            value("manifest", Ownership::Borrowed),
            value("index", Ownership::Borrowed),
            value("policy", Ownership::Borrowed),
        ],
        "profile.package.resolve_with_lock" => vec![
            value("manifest", Ownership::Borrowed),
            value("index", Ownership::Borrowed),
            value("lockfile", Ownership::Borrowed),
            value("policy", Ownership::Borrowed),
            value("allow_downgrade", Ownership::Borrowed),
        ],
        "profile.package.update" => vec![
            value("lockfile", Ownership::Borrowed),
            value("request", Ownership::Borrowed),
            value("index", Ownership::Borrowed),
            value("policy", Ownership::Borrowed),
        ],
        "profile.package.validate" => vec![
            value("manifest", Ownership::Borrowed),
            value("profile", Ownership::Borrowed),
            value("policy", Ownership::Borrowed),
        ],
        "profile.package.verify_profile" => vec![
            value("lockfile", Ownership::Borrowed),
            value("profile", Ownership::Borrowed),
        ],
        "profile.package.write_lockfile" => vec![
            value("store", Ownership::Borrowed),
            value("path", Ownership::Borrowed),
            value("lockfile", Ownership::Borrowed),
            value("options", Ownership::Borrowed),
        ],
        "profile.package.security.advisories" => vec![
            value("lockfile", Ownership::Borrowed),
            value("database", Ownership::Borrowed),
        ],
        "profile.package.security.deprecate" => vec![
            value("authority", Ownership::Borrowed),
            value("release", Ownership::Borrowed),
            value("message", Ownership::Borrowed),
            value("options", Ownership::Borrowed),
        ],
        "profile.package.security.minimum_safe_version" => vec![
            value("package", Ownership::Borrowed),
            value("requirement", Ownership::Borrowed),
            value("database", Ownership::Borrowed),
        ],
        "profile.package.security.mutation_result" => vec![
            value("authority", Ownership::Borrowed),
            value("release", Ownership::Borrowed),
            value("idempotency_key", Ownership::Borrowed),
        ],
        "profile.package.security.promote" => vec![
            value("authority", Ownership::Borrowed),
            value("release", Ownership::Borrowed),
            value("channel", Ownership::Borrowed),
            value("options", Ownership::Borrowed),
        ],
        "profile.package.security.restore" => vec![
            value("authority", Ownership::Borrowed),
            value("release", Ownership::Borrowed),
            value("options", Ownership::Borrowed),
        ],
        "profile.package.security.verify_provenance" => vec![
            value("artifact", Ownership::Borrowed),
            value("policy", Ownership::Borrowed),
        ],
        "profile.package.security.yank" => vec![
            value("authority", Ownership::Borrowed),
            value("release", Ownership::Borrowed),
            value("reason", Ownership::Borrowed),
            value("options", Ownership::Borrowed),
        ],
        _ => unreachable!("fixed profile package path"),
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:profile:{PROFILE_ID}:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: AbiType::Pointer {
                mutable: true,
                pointee: "reml_profile_package_value_v1".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "aarch64-apple-darwin".into(),
            feature_condition: vec![PROFILE_ID.into()],
            symbol: direct_symbol(path).expect("fixed path").into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: ABI_VARIANT.into(),
            source_owner: "runtime/profiles/package/src/mod.rs".into(),
            implementation_hook: Some(format!("{PROFILE_ID}@0.1.0")),
        }],
        runtime_owner: "runtime/profiles/package/src/mod.rs".into(),
        native_owner: "runtime-profile-artifact:reml-profile-package".into(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: path
            .rsplit_once('.')
            .map(|(ns, _)| ns)
            .unwrap_or(PROFILE_NAMESPACE)
            .into(),
        catalog_family: "profile-package".into(),
        subfamily: path
            .strip_prefix("profile.package.")
            .and_then(|suffix| suffix.split_once('.').map(|(head, _)| head.into())),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}
fn opaque_type_surface(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("runtime-profiles/reml-profile-package:{name}"),
        },
    )
}
fn sum_type_surface(name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Sum {
            constructors: variants
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("{name}::{variant}"),
                    )
                })
                .collect(),
        },
    )
}
fn record_type_surface(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, TypeDeclarationKind::Record { fields })
}
fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-package".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}
fn constructor_surface(owner: &str, variant: &str, tag: u32) -> SurfaceCatalogEntry {
    let path = format!("{owner}::{variant}");
    let parameters = if owner == "PackageError"
        && (variant == "DowngradePermissionRequired" || variant.starts_with("Offline"))
    {
        vec![named("Str")]
    } else {
        Vec::new()
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        canonical_path: path,
        category: StdlibCategory::Constructor,
        stability: Stability::Experimental,
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-package".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters,
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}
fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}
fn list(inner: TypeExpr) -> TypeExpr {
    TypeExpr::named("List", vec![inner])
}
fn option(inner: TypeExpr) -> TypeExpr {
    TypeExpr::named("Option", vec![inner])
}
fn parameter(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}
fn field(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_package_catalog_is_independent_complete_and_versioned() {
        let profile = catalog_contract();
        super::super::validate_contract_v3(&profile).expect("profile package contract valid");
        assert_eq!(profile.surfaces.len(), 99);
        assert_eq!(profile.frontend.len(), 99);
        assert_eq!(profile.execution.len(), 27);
        assert_eq!(profile.artifact_abis.len(), 27);
        assert!(profile
            .artifact_abis
            .iter()
            .flat_map(|abi| &abi.providers)
            .all(|provider| provider.abi_variant == ABI_VARIANT));
    }

    #[test]
    fn trust_transitions_consume_only_unverified_stages() {
        let profile = catalog_contract();
        let ownership = |path: &str| {
            profile
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .expect("signature")
                .ownership
                .parameters
                .clone()
        };
        assert_eq!(
            ownership("profile.package.fetch.verify"),
            vec![Ownership::Owned, Ownership::Borrowed]
        );
        assert_eq!(
            ownership("profile.package.fetch.store"),
            vec![Ownership::Borrowed, Ownership::Owned]
        );
        assert!(profile
            .surfaces
            .iter()
            .filter(|surface| surface.category == StdlibCategory::Type)
            .all(|surface| !matches!(
                &surface.declaration,
                SurfaceDeclaration::Type(TypeDeclaration {
                    declaration: TypeDeclarationKind::Opaque { .. },
                    ..
                })
            ) || !profile.surfaces.iter().any(|candidate| candidate.category
                == StdlibCategory::Constructor
                && candidate
                    .canonical_path
                    .starts_with(&format!("{}::", surface.canonical_path)))));
    }

    #[test]
    fn security_resolver_borrows_snapshots_and_requires_explicit_mutation_authority() {
        let profile = catalog_contract();
        let frontend = |path: &str| {
            profile
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .expect("signature")
        };
        assert_eq!(frontend("profile.package.resolve").parameters.len(), 3);
        assert_eq!(
            frontend("profile.package.security.deprecate")
                .parameters
                .len(),
            4
        );
        assert_eq!(
            frontend("profile.package.security.restore")
                .parameters
                .len(),
            3
        );
        assert!(profile.surfaces.iter().any(|surface| {
            surface.canonical_path == "ReleaseChannel::Canary"
                && surface.category == StdlibCategory::Constructor
        }));
        assert!(VALUE_PATHS.iter().all(|path| direct_symbol(path).is_some()));
    }

    #[test]
    fn workflow_contract_preserves_profile_identity_and_explicit_write_capability() {
        let profile = catalog_contract();
        let frontend = |path: &str| {
            profile
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .expect("signature")
        };
        assert_eq!(frontend("profile.package.update").parameters.len(), 4);
        assert_eq!(frontend("profile.package.validate").parameters.len(), 3);
        assert_eq!(
            frontend("profile.package.verify_profile").parameters.len(),
            2
        );
        assert_eq!(
            frontend("profile.package.write_lockfile").parameters.len(),
            4
        );
        assert!(profile.surfaces.iter().any(|surface| {
            surface.canonical_path == "PackageProfileId" && surface.category == StdlibCategory::Type
        }));
        assert!(VALUE_PATHS.iter().all(|path| direct_symbol(path).is_some()));
    }
}
