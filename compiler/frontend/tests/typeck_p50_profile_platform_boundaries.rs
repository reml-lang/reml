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

fn resolved_platform_profile() -> (
    reml_contracts::trait_environment::TraitEnvironmentArtifact,
    PackageResolutionLock,
) {
    let provider = parse(
        r#"
module Profile.Platform
pub trait PlatformHandle {}
pub trait PortableAdapter<T> {}
impl PlatformHandle for int {}
impl PortableAdapter<int> for int {}
"#,
    );
    let provider_report =
        TypecheckDriver::infer_module(Some(&provider), &TypecheckConfig::default());
    assert!(
        provider_report.is_success(),
        "{:?}",
        provider_report.violations
    );
    let package = PackageIdentity {
        name: "reml-profile-platform".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-platform".into(),
        checksum_sha256: "27c037653196ae8d337734f85086ec272f9257b1c82174a8b96d0dda1febe4c5".into(),
    };
    let artifact = export_trait_environment(
        &provider,
        &provider_report.typed_module,
        package.clone(),
        "std.platform",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "profile-platform:test".into(),
        },
    )
    .expect("platform profile artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "PlatformProfile".into(),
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
fn platform_profile_does_not_resolve_as_a_core_surface_without_an_artifact() {
    let consumer = parse(
        r#"
use std.platform as Platform
fn query(id: CapabilityId) -> CapabilityStatus { Platform.capability(id) }
"#,
    );
    let report = TypecheckDriver::infer_module(Some(&consumer), &TypecheckConfig::default());
    assert!(
        report.violations.iter().any(|violation| {
            violation.code == "profile.artifact.required"
                && violation.message.contains("reml-profile-platform")
        }),
        "{:?}",
        report.violations
    );
}

#[test]
fn only_the_resolved_platform_profile_enables_seven_apis_and_generic_constraints() {
    let (artifact, lock) = resolved_platform_profile();
    let consumer = parse(
        r#"
use std.platform as Platform

fn capability(id: CapabilityId) -> CapabilityStatus {
  Platform.capability(id)
}

fn capability_detail(id: CapabilityId) -> CapabilityStatusDetail {
  Platform.capability_detail(id)
}

fn require_capability(id: CapabilityId) -> Result<CapabilityInfo, AvailabilityError> {
  Platform.require(id)
}

fn request_type(request: PlatformRequest<int>) -> PlatformRequest<int> { request }
fn operation_type(operation: PlatformOperation<string>) -> PlatformOperation<string> { operation }
fn error_type(error: PlatformError) -> PlatformError { error }
"#,
    );
    let output = TypecheckDriver::infer_package_module_from_lock(
        Some(&consumer),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
    )
    .expect("resolved platform profile typecheck");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    for path in [
        "std.platform.capability",
        "std.platform.capability_detail",
        "std.platform.require",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            output
                .report
                .mir
                .functions
                .iter()
                .flat_map(|function| function.exprs.iter())
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}にStdApiIdが必要"
        );
    }
    let contract = reml_contracts::stdlib::v3::profile_platform_catalog_contract();
    for path in [
        "std.platform.adapter",
        "std.platform.capability",
        "std.platform.capability_detail",
        "std.platform.close",
        "std.platform.invoke",
        "std.platform.open",
        "std.platform.require",
    ] {
        assert!(contract
            .surfaces
            .iter()
            .any(|surface| surface.canonical_path == path));
        assert!(contract.frontend.iter().any(|entry| {
            entry.surface_key
                == reml_contracts::stdlib::v3::SurfaceKey::from_category_path(
                    reml_contracts::stdlib::StdlibCategory::Value,
                    path,
                )
                && entry.signature.is_some()
        }));
    }
}

#[test]
fn unrelated_profile_artifacts_do_not_enable_platform_apis() {
    let (mut artifact, mut lock) = resolved_platform_profile();
    artifact.package.name = "reml-profile-host".into();
    lock.packages[0].identity.name = "reml-profile-host".into();
    lock.direct_dependencies[0].package_id = lock.packages[0].identity.canonical_id();
    lock.packages[0].artifact_sha256 = trait_artifact_sha256(&artifact).expect("artifact hash");
    let consumer = parse(
        "use std.platform as Platform\nfn query(id: CapabilityId) -> CapabilityStatus { Platform.capability(id) }",
    );
    let output = TypecheckDriver::infer_package_module_from_lock(
        Some(&consumer),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
    )
    .expect("resolved unrelated profile");
    assert!(!output.report.is_success());
}
