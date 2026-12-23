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
    let provider = parse("module Profile.System\npub trait SystemProfileMarker {}");
    let report = TypecheckDriver::infer_module(Some(&provider), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let package = PackageIdentity {
        name: "reml-profile-system".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-system".into(),
        checksum_sha256: "6".repeat(64),
    };
    let artifact = export_trait_environment(
        &provider,
        &report.typed_module,
        package.clone(),
        "profile.system",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "profile-system:test".into(),
        },
    )
    .expect("system profile artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "SystemProfile".into(),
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
fn system_profile_does_not_resolve_as_a_core_surface_without_an_artifact() {
    let module = parse(
        "use package(SystemProfile).profile.system.signal as Signals\nfn termination() -> Result<SignalSubscription, SignalError> { Signals.termination() }",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_system_artifact_enables_six_apis_and_three_referenced_types() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        r#"
use package(SystemProfile).profile.system.signal as Signals
fn cancellation(subscription: SignalSubscription) -> Cancellation { Signals.cancellation(subscription) }
fn close(subscription: SignalSubscription) -> Result<(), SignalError> { Signals.close(subscription) }
fn receive(subscription: &write SignalSubscription, cancellation: Cancellation) -> Result<SignalEvent, SignalError> { Signals.receive(subscription, cancellation) }
fn restore(subscription: &write SignalSubscription, signal: Signal) -> Result<(), SignalError> { Signals.restore(subscription, signal) }
fn subscribe(signals: Set<Signal>, options: SignalOptions) -> Result<SignalSubscription, SignalError> { Signals.subscribe(signals, options) }
fn termination() -> Result<SignalSubscription, SignalError> { Signals.termination() }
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
    .expect("resolved system profile");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    for path in [
        "profile.system.signal.cancellation",
        "profile.system.signal.close",
        "profile.system.signal.receive",
        "profile.system.signal.restore",
        "profile.system.signal.subscribe",
        "profile.system.signal.termination",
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
fn receive_and_subscribe_require_explicit_arguments() {
    let (artifact, lock) = resolved_profile();
    for source in [
        "use package(SystemProfile).profile.system.signal as Signals\nfn bad(subscription: &write SignalSubscription) -> Result<SignalEvent, SignalError> { Signals.receive(subscription) }",
        "use package(SystemProfile).profile.system.signal as Signals\nfn bad(signals: Set<Signal>) -> Result<SignalSubscription, SignalError> { Signals.subscribe(signals) }",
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
        .expect("resolved system profile");
        assert!(!output.report.is_success());
    }
}
