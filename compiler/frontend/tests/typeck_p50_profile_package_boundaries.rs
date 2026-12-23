use reml_api_ids::StdApiId;
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn resolved_profile() -> (
    reml_contracts::trait_environment::TraitEnvironmentArtifact,
    PackageResolutionLock,
) {
    let provider_source = parse("module Profile.Package\npub trait PackageProviderMarker {}");
    let provider_report =
        TypecheckDriver::infer_module(Some(&provider_source), &TypecheckConfig::default());
    assert!(
        provider_report.is_success(),
        "{:?}",
        provider_report.violations
    );
    let package = PackageIdentity {
        name: "reml-profile-package".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-package".into(),
        checksum_sha256: "a".repeat(64),
    };
    let artifact = export_trait_environment(
        &provider_source,
        &provider_report.typed_module,
        package.clone(),
        "profile.package",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "profile-package:test".into(),
        },
    )
    .expect("profile package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "PackageProfile".into(),
            package_id: package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: package,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    (artifact, lock)
}

#[test]
fn profile_package_does_not_resolve_as_a_core_surface_without_an_artifact() {
    let module = parse("use package(PackageProfile).profile.package as Package\nfn read(path: Path) -> Result<PackageManifest, PackageError> { Package.read_manifest(path) }");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_package_profile_artifact_enables_package_apis() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        r#"
use package(PackageProfile).profile.package as Package
use package(PackageProfile).profile.package.fetch as Fetch
use package(PackageProfile).profile.package.security as Security
fn cleanup(cache: PackageCache) -> Result<CleanupReport, PackageError> { Fetch.cleanup_partial(cache) }
fn extract(artifact: CachedArtifact, destination: Path, limits: ExtractLimits) -> Result<PackageTree, PackageError> { Fetch.extract(artifact, destination, limits) }
fn fetch(artifact: ArtifactRef, options: FetchOptions) -> Result<DownloadedArtifact, PackageError> { Fetch.fetch(artifact, options) }
fn offline(cache: PackageCache, identity: ArtifactIdentity) -> Result<Option<CachedArtifact>, PackageError> { Fetch.find_offline(cache, identity) }
fn offline_with_evidence(cache: PackageCache, identity: ArtifactIdentity, policy: OfflineCachePolicy) -> Result<OfflineCacheHit, PackageError> { Fetch.find_offline_with_evidence(cache, identity, policy) }
fn store(cache: PackageCache, artifact: VerifiedArtifact) -> Result<CachedArtifact, PackageError> { Fetch.store(cache, artifact) }
fn store_with_evidence(cache: PackageCache, artifact: VerifiedArtifact, evidence: string) -> Result<CachedArtifact, PackageError> { Fetch.store_with_evidence(cache, artifact, evidence) }
fn verify(artifact: DownloadedArtifact, expected: ArtifactIdentity) -> Result<VerifiedArtifact, PackageError> { Fetch.verify(artifact, expected) }
fn index_from_json(snapshot: string) -> Result<PackageIndex, PackageError> { Package.index_from_json(snapshot) }
fn lock_from_json(document: string) -> Result<Lockfile, PackageError> { Package.lock_from_json(document) }
fn lock_json(lockfile: Lockfile) -> Result<string, PackageError> { Package.lock_json(lockfile) }
fn lock_value(resolution: PackageResolution) -> Lockfile { Package.lock(resolution) }
fn manifest(path: Path) -> Result<PackageManifest, PackageError> { Package.read_manifest(path) }
fn resolve(manifest: ValidatedManifest, index: PackageIndex, policy: ResolvePolicy) -> Result<PackageResolution, PackageError> { Package.resolve(manifest, index, policy) }
fn resolve_with_lock(manifest: ValidatedManifest, index: PackageIndex, previous: Lockfile, policy: ResolvePolicy, permit: bool) -> Result<PackageResolution, PackageError> { Package.resolve_with_lock(manifest, index, previous, policy, permit) }
fn update(lockfile: Lockfile, request: UpdateRequest, index: PackageIndex, policy: ResolvePolicy) -> Result<Lockfile, PackageError> { Package.update(lockfile, request, index, policy) }
fn validate(manifest: PackageManifest, profile: PackageProfileId, policy: ManifestValidationPolicy) -> Result<ValidatedManifest, PackageError> { Package.validate(manifest, profile, policy) }
fn verify_profile(lockfile: Lockfile, profile: PackageProfileId) -> Result<Unit, PackageError> { Package.verify_profile(lockfile, profile) }
fn write_lockfile(store: LockfileStore, path: Path, lockfile: Lockfile, options: LockfileWriteOptions) -> Result<Unit, PackageError> { Package.write_lockfile(store, path, lockfile, options) }
fn advisories(lockfile: Lockfile, database: AdvisoryDatabase) -> Result<List<Advisory>, PackageError> { Security.advisories(lockfile, database) }
fn deprecate(authority: RegistryAuthority, release: PackageRelease, message: string, options: RegistryMutationOptions) -> Result<Unit, PackageError> { Security.deprecate(authority, release, message, options) }
fn mutation_result(authority: RegistryAuthority, release: PackageRelease, key: string) -> Result<Option<RegistryMutationReceipt>, PackageError> { Security.mutation_result(authority, release, key) }
fn minimum_safe_version(package: PackageName, requirement: VersionReq, database: AdvisoryDatabase) -> Result<PackageVersion, PackageError> { Security.minimum_safe_version(package, requirement, database) }
fn promote(authority: RegistryAuthority, release: PackageRelease, channel: ReleaseChannel, options: RegistryMutationOptions) -> Result<Unit, PackageError> { Security.promote(authority, release, channel, options) }
fn restore(authority: RegistryAuthority, release: PackageRelease, options: RegistryMutationOptions) -> Result<Unit, PackageError> { Security.restore(authority, release, options) }
fn provenance(artifact: VerifiedArtifact, policy: TrustPolicy) -> Result<Provenance, PackageError> { Security.verify_provenance(artifact, policy) }
fn yank(authority: RegistryAuthority, release: PackageRelease, reason: string, options: RegistryMutationOptions) -> Result<Unit, PackageError> { Security.yank(authority, release, reason, options) }
"#,
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved package profile typecheck");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    for path in [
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
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            output
                .report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}にStdApiIdが必要"
        );
    }
}

#[test]
fn fetch_requires_explicit_options() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse("use package(PackageProfile).profile.package.fetch as Fetch\nfn bad(artifact: ArtifactRef) -> Result<DownloadedArtifact, PackageError> { Fetch.fetch(artifact) }");
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved profile");
    assert!(!output.report.is_success());
}

#[test]
fn resolve_and_registry_mutation_require_explicit_policy_options() {
    let (artifact, lock) = resolved_profile();
    for source in [
        "use package(PackageProfile).profile.package as Package\nfn bad(manifest: ValidatedManifest, index: PackageIndex) -> Result<PackageResolution, PackageError> { Package.resolve(manifest, index) }",
        "use package(PackageProfile).profile.package.security as Security\nfn bad(authority: RegistryAuthority, release: PackageRelease, message: string) -> Result<Unit, PackageError> { Security.deprecate(authority, release, message) }",
    ] {
        let consumer = ParserDriver::parse(source);
        assert!(consumer.diagnostics.is_empty(), "{:?}", consumer.diagnostics);
        let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
            consumer.value.as_ref(),
            &TypecheckConfig::default(),
            &lock,
            "consumer.main",
            TraitArtifactFingerprints {
                compiler: "frontend:test".into(),
                stdlib: "stdlib:test".into(),
                source: "consumer:test".into(),
            },
            std::slice::from_ref(&artifact),
            &consumer.path_syntax,
        )
        .expect("resolved profile");
        assert!(!output.report.is_success(), "{source}");
    }
}

#[test]
fn validate_and_write_lockfile_require_an_explicit_policy_capability() {
    let (artifact, lock) = resolved_profile();
    for source in [
        "use package(PackageProfile).profile.package as Package\nfn bad(manifest: PackageManifest, profile: PackageProfileId) -> Result<ValidatedManifest, PackageError> { Package.validate(manifest, profile) }",
        "use package(PackageProfile).profile.package as Package\nfn bad(path: Path, lockfile: Lockfile, options: LockfileWriteOptions) -> Result<Unit, PackageError> { Package.write_lockfile(path, lockfile, options) }",
        "use package(PackageProfile).profile.package as Package\nfn bad(lockfile: Lockfile, request: UpdateRequest, policy: ResolvePolicy) -> Result<Lockfile, PackageError> { Package.update(lockfile, request, policy) }",
    ] {
        let consumer = ParserDriver::parse(source);
        assert!(consumer.diagnostics.is_empty(), "{:?}", consumer.diagnostics);
        let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
            consumer.value.as_ref(),
            &TypecheckConfig::default(),
            &lock,
            "consumer.main",
            TraitArtifactFingerprints {
                compiler: "frontend:test".into(),
                stdlib: "stdlib:test".into(),
                source: "consumer:test".into(),
            },
            std::slice::from_ref(&artifact),
            &consumer.path_syntax,
        )
        .expect("resolved profile");
        assert!(!output.report.is_success(), "{source}");
    }
}
